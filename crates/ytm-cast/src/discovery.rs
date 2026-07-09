//! mDNS discovery of Google Cast devices on the local network.
//!
//! Browses `_googlecast._tcp.local.` via [`mdns_sd`] and emits
//! [`DeviceEvent`]s on a tokio channel. The blocking mdns-sd receiver is drained
//! on a dedicated OS thread and forwarded into an async [`mpsc`] channel so the
//! rest of the app can stay on tokio.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use tokio::sync::mpsc;

use crate::error::CastError;

/// The mDNS service type used by Google Cast devices.
pub const CAST_SERVICE_TYPE: &str = "_googlecast._tcp.local.";

/// Default CASTv2 control port. Devices advertise their real port in SRV, but it
/// is virtually always 8009.
pub const DEFAULT_CAST_PORT: u16 = 8009;

/// A discovered Cast device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastDevice {
    /// Stable identifier: the mDNS `id` TXT value, falling back to the instance name.
    pub id: String,
    /// Friendly name (`fn` TXT), e.g. "Living Room speaker".
    pub name: String,
    /// Model (`md` TXT), e.g. "Chromecast" or "Google Nest Hub".
    pub model: String,
    /// Socket address to open the CASTv2 connection to (usually port 8009).
    pub addr: SocketAddr,
}

/// Device lifecycle events emitted by [`Discovery`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceEvent {
    /// A device was resolved and is reachable.
    Added(CastDevice),
    /// A device left the network. Carries the device [`CastDevice::id`].
    Removed(String),
}

/// A running mDNS browse. Dropping or calling [`Discovery::shutdown`] stops it.
pub struct Discovery {
    daemon: ServiceDaemon,
    forwarder: Option<std::thread::JoinHandle<()>>,
}

impl Discovery {
    /// Starts browsing for Cast devices.
    ///
    /// Returns the [`Discovery`] handle (keep it alive to keep browsing) and the
    /// receiving end of the event stream.
    pub fn start() -> Result<(Discovery, mpsc::UnboundedReceiver<DeviceEvent>), CastError> {
        let daemon = ServiceDaemon::new()?;
        let browse_rx = daemon.browse(CAST_SERVICE_TYPE)?;
        let (tx, rx) = mpsc::unbounded_channel();

        // mdns-sd hands us a blocking (flume) receiver; drain it on its own
        // thread and forward normalized events into the async channel.
        let forwarder = std::thread::Builder::new()
            .name("ytm-cast-discovery".into())
            .spawn(move || {
                // Maps mDNS fullname -> emitted device id so that `ServiceRemoved`
                // (which only gives the fullname) can be translated back to the id.
                let mut fullname_to_id: HashMap<String, String> = HashMap::new();

                while let Ok(event) = browse_rx.recv() {
                    match event {
                        ServiceEvent::ServiceResolved(info) => {
                            if let Some(device) = device_from_service(&info) {
                                fullname_to_id
                                    .insert(info.get_fullname().to_string(), device.id.clone());
                                if tx.send(DeviceEvent::Added(device)).is_err() {
                                    break; // receiver dropped
                                }
                            }
                        }
                        ServiceEvent::ServiceRemoved(_ty, fullname) => {
                            let id = fullname_to_id
                                .remove(&fullname)
                                .unwrap_or_else(|| instance_name(&fullname));
                            if tx.send(DeviceEvent::Removed(id)).is_err() {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
            })
            .map_err(|e| CastError::Mdns(format!("failed to spawn discovery thread: {e}")))?;

        Ok((
            Discovery {
                daemon,
                forwarder: Some(forwarder),
            },
            rx,
        ))
    }

    /// Stops the browse and waits for the forwarder thread to exit.
    pub fn shutdown(mut self) {
        // Best-effort: ask the daemon to stop; this closes the browse receiver
        // which lets the forwarder thread exit its `recv` loop.
        let _ = self.daemon.stop_browse(CAST_SERVICE_TYPE);
        let _ = self.daemon.shutdown();
        if let Some(handle) = self.forwarder.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
        // Detach the forwarder; the daemon shutdown closes its channel so it will
        // exit on its own.
        self.forwarder.take();
    }
}

/// Extracts the bare instance name (first DNS label) from a full mDNS name.
fn instance_name(fullname: &str) -> String {
    fullname
        .split('.')
        .next()
        .unwrap_or(fullname)
        .to_string()
}

/// Builds a [`CastDevice`] from a resolved mDNS service, or `None` if it has no
/// usable address.
fn device_from_service(info: &mdns_sd::ServiceInfo) -> Option<CastDevice> {
    let addr = pick_addr(info)?;

    let id = info
        .get_property_val_str("id")
        .map(str::to_string)
        .unwrap_or_else(|| instance_name(info.get_fullname()));

    let name = info
        .get_property_val_str("fn")
        .map(str::to_string)
        .unwrap_or_else(|| instance_name(info.get_fullname()));

    let model = info
        .get_property_val_str("md")
        .unwrap_or("Unknown")
        .to_string();

    Some(CastDevice {
        id,
        name,
        model,
        addr,
    })
}

/// Chooses a socket address, preferring IPv4 (Chromecast control speaks IPv4).
fn pick_addr(info: &mdns_sd::ServiceInfo) -> Option<SocketAddr> {
    let port = {
        let p = info.get_port();
        if p == 0 { DEFAULT_CAST_PORT } else { p }
    };
    let addrs = info.get_addresses();
    // Prefer IPv4.
    let ip = addrs
        .iter()
        .find(|ip| matches!(ip, IpAddr::V4(_)))
        .or_else(|| addrs.iter().next())?;
    Some(SocketAddr::new(*ip, port))
}
