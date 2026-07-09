// Central app state built on Svelte 5 runes. A single exported instance
// (`appState`) is the source of truth for auth, cast/session, the current
// queue and search — pages and components read/mutate it directly.

import {
	authPollDeviceFlow,
	authSignOut,
	authStartDeviceFlow,
	authStatus,
	castConnect,
	castDisconnect,
	castNext,
	castPause,
	castPlay,
	castPrevious,
	castResume,
	castSeek,
	castSetVolume,
	castStartDiscovery,
	getHome,
	getWatchQueue,
	resolveStream,
	signInWithCookie,
	onAuthChanged,
	onCastDevices,
	onCastStatus,
	search as apiSearch
} from "./api";
import { LocalPlayer, resolveAudioSrc, isLocallyPlayable } from "./player";
import type {
	AuthStatus,
	CastDevice,
	CastStatus,
	DeviceFlowInfo,
	HomeFeed,
	QueueTrack,
	SearchFilter,
	SearchResults,
	SongResult
} from "./types";

/** Which target transport controls currently drive. */
export type PlaybackTarget = "local" | "cast";

class AppState {
	// auth
	auth = $state<AuthStatus>({ state: "signedOut" });
	deviceFlow = $state<DeviceFlowInfo | null>(null);
	authBusy = $state(false);
	authError = $state<string | null>(null);

	// cast
	devices = $state<CastDevice[]>([]);
	connectedDevice = $state<CastDevice | null>(null);
	status = $state<CastStatus | null>(null);
	discovering = $state(false);
	connectingId = $state<string | null>(null);
	castPickerOpen = $state(false);
	queuePanelOpen = $state(false);

	// queue
	queue = $state<QueueTrack[]>([]);
	queueIndex = $state(0); // current position within `queue` (local playback)

	// playback (local <audio>)
	playbackError = $state<string | null>(null);
	private localVolume = 0.7;
	private local = new LocalPlayer();

	// home
	home = $state<HomeFeed | null>(null);
	homeLoading = $state(false);
	homeError = $state<string | null>(null);

	// search
	searchQuery = $state("");
	searchFilter = $state<SearchFilter | undefined>(undefined);
	searchResults = $state<SearchResults | null>(null);
	searching = $state(false);

	currentTrackId = $derived(this.status?.track?.videoId ?? null);
	connected = $derived(this.connectedDevice !== null);
	/** LOCAL by default; CAST whenever a Chromecast is connected. */
	playbackTarget = $derived<PlaybackTarget>(this.connectedDevice ? "cast" : "local");

	private initialized = false;
	private pollHandle: ReturnType<typeof setInterval> | null = null;

	init() {
		if (this.initialized) return;
		this.initialized = true;

		onAuthChanged((s) => (this.auth = s));
		onCastDevices((d) => {
			this.devices = d;
			this.discovering = false;
		});
		onCastStatus((s) => {
			// Cast status is the source of truth only while a device is connected.
			if (this.connectedDevice) this.status = s;
		});

		// Wire the local <audio> element into the unified now-playing status.
		this.local.attach({
			onLoadedMetadata: (d) => {
				if (d > 0) this.patchLocalStatus({ durationSecs: d });
			},
			onTimeUpdate: (p) => this.patchLocalStatus({ positionSecs: p }),
			onPlay: () => {
				this.playbackError = null;
				this.patchLocalStatus({ state: "playing" });
			},
			onPause: () => this.patchLocalStatus({ state: "paused" }),
			onWaiting: () => this.patchLocalStatus({ state: "buffering" }),
			onEnded: () => void this.handleLocalEnded(),
			onError: (msg) => this.surfacePlaybackError(msg)
		});

		void this.refreshAuth();
		void this.refreshHome();
	}

	async refreshAuth() {
		this.auth = await authStatus();
	}

	async refreshHome() {
		this.homeLoading = true;
		this.homeError = null;
		try {
			this.home = await getHome();
		} catch (err) {
			this.homeError = err instanceof Error ? err.message : String(err);
		} finally {
			this.homeLoading = false;
		}
	}

	async runSearch(query: string, filter?: SearchFilter) {
		this.searchQuery = query;
		this.searchFilter = filter;
		if (!query.trim()) {
			this.searchResults = null;
			return;
		}
		this.searching = true;
		try {
			this.searchResults = await apiSearch(query, filter);
		} finally {
			this.searching = false;
		}
	}

	// ---------- cast device picker ----------

	openCastPicker() {
		this.castPickerOpen = true;
		this.discovering = true;
		this.devices = [];
		void castStartDiscovery();
	}

	closeCastPicker() {
		this.castPickerOpen = false;
	}

	async connectTo(device: CastDevice) {
		this.connectingId = device.id;
		try {
			await castConnect(device.id);
			this.connectedDevice = device;
			this.castPickerOpen = false;
		} finally {
			this.connectingId = null;
		}
	}

	async disconnect() {
		await castDisconnect();
		this.connectedDevice = null;
		this.status = null;
		this.queue = [];
	}

	// ---------- playback ----------

	/** Casts a song, building its queue via get_watch_queue (radio/up-next). */
	async playSong(song: Pick<SongResult, "videoId">) {
		const q = await getWatchQueue(song.videoId);
		this.queue = q.length > 0 ? q : [];
		await castPlay(
			song.videoId,
			q.map((t) => t.videoId)
		);
	}

	async togglePlayPause() {
		if (!this.status || !this.status.track) return;
		if (this.status.state === "playing") await castPause();
		else await castResume();
	}

	async next() {
		await castNext();
	}

	async previous() {
		await castPrevious();
	}

	async seek(seconds: number) {
		await castSeek(seconds);
	}

	async setVolume(level0to1: number) {
		await castSetVolume(level0to1);
	}

	toggleQueuePanel() {
		this.queuePanelOpen = !this.queuePanelOpen;
	}

	// ---------- auth device flow ----------

	async startDeviceFlow(clientId: string, clientSecret: string) {
		this.authBusy = true;
		this.authError = null;
		try {
			this.deviceFlow = await authStartDeviceFlow(clientId, clientSecret);
			this.beginPolling();
		} catch (err) {
			this.authError = err instanceof Error ? err.message : String(err);
		} finally {
			this.authBusy = false;
		}
	}

	private beginPolling() {
		this.stopPolling();
		this.pollHandle = setInterval(async () => {
			try {
				const status = await authPollDeviceFlow();
				this.auth = status;
				if (status.state === "signedIn") {
					this.deviceFlow = null;
					this.stopPolling();
				}
			} catch (err) {
				this.authError = err instanceof Error ? err.message : String(err);
				this.stopPolling();
			}
		}, 2000);
	}

	private stopPolling() {
		if (this.pollHandle) {
			clearInterval(this.pollHandle);
			this.pollHandle = null;
		}
	}

	cancelDeviceFlow() {
		this.deviceFlow = null;
		this.stopPolling();
	}

	// ---------- auth cookie flow ----------

	async signInWithCookie(cookie: string) {
		this.authBusy = true;
		this.authError = null;
		try {
			this.auth = await signInWithCookie(cookie);
		} catch (err) {
			this.authError = err instanceof Error ? err.message : String(err);
		} finally {
			this.authBusy = false;
		}
	}

	async signOut() {
		await authSignOut();
		this.auth = { state: "signedOut" };
	}
}

export const appState = new AppState();
