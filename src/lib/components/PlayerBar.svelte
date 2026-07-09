<script lang="ts">
	import { appState } from "$lib/state.svelte";
	import { formatArtists, formatTime } from "$lib/format";
	import Thumb from "./Thumb.svelte";

	let dragPosition = $state<number | null>(null);
	let dragVolume = $state<number | null>(null);

	const track = $derived(appState.status?.track ?? null);
	const isPlaying = $derived(appState.status?.state === "playing");
	const duration = $derived(appState.status?.durationSecs ?? track?.durationSecs ?? 0);
	const position = $derived(dragPosition ?? appState.status?.positionSecs ?? 0);
	const volume = $derived(dragVolume ?? appState.status?.volume ?? 0.7);

	const castLabel = $derived(
		appState.connectedDevice ? appState.connectedDevice.name : "Cast to device"
	);

	function onSeekInput(e: Event) {
		dragPosition = Number((e.target as HTMLInputElement).value);
	}

	function onSeekCommit(e: Event) {
		const value = Number((e.target as HTMLInputElement).value);
		dragPosition = null;
		void appState.seek(value);
	}

	function onVolumeInput(e: Event) {
		const value = Number((e.target as HTMLInputElement).value);
		dragVolume = value;
		void appState.setVolume(value);
	}

	function onVolumeCommit() {
		dragVolume = null;
	}

	function toggleCastPicker() {
		if (appState.castPickerOpen) appState.closeCastPicker();
		else appState.openCastPicker();
	}
</script>

<footer class="player-bar">
	{#if appState.playbackError}
		<div class="playback-error" role="alert">
			<span>{appState.playbackError}</span>
			<button class="dismiss" aria-label="Dismiss" onclick={() => appState.dismissPlaybackError()}>
				<svg viewBox="0 0 24 24" fill="currentColor"><path d="m6.4 5 12.6 12.6-1.4 1.4L5 6.4 6.4 5Zm12.6 1.4L6.4 19 5 17.6 17.6 5 19 6.4Z" /></svg>
			</button>
		</div>
	{/if}

	<div class="now-playing">
		<Thumb src={track?.thumbnailUrl} alt={track?.title ?? "Nothing playing"} size="56px" />
		<div class="meta">
			<span class="title" class:muted={!track}>{track?.title ?? "Nothing playing"}</span>
			<span class="artists">{track ? formatArtists(track.artists) : "Cast a song to get started"}</span>
		</div>
	</div>

	<div class="transport">
		<div class="buttons">
			<button
				class="icon-btn"
				aria-label="Previous"
				disabled={!track}
				onclick={() => appState.previous()}
			>
				<svg viewBox="0 0 24 24" fill="currentColor"><path d="M6 6h2v12H6V6Zm3.5 6 10-6v12l-10-6Z" /></svg>
			</button>
			<button
				class="icon-btn play"
				aria-label={isPlaying ? "Pause" : "Play"}
				disabled={!track}
				onclick={() => appState.togglePlayPause()}
			>
				{#if isPlaying}
					<svg viewBox="0 0 24 24" fill="currentColor"><path d="M7 5h4v14H7V5Zm6 0h4v14h-4V5Z" /></svg>
				{:else}
					<svg viewBox="0 0 24 24" fill="currentColor"><path d="M8 5v14l12-7L8 5Z" /></svg>
				{/if}
			</button>
			<button class="icon-btn" aria-label="Next" disabled={!track} onclick={() => appState.next()}>
				<svg viewBox="0 0 24 24" fill="currentColor"><path d="M16 6h2v12h-2V6Zm-2 6L4 18V6l10 6Z" /></svg>
			</button>
		</div>
		<div class="seek">
			<span class="time">{formatTime(position)}</span>
			<input
				type="range"
				min="0"
				max={Math.max(duration, 1)}
				step="1"
				value={position}
				disabled={!track}
				oninput={onSeekInput}
				onchange={onSeekCommit}
				aria-label="Seek"
			/>
			<span class="time">{formatTime(duration)}</span>
		</div>
	</div>

	<div class="side-controls">
		<div class="volume">
			<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"
				><path
					d="M4 9v6h4l5 5V4L8 9H4Zm11.5 3a4.5 4.5 0 0 0-2-3.74v7.47A4.5 4.5 0 0 0 15.5 12Z"
				/></svg
			>
			<input
				type="range"
				min="0"
				max="1"
				step="0.01"
				value={volume}
				oninput={onVolumeInput}
				onchange={onVolumeCommit}
				aria-label="Volume"
			/>
		</div>

		<button
			class="queue-btn"
			class:active={appState.queuePanelOpen}
			aria-label="Toggle queue"
			disabled={appState.queue.length === 0}
			onclick={() => appState.toggleQueuePanel()}
		>
			<svg viewBox="0 0 24 24" fill="currentColor"><path d="M4 6h16v2H4V6Zm0 5h16v2H4v-2Zm0 5h10v2H4v-2Z" /></svg>
		</button>

		<button class="cast-btn" class:connected={appState.connectedDevice} onclick={toggleCastPicker}>
			<svg viewBox="0 0 24 24" fill="currentColor">
				<path
					d="M3 6a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-4v-2h3V7H4v3H2V6a1 1 0 0 1 1-1Zm-1 9h2a3 3 0 0 1 3 3H2v-3Zm0 4h6a5 5 0 0 0-5-5v-2a7 7 0 0 1 7 7H2v-0Z"
				/>
			</svg>
			<span class="cast-label">{castLabel}</span>
			<span class="dot" class:on={appState.connectedDevice}></span>
		</button>
	</div>
</footer>

<style>
	.player-bar {
		position: relative;
		height: var(--player-bar-height);
		flex-shrink: 0;
		display: grid;
		grid-template-columns: 1fr minmax(320px, 640px) 1fr;
		align-items: center;
		gap: 24px;
		padding: 0 16px;
		background: var(--color-surface);
		border-top: 1px solid var(--color-border);
	}

	.now-playing {
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
	}

	.playback-error {
		position: absolute;
		left: 50%;
		bottom: calc(100% + 8px);
		transform: translateX(-50%);
		display: flex;
		align-items: center;
		gap: 10px;
		max-width: 90%;
		padding: 8px 12px;
		border-radius: var(--radius-pill);
		background: rgba(240, 22, 58, 0.14);
		border: 1px solid var(--color-accent);
		color: var(--color-text);
		font-size: 12px;
		font-weight: 500;
		box-shadow: 0 8px 24px rgba(0, 0, 0, 0.4);
		z-index: 20;
	}

	.playback-error .dismiss {
		display: flex;
		align-items: center;
		justify-content: center;
		color: var(--color-text-secondary);
		flex-shrink: 0;
	}

	.playback-error .dismiss:hover {
		color: var(--color-text);
	}

	.playback-error .dismiss svg {
		width: 12px;
		height: 12px;
	}

	.meta {
		display: flex;
		flex-direction: column;
		min-width: 0;
		gap: 2px;
	}

	.title {
		font-size: 13px;
		font-weight: 600;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.title.muted {
		color: var(--color-text-muted);
		font-weight: 500;
	}

	.artists {
		font-size: 12px;
		color: var(--color-text-secondary);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.transport {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 8px;
		width: 100%;
	}

	.buttons {
		display: flex;
		align-items: center;
		gap: 16px;
	}

	.icon-btn {
		width: 32px;
		height: 32px;
		display: flex;
		align-items: center;
		justify-content: center;
		color: var(--color-text-secondary);
		border-radius: 50%;
		transition: color 0.15s ease;
	}

	.icon-btn svg {
		width: 18px;
		height: 18px;
	}

	.icon-btn:hover:not(:disabled) {
		color: var(--color-text);
	}

	.icon-btn:disabled {
		opacity: 0.35;
		cursor: default;
	}

	.icon-btn.play {
		width: 34px;
		height: 34px;
		background: var(--color-text);
		color: #000;
	}

	.icon-btn.play svg {
		width: 20px;
		height: 20px;
	}

	.icon-btn.play:hover:not(:disabled) {
		transform: scale(1.05);
	}

	.seek {
		display: flex;
		align-items: center;
		gap: 8px;
		width: 100%;
	}

	.time {
		font-size: 11px;
		color: var(--color-text-secondary);
		font-variant-numeric: tabular-nums;
		width: 34px;
		flex-shrink: 0;
	}

	.time:last-child {
		text-align: right;
	}

	input[type="range"] {
		-webkit-appearance: none;
		appearance: none;
		width: 100%;
		height: 4px;
		border-radius: var(--radius-pill);
		background: rgba(255, 255, 255, 0.18);
		cursor: pointer;
		accent-color: var(--color-accent);
	}

	input[type="range"]:disabled {
		cursor: default;
		opacity: 0.5;
	}

	.side-controls {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: 16px;
	}

	.volume {
		display: flex;
		align-items: center;
		gap: 8px;
		width: 130px;
	}

	.volume svg {
		width: 18px;
		height: 18px;
		color: var(--color-text-secondary);
		flex-shrink: 0;
	}

	.queue-btn {
		width: 32px;
		height: 32px;
		display: flex;
		align-items: center;
		justify-content: center;
		color: var(--color-text-secondary);
		border-radius: var(--radius-sm);
	}

	.queue-btn svg {
		width: 18px;
		height: 18px;
	}

	.queue-btn:hover:not(:disabled) {
		color: var(--color-text);
		background: var(--color-surface-hover);
	}

	.queue-btn.active {
		color: var(--color-accent);
	}

	.queue-btn:disabled {
		opacity: 0.35;
		cursor: default;
	}

	.cast-btn {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 6px 12px;
		border-radius: var(--radius-pill);
		border: 1px solid var(--color-border);
		color: var(--color-text-secondary);
		font-size: 12px;
		font-weight: 600;
		max-width: 180px;
	}

	.cast-btn svg {
		width: 16px;
		height: 16px;
		flex-shrink: 0;
	}

	.cast-btn:hover {
		color: var(--color-text);
		border-color: rgba(255, 255, 255, 0.24);
	}

	.cast-btn.connected {
		color: var(--color-accent);
		border-color: var(--color-accent);
	}

	.cast-label {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.dot {
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--color-text-muted);
		flex-shrink: 0;
	}

	.dot.on {
		background: var(--color-accent);
		box-shadow: 0 0 0 3px rgba(240, 22, 58, 0.2);
	}
</style>
