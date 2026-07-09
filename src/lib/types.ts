// TypeScript mirrors of the Tauri command contract described in ARCHITECTURE.md
// ("UI ↔ shell contract"). All shapes are camelCase, matching the JSON the
// shell sends/receives. Where the contract only names a shape (e.g. HomeFeed,
// Album, Artist, Playlist) without enumerating fields, this file makes a
// reasonable, minimal choice consistent with the ytm-innertube responsibilities
// described in ARCHITECTURE.md; flagged in the delivery notes as an
// assumption, not a deviation, since the contract left it open.

// ---------- auth ----------

export type AuthState = "signedOut" | "pending" | "signedIn";

export interface AuthAccount {
	name: string;
}

export interface AuthStatus {
	state: AuthState;
	account?: AuthAccount;
}

export interface DeviceFlowInfo {
	verificationUrl: string;
	userCode: string;
}

// ---------- catalog ----------

export type SearchFilter = "songs" | "albums" | "artists" | "playlists";

// An artist credit as sent by the backend (ytm-innertube ArtistRef): a display
// name plus an optional channel/browse id.
export interface ArtistRef {
	name: string;
	id?: string | null;
}

export interface SongResult {
	videoId: string;
	title: string;
	artists: ArtistRef[];
	album?: string;
	durationSecs?: number;
	thumbnailUrl?: string;
}

export interface AlbumResult {
	browseId: string;
	title: string;
	artists: ArtistRef[];
	year?: string;
	thumbnailUrl?: string;
}

export interface ArtistResult {
	browseId: string;
	name: string;
	thumbnailUrl?: string;
}

export interface PlaylistResult {
	browseId: string;
	title: string;
	author?: string;
	trackCount?: number;
	thumbnailUrl?: string;
}

export interface SearchResults {
	songs: SongResult[];
	albums: AlbumResult[];
	artists: ArtistResult[];
	playlists: PlaylistResult[];
}

export type HomeItem =
	| ({ kind: "song" } & SongResult)
	| ({ kind: "album" } & AlbumResult)
	| ({ kind: "artist" } & ArtistResult)
	| ({ kind: "playlist" } & PlaylistResult);

export interface HomeSection {
	title: string;
	items: HomeItem[];
}

export interface HomeFeed {
	sections: HomeSection[];
}

export interface Album {
	browseId: string;
	title: string;
	artists: ArtistRef[];
	year?: string;
	thumbnailUrl?: string;
	tracks: SongResult[];
}

export interface Artist {
	browseId: string;
	name: string;
	thumbnailUrl?: string;
	topSongs: SongResult[];
	albums: AlbumResult[];
}

export interface Playlist {
	browseId: string;
	title: string;
	author?: string;
	thumbnailUrl?: string;
	tracks: SongResult[];
}

export interface QueueTrack {
	videoId: string;
	title: string;
	artists: ArtistRef[];
	thumbnailUrl?: string;
	durationSecs?: number;
}

// ---------- playback ----------

// Mirror of the `resolve_stream(videoId) -> PlayerStream` command. `url` is a
// directly-playable, pre-signed stream URL (Android VR client). When `url` is
// null, or any of `sabrOnly` / `requiresPoToken` / `signatureCipher` is true,
// the track can't be streamed directly and local playback is unavailable.
export interface PlayerStream {
	url?: string | null;
	mimeType: string;
	itag: number;
	bitrate?: number;
	approxDurationMs?: number;
	audioSampleRate?: number;
	sabrOnly: boolean;
	requiresPoToken: boolean;
	signatureCipher: boolean;
}

// ---------- cast ----------

export interface CastDevice {
	id: string;
	name: string;
	model: string;
	address: string;
}

export type CastPlaybackState = "idle" | "buffering" | "playing" | "paused" | "stopped";

export interface CastStatus {
	deviceName: string;
	state: CastPlaybackState;
	track?: QueueTrack;
	positionSecs: number;
	durationSecs: number;
	volume: number;
}
