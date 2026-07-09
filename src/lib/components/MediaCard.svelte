<script lang="ts">
	import type { HomeItem } from "$lib/types";
	import { appState } from "$lib/state.svelte";
	import { formatArtists } from "$lib/format";
	import Thumb from "./Thumb.svelte";

	let { item }: { item: HomeItem } = $props();

	const title = $derived(item.kind === "artist" ? item.name : item.title);
	const subtitle = $derived(
		item.kind === "song"
			? formatArtists(item.artists)
			: item.kind === "album"
				? formatArtists(item.artists)
				: item.kind === "artist"
					? "Artist"
					: (item.author ?? "Playlist")
	);
	const playable = $derived(item.kind === "song");
	const round = $derived(item.kind === "artist");

	function handleClick() {
		if (item.kind === "song") void appState.playSong(item);
	}
</script>

<button class="card" class:round-card={round} class:playable onclick={handleClick} disabled={!playable}>
	<div class="art">
		<Thumb src={item.thumbnailUrl} alt={title} {round} />
		{#if playable}
			<span class="play-overlay" aria-hidden="true">
				<svg viewBox="0 0 24 24" fill="currentColor"><path d="M8 5v14l12-7L8 5Z" /></svg>
			</span>
		{/if}
	</div>
	<span class="title">{title}</span>
	<span class="subtitle">{subtitle}</span>
</button>

<style>
	.card {
		display: flex;
		flex-direction: column;
		gap: 6px;
		width: 160px;
		flex-shrink: 0;
		text-align: left;
		padding: 10px;
		border-radius: var(--radius-md);
		background: transparent;
		transition: background 0.15s ease;
	}

	.card.playable {
		cursor: pointer;
	}

	.card:not(.playable) {
		cursor: default;
	}

	.card.playable:hover {
		background: var(--color-surface-hover);
	}

	.art {
		position: relative;
		width: 140px;
		height: 140px;
	}

	.round-card .art {
		display: flex;
		justify-content: center;
	}

	.play-overlay {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		background: rgba(0, 0, 0, 0.35);
		opacity: 0;
		transition: opacity 0.15s ease;
		border-radius: var(--radius-sm);
	}

	.play-overlay svg {
		width: 40px;
		height: 40px;
		color: #fff;
		filter: drop-shadow(0 2px 6px rgba(0, 0, 0, 0.5));
	}

	.card.playable:hover .play-overlay {
		opacity: 1;
	}

	.title {
		font-size: 13px;
		font-weight: 600;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.round-card .title {
		text-align: center;
	}

	.subtitle {
		font-size: 12px;
		color: var(--color-text-secondary);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.round-card .subtitle {
		text-align: center;
	}
</style>
