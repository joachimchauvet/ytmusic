// Thin wrappers over Tauri's invoke()/listen() for every command + event in
// the "UI ↔ shell contract" section of ARCHITECTURE.md. When the app is not
// running inside the Tauri shell (plain `pnpm dev` in a browser), every
// function transparently falls back to the mocks in src/lib/mock.ts so the
// UI is fully previewable without the Rust backend.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as mock from "./mock";
import type {
	Album,
	Artist,
	AuthStatus,
	CastDevice,
	CastStatus,
	DeviceFlowInfo,
	HomeFeed,
	Playlist,
	PlayerStream,
	QueueTrack,
	SearchFilter,
	SearchResults
} from "./types";

function inTauri(): boolean {
	return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

// ---------- auth ----------

export async function authStatus(): Promise<AuthStatus> {
	if (!inTauri()) return mock.authStatus();
	return invoke("auth_status");
}

export async function authStartDeviceFlow(clientId: string, clientSecret: string): Promise<DeviceFlowInfo> {
	if (!inTauri()) return mock.authStartDeviceFlow();
	return invoke("auth_start_device_flow", { clientId, clientSecret });
}

export async function authPollDeviceFlow(): Promise<AuthStatus> {
	if (!inTauri()) return mock.authPollDeviceFlow();
	return invoke("auth_poll_device_flow");
}

export async function signInWithCookie(cookie: string): Promise<AuthStatus> {
	if (!inTauri()) return mock.authSignInCookie(cookie);
	return invoke("auth_sign_in_cookie", { cookie });
}

export async function authSignOut(): Promise<void> {
	if (!inTauri()) return mock.authSignOut();
	return invoke("auth_sign_out");
}

// ---------- catalog ----------

export async function search(query: string, filter?: SearchFilter): Promise<SearchResults> {
	if (!inTauri()) return mock.search(query, filter);
	return invoke("search", { query, filter });
}

export async function getHome(): Promise<HomeFeed> {
	if (!inTauri()) return mock.getHome();
	return invoke("get_home");
}

export async function getAlbum(browseId: string): Promise<Album> {
	if (!inTauri()) return mock.getAlbum(browseId);
	return invoke("get_album", { browseId });
}

export async function getArtist(browseId: string): Promise<Artist> {
	if (!inTauri()) return mock.getArtist(browseId);
	return invoke("get_artist", { browseId });
}

export async function getPlaylist(browseId: string): Promise<Playlist> {
	if (!inTauri()) return mock.getPlaylist(browseId);
	return invoke("get_playlist", { browseId });
}

export async function getWatchQueue(videoId: string): Promise<QueueTrack[]> {
	if (!inTauri()) return mock.getWatchQueue(videoId);
	return invoke("get_watch_queue", { videoId });
}

// ---------- playback ----------

export async function resolveStream(videoId: string): Promise<PlayerStream> {
	if (!inTauri()) return mock.resolveStream(videoId);
	return invoke("resolve_stream", { videoId });
}

// ---------- cast ----------

export async function castStartDiscovery(): Promise<void> {
	if (!inTauri()) return mock.castStartDiscovery();
	return invoke("cast_start_discovery");
}

export async function castConnect(deviceId: string): Promise<void> {
	if (!inTauri()) return mock.castConnect(deviceId);
	return invoke("cast_connect", { deviceId });
}

export async function castDisconnect(): Promise<void> {
	if (!inTauri()) return mock.castDisconnect();
	return invoke("cast_disconnect");
}

export async function castPlay(videoId: string, queue?: string[]): Promise<void> {
	if (!inTauri()) return mock.castPlay(videoId, queue);
	return invoke("cast_play", { videoId, queue });
}

export async function castQueueAdd(videoId: string): Promise<void> {
	if (!inTauri()) return mock.castQueueAdd(videoId);
	return invoke("cast_queue_add", { videoId });
}

export async function castPause(): Promise<void> {
	if (!inTauri()) return mock.castPause();
	return invoke("cast_pause");
}

export async function castResume(): Promise<void> {
	if (!inTauri()) return mock.castResume();
	return invoke("cast_resume");
}

export async function castNext(): Promise<void> {
	if (!inTauri()) return mock.castNext();
	return invoke("cast_next");
}

export async function castPrevious(): Promise<void> {
	if (!inTauri()) return mock.castPrevious();
	return invoke("cast_previous");
}

export async function castSeek(seconds: number): Promise<void> {
	if (!inTauri()) return mock.castSeek(seconds);
	return invoke("cast_seek", { seconds });
}

export async function castSetVolume(level0to1: number): Promise<void> {
	if (!inTauri()) return mock.castSetVolume(level0to1);
	return invoke("cast_set_volume", { level0to1 });
}

// ---------- events ----------

export type Unsubscribe = () => void;

export function onCastDevices(cb: (devices: CastDevice[]) => void): Unsubscribe {
	if (!inTauri()) return mock.deviceEmitter.on(cb);
	let unlisten: (() => void) | undefined;
	let cancelled = false;
	listen<CastDevice[]>("cast://devices", (event) => cb(event.payload)).then((fn) => {
		if (cancelled) fn();
		else unlisten = fn;
	});
	return () => {
		cancelled = true;
		unlisten?.();
	};
}

export function onCastStatus(cb: (status: CastStatus) => void): Unsubscribe {
	if (!inTauri()) return mock.statusEmitter.on(cb);
	let unlisten: (() => void) | undefined;
	let cancelled = false;
	listen<CastStatus>("cast://status", (event) => cb(event.payload)).then((fn) => {
		if (cancelled) fn();
		else unlisten = fn;
	});
	return () => {
		cancelled = true;
		unlisten?.();
	};
}

export function onAuthChanged(cb: (status: AuthStatus) => void): Unsubscribe {
	if (!inTauri()) return mock.authEmitter.on(cb);
	let unlisten: (() => void) | undefined;
	let cancelled = false;
	listen<AuthStatus>("auth://changed", (event) => cb(event.payload)).then((fn) => {
		if (cancelled) fn();
		else unlisten = fn;
	});
	return () => {
		cancelled = true;
		unlisten?.();
	};
}
