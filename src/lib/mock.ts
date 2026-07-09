// Mock data + mock command/event implementations used whenever the UI is not
// running inside the Tauri shell (plain `pnpm dev` in a browser). Lets the
// whole app be previewed without a Rust backend. See src/lib/api.ts for the
// runtime switch between real invoke()/listen() and these mocks.

import type {
	AlbumResult,
	Album,
	Artist,
	ArtistResult,
	AuthAccount,
	AuthStatus,
	CastDevice,
	CastStatus,
	DeviceFlowInfo,
	HomeFeed,
	Playlist,
	PlaylistResult,
	PlayerStream,
	QueueTrack,
	SearchFilter,
	SearchResults,
	SongResult
} from "./types";

// ---------- tiny pub/sub, stands in for Tauri's event system ----------

type Unlisten = () => void;

function createEmitter<T>() {
	const listeners = new Set<(payload: T) => void>();
	return {
		on(cb: (payload: T) => void): Unlisten {
			listeners.add(cb);
			return () => listeners.delete(cb);
		},
		emit(payload: T) {
			for (const cb of listeners) cb(payload);
		}
	};
}

export const deviceEmitter = createEmitter<CastDevice[]>();
export const statusEmitter = createEmitter<CastStatus>();
export const authEmitter = createEmitter<AuthStatus>();

// ---------- placeholder art ----------

function hashHue(seed: string): number {
	let h = 0;
	for (let i = 0; i < seed.length; i++) h = (h * 31 + seed.charCodeAt(i)) >>> 0;
	return h % 360;
}

/** Self-contained SVG data URI so mock thumbnails need no network access. */
export function placeholderArt(seed: string, label: string): string {
	const hue = hashHue(seed);
	const hue2 = (hue + 40) % 360;
	const initial = label.trim().charAt(0).toUpperCase() || "?";
	const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="300">
		<defs>
			<linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
				<stop offset="0%" stop-color="hsl(${hue},65%,38%)" />
				<stop offset="100%" stop-color="hsl(${hue2},70%,22%)" />
			</linearGradient>
		</defs>
		<rect width="300" height="300" fill="url(#g)" />
		<text x="50%" y="54%" font-family="system-ui,sans-serif" font-size="120" fill="rgba(255,255,255,0.85)" text-anchor="middle" dominant-baseline="middle">${initial}</text>
	</svg>`;
	return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

// ---------- catalog ----------

interface CatalogSong extends SongResult {}

const artistsCatalog: ArtistResult[] = [
	{ browseId: "UC_lume", name: "Lume Foster" },
	{ browseId: "UC_kilo", name: "Kilowatt Youth" },
	{ browseId: "UC_vela", name: "Vela Ortiz" },
	{ browseId: "UC_night", name: "Night Bloom" }
].map((a) => ({ ...a, thumbnailUrl: placeholderArt(a.browseId, a.name) }));

const songsCatalog: CatalogSong[] = [
	{ videoId: "vid-001", title: "Neon Drift", artists: [{ name: "Lume Foster" }], album: "Static Bloom", durationSecs: 214 },
	{ videoId: "vid-002", title: "Glass Horizon", artists: [{ name: "Kilowatt Youth" }], album: "Sunroom", durationSecs: 187 },
	{ videoId: "vid-003", title: "Paper Moons", artists: [{ name: "Vela Ortiz" }], album: "Paper Moons", durationSecs: 231 },
	{ videoId: "vid-004", title: "After the Rain", artists: [{ name: "Night Bloom" }], album: "Low Tide", durationSecs: 198 },
	{ videoId: "vid-005", title: "Static Bloom", artists: [{ name: "Lume Foster" }], album: "Static Bloom", durationSecs: 176 },
	{ videoId: "vid-006", title: "Midnight Freight", artists: [{ name: "Kilowatt Youth" }, { name: "Vela Ortiz" }], album: "Sunroom", durationSecs: 245 },
	{ videoId: "vid-007", title: "Low Tide", artists: [{ name: "Night Bloom" }], album: "Low Tide", durationSecs: 203 },
	{ videoId: "vid-008", title: "Amber Signal", artists: [{ name: "Vela Ortiz" }], album: "Paper Moons", durationSecs: 220 },
	{ videoId: "vid-009", title: "Halflight", artists: [{ name: "Lume Foster" }], album: "Static Bloom", durationSecs: 192 },
	{ videoId: "vid-010", title: "Radio Silence", artists: [{ name: "Night Bloom" }], album: "Low Tide", durationSecs: 210 }
].map((s) => ({ ...s, thumbnailUrl: placeholderArt(s.videoId, s.title) }));

const albumsCatalog: AlbumResult[] = [
	{ browseId: "album-static-bloom", title: "Static Bloom", artists: [{ name: "Lume Foster" }], year: "2024" },
	{ browseId: "album-sunroom", title: "Sunroom", artists: [{ name: "Kilowatt Youth" }], year: "2023" },
	{ browseId: "album-paper-moons", title: "Paper Moons", artists: [{ name: "Vela Ortiz" }], year: "2022" },
	{ browseId: "album-low-tide", title: "Low Tide", artists: [{ name: "Night Bloom" }], year: "2024" }
].map((a) => ({ ...a, thumbnailUrl: placeholderArt(a.browseId, a.title) }));

const playlistsCatalog: PlaylistResult[] = [
	{ browseId: "pl-late-night", title: "Late Night Drive", author: "YT Music", trackCount: 42 },
	{ browseId: "pl-focus", title: "Deep Focus", author: "YT Music", trackCount: 88 },
	{ browseId: "pl-mix", title: "Your Mix", author: "YT Music", trackCount: 50 }
].map((p) => ({ ...p, thumbnailUrl: placeholderArt(p.browseId, p.title) }));

// ---------- auth ----------

const fakeAccount: AuthAccount = { name: "Joachim" };

let authState: AuthStatus = { state: "signedOut" };
let devicePollCount = 0;

export function authStatus(): AuthStatus {
	return authState;
}

export function authStartDeviceFlow(): DeviceFlowInfo {
	authState = { state: "pending" };
	devicePollCount = 0;
	authEmitter.emit(authState);
	return { verificationUrl: "https://www.google.com/device", userCode: "MOCK-4829" };
}

export function authPollDeviceFlow(): AuthStatus {
	devicePollCount += 1;
	if (authState.state === "pending" && devicePollCount >= 3) {
		authState = { state: "signedIn", account: fakeAccount };
		authEmitter.emit(authState);
	}
	return authState;
}

export function authSignInCookie(_cookie: string): Promise<AuthStatus> {
	// Simulate the backend validating the cookie and emitting auth://changed.
	return new Promise((resolve) => {
		setTimeout(() => {
			authState = { state: "signedIn", account: fakeAccount };
			authEmitter.emit(authState);
			resolve(authState);
		}, 600);
	});
}

export function authSignOut(): void {
	authState = { state: "signedOut" };
	authEmitter.emit(authState);
}

// ---------- catalog commands ----------

function matches(haystack: string, needle: string): boolean {
	return haystack.toLowerCase().includes(needle.toLowerCase());
}

export function search(query: string, filter?: SearchFilter): SearchResults {
	const q = query.trim();
	if (!q) return { songs: [], albums: [], artists: [], playlists: [] };

	const songs = filter && filter !== "songs" ? [] : songsCatalog.filter((s) => matches(s.title, q) || s.artists.some((a) => matches(a.name, q)));
	const albums = filter && filter !== "albums" ? [] : albumsCatalog.filter((a) => matches(a.title, q) || a.artists.some((x) => matches(x.name, q)));
	const artists = filter && filter !== "artists" ? [] : artistsCatalog.filter((a) => matches(a.name, q));
	const playlists = filter && filter !== "playlists" ? [] : playlistsCatalog.filter((p) => matches(p.title, q));

	return { songs, albums, artists, playlists };
}

export function getHome(): HomeFeed {
	return {
		sections: [
			{
				title: "Quick picks",
				items: songsCatalog.slice(0, 6).map((s) => ({ kind: "song", ...s }))
			},
			{
				title: "New releases",
				items: albumsCatalog.map((a) => ({ kind: "album", ...a }))
			},
			{
				title: "Your artists",
				items: artistsCatalog.map((a) => ({ kind: "artist", ...a }))
			},
			{
				title: "Playlists for you",
				items: playlistsCatalog.map((p) => ({ kind: "playlist", ...p }))
			}
		]
	};
}

export function getAlbum(browseId: string): Album {
	const meta = albumsCatalog.find((a) => a.browseId === browseId) ?? albumsCatalog[0];
	return {
		...meta,
		tracks: songsCatalog.filter((s) => s.album === meta.title)
	};
}

export function getArtist(browseId: string): Artist {
	const meta = artistsCatalog.find((a) => a.browseId === browseId) ?? artistsCatalog[0];
	return {
		...meta,
		topSongs: songsCatalog.filter((s) => s.artists.some((x) => x.name === meta.name)),
		albums: albumsCatalog.filter((a) => a.artists.some((x) => x.name === meta.name))
	};
}

export function getPlaylist(browseId: string): Playlist {
	const meta = playlistsCatalog.find((p) => p.browseId === browseId) ?? playlistsCatalog[0];
	return {
		...meta,
		tracks: songsCatalog.slice(0, meta.trackCount ? Math.min(meta.trackCount, songsCatalog.length) : 5)
	};
}

export function getWatchQueue(videoId: string): QueueTrack[] {
	const start = songsCatalog.findIndex((s) => s.videoId === videoId);
	const rotated =
		start === -1 ? songsCatalog : [...songsCatalog.slice(start), ...songsCatalog.slice(0, start)];
	return rotated.map(({ videoId, title, artists, thumbnailUrl, durationSecs }) => ({
		videoId,
		title,
		artists,
		thumbnailUrl,
		durationSecs
	}));
}

// ---------- playback ----------

/** Builds a short, self-contained silent WAV data URI so local playback is
 * demoable in the browser (no Tauri, no network). Real streams come from the
 * `resolve_stream` command. */
function silentWavDataUri(seconds: number): string {
	const sampleRate = 8000;
	const numSamples = sampleRate * seconds;
	const dataSize = numSamples * 2; // 16-bit mono
	const buffer = new ArrayBuffer(44 + dataSize);
	const view = new DataView(buffer);
	const writeStr = (offset: number, s: string) => {
		for (let i = 0; i < s.length; i++) view.setUint8(offset + i, s.charCodeAt(i));
	};
	writeStr(0, "RIFF");
	view.setUint32(4, 36 + dataSize, true);
	writeStr(8, "WAVE");
	writeStr(12, "fmt ");
	view.setUint32(16, 16, true); // fmt chunk size
	view.setUint16(20, 1, true); // PCM
	view.setUint16(22, 1, true); // mono
	view.setUint32(24, sampleRate, true);
	view.setUint32(28, sampleRate * 2, true); // byte rate
	view.setUint16(32, 2, true); // block align
	view.setUint16(34, 16, true); // bits per sample
	writeStr(36, "data");
	view.setUint32(40, dataSize, true);
	// samples remain zero => silence

	let binary = "";
	const bytes = new Uint8Array(buffer);
	for (let i = 0; i < bytes.length; i++) binary += String.fromCharCode(bytes[i]);
	return `data:audio/wav;base64,${btoa(binary)}`;
}

const MOCK_STREAM_SECONDS = 5;
let mockStreamUrl: string | null = null;

export function resolveStream(_videoId: string): PlayerStream {
	if (!mockStreamUrl) mockStreamUrl = silentWavDataUri(MOCK_STREAM_SECONDS);
	return {
		url: mockStreamUrl,
		mimeType: "audio/wav",
		itag: 251,
		bitrate: 128000,
		approxDurationMs: MOCK_STREAM_SECONDS * 1000,
		audioSampleRate: 8000,
		sabrOnly: false,
		requiresPoToken: false,
		signatureCipher: false
	};
}

// ---------- cast ----------

const mockDevices: CastDevice[] = [
	{ id: "chromecast-living-room", name: "Living Room", model: "Chromecast Ultra", address: "192.168.1.42" },
	{ id: "chromecast-kitchen", name: "Kitchen Speaker", model: "Nest Hub", address: "192.168.1.57" }
];

let connectedDevice: CastDevice | null = null;
let currentQueue: QueueTrack[] = [];
let currentIndex = 0;
let currentStatus: CastStatus = {
	deviceName: "",
	state: "idle",
	positionSecs: 0,
	durationSecs: 0,
	volume: 0.7
};
let tickTimer: ReturnType<typeof setInterval> | null = null;

function emitStatus() {
	statusEmitter.emit({ ...currentStatus, track: currentStatus.track ? { ...currentStatus.track } : undefined });
}

function stopTicking() {
	if (tickTimer) {
		clearInterval(tickTimer);
		tickTimer = null;
	}
}

function startTicking() {
	stopTicking();
	tickTimer = setInterval(() => {
		if (currentStatus.state !== "playing") return;
		currentStatus.positionSecs += 1;
		if (currentStatus.positionSecs >= currentStatus.durationSecs) {
			advance(1);
			return;
		}
		emitStatus();
	}, 1000);
}

function loadTrack(track: QueueTrack, autoplay: boolean) {
	currentStatus = {
		deviceName: connectedDevice?.name ?? "",
		state: autoplay ? "playing" : "paused",
		track,
		positionSecs: 0,
		durationSecs: track.durationSecs ?? 200,
		volume: currentStatus.volume
	};
	emitStatus();
}

function advance(delta: number) {
	if (currentQueue.length === 0) return;
	currentIndex = Math.max(0, Math.min(currentQueue.length - 1, currentIndex + delta));
	loadTrack(currentQueue[currentIndex], true);
}

export function castStartDiscovery(): void {
	// Simulate discovery latency.
	setTimeout(() => deviceEmitter.emit(mockDevices), 400);
}

export function castConnect(deviceId: string): void {
	const device = mockDevices.find((d) => d.id === deviceId);
	if (!device) throw new Error(`Unknown mock device: ${deviceId}`);
	connectedDevice = device;
	currentStatus = { ...currentStatus, deviceName: device.name, state: "idle" };
	emitStatus();
	startTicking();
}

export function castDisconnect(): void {
	connectedDevice = null;
	stopTicking();
	currentStatus = { deviceName: "", state: "idle", positionSecs: 0, durationSecs: 0, volume: currentStatus.volume };
	emitStatus();
}

export function castPlay(videoId: string, queue?: string[]): void {
	const ids = queue && queue.length > 0 ? queue : [videoId];
	currentQueue = ids
		.map((id) => songsCatalog.find((s) => s.videoId === id))
		.filter((s): s is CatalogSong => Boolean(s))
		.map(({ videoId, title, artists, thumbnailUrl, durationSecs }) => ({ videoId, title, artists, thumbnailUrl, durationSecs }));
	currentIndex = Math.max(0, currentQueue.findIndex((t) => t.videoId === videoId));
	if (currentQueue.length === 0) return;
	loadTrack(currentQueue[currentIndex], true);
	if (!tickTimer) startTicking();
}

export function castQueueAdd(videoId: string): void {
	const song = songsCatalog.find((s) => s.videoId === videoId);
	if (!song) return;
	currentQueue.push({
		videoId: song.videoId,
		title: song.title,
		artists: song.artists,
		thumbnailUrl: song.thumbnailUrl,
		durationSecs: song.durationSecs
	});
}

export function castPause(): void {
	if (currentStatus.state !== "playing") return;
	currentStatus = { ...currentStatus, state: "paused" };
	emitStatus();
}

export function castResume(): void {
	if (!currentStatus.track) return;
	currentStatus = { ...currentStatus, state: "playing" };
	emitStatus();
}

export function castNext(): void {
	advance(1);
}

export function castPrevious(): void {
	advance(-1);
}

export function castSeek(seconds: number): void {
	if (!currentStatus.track) return;
	currentStatus = { ...currentStatus, positionSecs: Math.max(0, Math.min(currentStatus.durationSecs, seconds)) };
	emitStatus();
}

export function castSetVolume(level0to1: number): void {
	currentStatus = { ...currentStatus, volume: Math.max(0, Math.min(1, level0to1)) };
	emitStatus();
}

export function getQueueSnapshot(): { queue: QueueTrack[]; index: number } {
	return { queue: currentQueue, index: currentIndex };
}
