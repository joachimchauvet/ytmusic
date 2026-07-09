<script lang="ts">
	import type { HomeSection } from "$lib/types";
	import MediaCard from "./MediaCard.svelte";

	let { section }: { section: HomeSection } = $props();
</script>

<section class="shelf">
	<h2>{section.title}</h2>
	<div class="row">
		{#each section.items as item (item.kind + ("videoId" in item ? item.videoId : item.browseId))}
			<MediaCard {item} />
		{/each}
	</div>
</section>

<style>
	.shelf {
		padding: 8px 0 4px;
	}

	h2 {
		margin: 0 0 8px;
		padding: 0 24px;
		font-size: 20px;
		font-weight: 700;
		letter-spacing: -0.01em;
	}

	.row {
		display: flex;
		gap: 8px;
		overflow-x: auto;
		padding: 4px 24px 12px;
		scroll-snap-type: x proximity;
	}
</style>
