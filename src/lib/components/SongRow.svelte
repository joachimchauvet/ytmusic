<script lang="ts">
	import type { SongResult } from "$lib/types";
	import { appState } from "$lib/state.svelte";
	import { formatArtists, formatTime } from "$lib/format";
	import Thumb from "./Thumb.svelte";

	let { song, index }: { song: SongResult; index: number } = $props();

	const isCurrent = $derived(appState.currentTrackId === song.videoId);

	function play() {
		void appState.playSong(song);
	}
</script>

<button class="row" class:current={isCurrent} onclick={play}>
	<span class="index">
		{#if isCurrent}
			<span class="playing-indicator" aria-label="Currently playing">
				<span></span><span></span><span></span>
			</span>
		{:else}
			{index + 1}
		{/if}
	</span>
	<Thumb src={song.thumbnailUrl} alt={song.title} size="40px" />
	<span class="meta">
		<span class="title">{song.title}</span>
		<span class="artists">{formatArtists(song.artists)}{song.album ? ` · ${song.album}` : ""}</span>
	</span>
	<span class="duration">{formatTime(song.durationSecs)}</span>
</button>

<style>
	.row {
		display: flex;
		align-items: center;
		gap: 16px;
		width: 100%;
		padding: 8px 12px;
		border-radius: var(--radius-sm);
		text-align: left;
	}

	.row:hover {
		background: var(--color-surface-hover);
	}

	.row.current .title {
		color: var(--color-accent);
	}

	.index {
		width: 20px;
		flex-shrink: 0;
		text-align: center;
		font-size: 13px;
		color: var(--color-text-secondary);
		font-variant-numeric: tabular-nums;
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

	.artists {
		font-size: 12px;
		color: var(--color-text-secondary);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.duration {
		font-size: 12px;
		color: var(--color-text-muted);
		flex-shrink: 0;
		font-variant-numeric: tabular-nums;
	}

	.playing-indicator {
		display: flex;
		align-items: flex-end;
		justify-content: center;
		gap: 2px;
		height: 12px;
	}

	.playing-indicator span {
		width: 2px;
		background: var(--color-accent);
		border-radius: 1px;
		animation: bounce 1s ease-in-out infinite;
	}

	.playing-indicator span:nth-child(1) {
		height: 5px;
		animation-delay: -0.3s;
	}

	.playing-indicator span:nth-child(2) {
		height: 12px;
		animation-delay: -0.15s;
	}

	.playing-indicator span:nth-child(3) {
		height: 8px;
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
