<script lang="ts">
	import { appState } from "$lib/state.svelte";
	import { formatArtists, formatTime } from "$lib/format";
	import Thumb from "./Thumb.svelte";
</script>

{#if appState.queuePanelOpen}
	<button class="scrim" aria-label="Close queue" onclick={() => appState.toggleQueuePanel()}></button>
	<aside class="panel" aria-label="Queue">
		<div class="header">
			<h2>Queue</h2>
			<button class="close" aria-label="Close queue" onclick={() => appState.toggleQueuePanel()}>
				<svg viewBox="0 0 24 24" fill="currentColor"><path d="m6.4 5 12.6 12.6-1.4 1.4L5 6.4 6.4 5Zm12.6 1.4L6.4 19 5 17.6 17.6 5 19 6.4Z" /></svg>
			</button>
		</div>

		{#if appState.queue.length === 0}
			<p class="empty">Nothing queued yet. Play a song to start a queue.</p>
		{:else}
			<ul class="track-list">
				{#each appState.queue as track (track.videoId)}
					<li>
						<div class="track" class:current={track.videoId === appState.currentTrackId}>
							<Thumb src={track.thumbnailUrl} alt={track.title} size="40px" />
							<div class="meta">
								<span class="title">{track.title}</span>
								<span class="artists">{formatArtists(track.artists)}</span>
							</div>
							{#if track.videoId === appState.currentTrackId}
								<span class="playing-indicator" aria-label="Currently playing">
									<span></span><span></span><span></span>
								</span>
							{:else if track.durationSecs}
								<span class="duration">{formatTime(track.durationSecs)}</span>
							{/if}
						</div>
					</li>
				{/each}
			</ul>
		{/if}
	</aside>
{/if}

<style>
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 30;
		border: none;
		padding: 0;
		background: transparent;
		cursor: default;
	}

	.panel {
		position: fixed;
		top: 0;
		right: 0;
		bottom: var(--player-bar-height);
		width: 360px;
		background: var(--color-surface-raised);
		border-left: 1px solid var(--color-border);
		z-index: 35;
		display: flex;
		flex-direction: column;
		padding: 16px;
		gap: 12px;
		box-shadow: -12px 0 32px rgba(0, 0, 0, 0.4);
	}

	.header {
		display: flex;
		align-items: center;
		justify-content: space-between;
	}

	.header h2 {
		margin: 0;
		font-size: 16px;
	}

	.close {
		width: 28px;
		height: 28px;
		display: flex;
		align-items: center;
		justify-content: center;
		border-radius: 50%;
		color: var(--color-text-secondary);
	}

	.close:hover {
		background: var(--color-surface-hover);
		color: var(--color-text);
	}

	.close svg {
		width: 14px;
		height: 14px;
	}

	.empty {
		font-size: 13px;
		color: var(--color-text-secondary);
	}

	.track-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
		overflow-y: auto;
	}

	.track {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 8px;
		border-radius: var(--radius-md);
	}

	.track:hover {
		background: var(--color-surface-hover);
	}

	.track.current {
		background: rgba(240, 22, 58, 0.1);
	}

	.meta {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
	}

	.title {
		font-size: 13px;
		font-weight: 500;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.track.current .title {
		color: var(--color-accent);
	}

	.artists {
		font-size: 12px;
		color: var(--color-text-secondary);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.duration {
		font-size: 11px;
		color: var(--color-text-muted);
		flex-shrink: 0;
		font-variant-numeric: tabular-nums;
	}

	.playing-indicator {
		display: flex;
		align-items: flex-end;
		gap: 2px;
		height: 14px;
		flex-shrink: 0;
	}

	.playing-indicator span {
		width: 3px;
		background: var(--color-accent);
		border-radius: 1px;
		animation: bounce 1s ease-in-out infinite;
	}

	.playing-indicator span:nth-child(1) {
		height: 6px;
		animation-delay: -0.3s;
	}

	.playing-indicator span:nth-child(2) {
		height: 14px;
		animation-delay: -0.15s;
	}

	.playing-indicator span:nth-child(3) {
		height: 9px;
	}

	@keyframes bounce {
		0%,
		100% {
			transform: scaleY(0.4);
		}
		50% {
			transform: scaleY(1);
		}
	}
</style>
