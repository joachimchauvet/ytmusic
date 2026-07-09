<script lang="ts">
	import { appState } from "$lib/state.svelte";
	import Shelf from "$lib/components/Shelf.svelte";
</script>

<svelte:head>
	<title>YT Music</title>
</svelte:head>

<div class="home">
	<header class="page-header">
		<h1>Home</h1>
	</header>

	{#if appState.homeLoading && !appState.home}
		<p class="status">Loading your feed…</p>
	{:else if appState.homeError}
		<p class="status error">Couldn't load your feed: {appState.homeError}</p>
	{:else if appState.home}
		{#each appState.home.sections as section (section.title)}
			<Shelf {section} />
		{/each}
	{/if}
</div>

<style>
	.home {
		padding-bottom: 32px;
	}

	.page-header {
		padding: 24px 24px 8px;
	}

	h1 {
		margin: 0;
		font-size: 28px;
		font-weight: 700;
		letter-spacing: -0.02em;
	}

	.status {
		padding: 24px;
		color: var(--color-text-secondary);
	}

	.status.error {
		color: var(--color-accent);
	}
</style>
