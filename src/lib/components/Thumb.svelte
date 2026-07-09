<script lang="ts">
	let {
		src,
		alt,
		round = false,
		size = "100%"
	}: { src?: string; alt: string; round?: boolean; size?: string } = $props();
</script>

<div class="thumb" class:round style="width: {size}; height: {size};">
	{#if src}
		<img {src} {alt} loading="lazy" />
	{:else}
		<div class="fallback" aria-hidden="true">
			<svg viewBox="0 0 24 24" fill="currentColor"><path d="M9 18V5l12-2v13" /><circle cx="6" cy="18" r="3" /><circle cx="18" cy="16" r="3" /></svg>
		</div>
	{/if}
</div>

<style>
	.thumb {
		border-radius: var(--radius-sm);
		overflow: hidden;
		background: var(--color-surface-raised);
		flex-shrink: 0;
	}

	.thumb.round {
		border-radius: 50%;
	}

	img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		display: block;
	}

	.fallback {
		width: 100%;
		height: 100%;
		display: flex;
		align-items: center;
		justify-content: center;
		color: var(--color-text-muted);
	}

	.fallback svg {
		width: 40%;
		height: 40%;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.5;
	}
</style>
