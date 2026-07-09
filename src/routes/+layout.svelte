<script lang="ts">
	import "$lib/styles/app.css";
	import { onMount } from "svelte";
	import { appState } from "$lib/state.svelte";
	import Sidebar from "$lib/components/Sidebar.svelte";
	import PlayerBar from "$lib/components/PlayerBar.svelte";
	import CastPicker from "$lib/components/CastPicker.svelte";
	import QueuePanel from "$lib/components/QueuePanel.svelte";

	let { children } = $props();

	onMount(() => {
		appState.init();
	});
</script>

<div class="app-shell">
	<div class="body">
		<Sidebar />
		<main class="content">
			{@render children?.()}
		</main>
	</div>
	<PlayerBar />
</div>

<QueuePanel />
<CastPicker />

<style>
	.app-shell {
		display: flex;
		flex-direction: column;
		height: 100vh;
	}

	.body {
		flex: 1;
		display: flex;
		min-height: 0;
	}

	.content {
		flex: 1;
		overflow-y: auto;
		background: linear-gradient(180deg, #171717 0%, var(--color-bg) 320px);
	}
</style>
