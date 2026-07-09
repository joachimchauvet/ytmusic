// Local (in-app) audio playback engine. Owns a single HTMLAudioElement and
// exposes imperative controls (load/pause/resume/seek/setVolume) plus a set of
// event callbacks the app state wires into the unified now-playing status.
//
// This is the LOCAL playback target; the CAST target is handled entirely by the
// existing cast:// command/event flow. src/lib/state.svelte.ts routes transport
// controls to whichever target is active.

import type { PlayerStream } from "./types";

/**
 * The ONE place the playable audio URL is derived from a PlayerStream.
 *
 * Today it uses the pre-signed googlevideo URL directly as an `<audio src>`.
 * If direct remote playback later proves unreliable in WKWebView (range /
 * seeking issues), swap this single line to point at a Rust-side proxy, e.g.:
 *   return `stream://localhost/${stream.itag}`;
 * Nothing else in the app needs to change.
 */
export function resolveAudioSrc(stream: PlayerStream): string {
	return stream.url ?? "";
}

/** Whether a resolved stream can actually be played locally right now. */
export function isLocallyPlayable(stream: PlayerStream): boolean {
	return (
		Boolean(stream.url) &&
		!stream.sabrOnly &&
		!stream.requiresPoToken &&
		!stream.signatureCipher
	);
}

function mediaErrorMessage(err: MediaError | null): string {
	switch (err?.code) {
		case MediaError.MEDIA_ERR_ABORTED:
			return "Playback was aborted.";
		case MediaError.MEDIA_ERR_NETWORK:
			return "A network error interrupted playback.";
		case MediaError.MEDIA_ERR_DECODE:
			return "This track couldn't be decoded.";
		case MediaError.MEDIA_ERR_SRC_NOT_SUPPORTED:
			return "This track can't be streamed directly.";
		default:
			return "Playback failed.";
	}
}

export interface LocalPlayerHandlers {
	onLoadedMetadata: (durationSecs: number) => void;
	onTimeUpdate: (positionSecs: number) => void;
	onPlay: () => void;
	onPause: () => void;
	onWaiting: () => void;
	onEnded: () => void;
	onError: (message: string) => void;
}

export class LocalPlayer {
	private audio: HTMLAudioElement | null = null;
	private handlers: LocalPlayerHandlers | null = null;

	/** Create the underlying <audio> element (once) and wire up event listeners. */
	attach(handlers: LocalPlayerHandlers): void {
		this.handlers = handlers;
		if (this.audio || typeof Audio === "undefined") return;

		const a = new Audio();
		a.preload = "auto";
		a.addEventListener("loadedmetadata", () =>
			this.handlers?.onLoadedMetadata(Number.isFinite(a.duration) ? a.duration : 0)
		);
		a.addEventListener("durationchange", () =>
			this.handlers?.onLoadedMetadata(Number.isFinite(a.duration) ? a.duration : 0)
		);
		a.addEventListener("timeupdate", () => this.handlers?.onTimeUpdate(a.currentTime));
		a.addEventListener("play", () => this.handlers?.onPlay());
		a.addEventListener("playing", () => this.handlers?.onPlay());
		a.addEventListener("pause", () => this.handlers?.onPause());
		a.addEventListener("waiting", () => this.handlers?.onWaiting());
		a.addEventListener("ended", () => this.handlers?.onEnded());
		a.addEventListener("error", () => {
			// Ignore spurious errors fired after we intentionally cleared the src.
			if (!a.currentSrc && !a.getAttribute("src")) return;
			this.handlers?.onError(mediaErrorMessage(a.error));
		});
		this.audio = a;
	}

	/** Load a new source and begin playback from the start. */
	async load(src: string, volume: number): Promise<void> {
		if (!this.audio) return;
		this.audio.src = src;
		this.audio.volume = volume;
		this.audio.currentTime = 0;
		try {
			await this.audio.play();
		} catch (err) {
			// AbortError just means a newer load() superseded this one — benign.
			// Anything else (esp. NotAllowedError from the WKWebView autoplay
			// policy) must be surfaced, not swallowed, or playback fails silently.
			const name = (err as DOMException)?.name;
			if (name === "AbortError") return;
			this.handlers?.onError(
				name === "NotAllowedError"
					? "The system blocked playback from starting. Press play to try again."
					: "Couldn't start playback."
			);
		}
	}

	pause(): void {
		this.audio?.pause();
	}

	async resume(): Promise<void> {
		try {
			await this.audio?.play();
		} catch {
			// ignore
		}
	}

	seek(seconds: number): void {
		if (this.audio) this.audio.currentTime = seconds;
	}

	setVolume(level: number): void {
		if (this.audio) this.audio.volume = Math.max(0, Math.min(1, level));
	}

	/** Stop playback and release the current source (e.g. when handing off to cast). */
	stop(): void {
		if (!this.audio) return;
		this.audio.pause();
		this.audio.removeAttribute("src");
		this.audio.load();
	}

	get paused(): boolean {
		return this.audio?.paused ?? true;
	}
}
