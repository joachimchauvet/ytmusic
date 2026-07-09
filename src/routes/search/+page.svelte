<script lang="ts">
	import { appState } from "$lib/state.svelte";
	import type { SearchFilter } from "$lib/types";
	import MediaCard from "$lib/components/MediaCard.svelte";
	import SongRow from "$lib/components/SongRow.svelte";

	let query = $state("");
	let filter = $state<SearchFilter | undefined>(undefined);
	let debounceHandle: ReturnType<typeof setTimeout> | null = null;

	const chips: { value: SearchFilter | undefined; label: string }[] = [
		{ value: undefined, label: "All" },
		{ value: "songs", label: "Songs" },
		{ value: "albums", label: "Albums" },
		{ value: "artists", label: "Artists" },
		{ value: "playlists", label: "Playlists" }
	];

	function runNow() {
		void appState.runSearch(query, filter);
	}

	function onInput() {
		if (debounceHandle) clearTimeout(debounceHandle);
		debounceHandle = setTimeout(runNow, 300);
	}

	function selectChip(value: SearchFilter | undefined) {
		filter = value;
		runNow();
	}

	const results = $derived(appState.searchResults);
	const hasAnyResults = $derived(
		results
			? results.songs.length + results.albums.length + results.artists.length + results.playlists.length > 0
			: false
	);
	const showSongs = $derived(!filter || filter === "songs");
	const showAlbums = $derived(!filter || filter === "albums");
	const showArtists = $derived(!filter || filter === "artists");
	const showPlaylists = $derived(!filter || filter === "playlists");
</script>

<svelte:head>
	<title>Search · YT Music</title>
</svelte:head>

<div class="search-page">
	<header class="page-header">
		<div class="search-box">
			<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"
				><circle cx="11" cy="11" r="7" /><path d="m21 21-4.3-4.3" /></svg
			>
			<input
				type="search"
				placeholder="Search songs, albums, artists, playlists"
				bind:value={query}
				oninput={onInput}
				aria-label="Search"
			/>
		</div>

		<div class="chips" role="group" aria-label="Filter results">
			{#each chips as chip (chip.label)}
				<button class="chip" class:active={filter === chip.value} onclick={() => selectChip(chip.value)}>
					{chip.label}
				</button>
			{/each}
		</div>
	</header>

	{#if appState.searching}
		<p class="status">Searching…</p>
	{:else if query.trim() === ""}
		<p class="status">Search for a song, album, artist or playlist.</p>
	{:else if !hasAnyResults}
		<p class="status">No results for "{query}".</p>
	{:else}
		<div class="results">
			{#if showSongs && results && results.songs.length > 0}
				<section>
					<h2>Songs</h2>
					<div class="song-list">
						{#each results.songs as song, i (song.videoId)}
							<SongRow {song} index={i} />
						{/each}
					</div>
				</section>
			{/if}

			{#if showAlbums && results && results.albums.length > 0}
				<section>
					<h2>Albums</h2>
					<div class="card-grid">
						{#each results.albums as album (album.browseId)}
							<MediaCard item={{ kind: "album", ...album }} />
						{/each}
					</div>
				</section>
			{/if}

			{#if showArtists && results && results.artists.length > 0}
				<section>
					<h2>Artists</h2>
					<div class="card-grid">
						{#each results.artists as artist (artist.browseId)}
							<MediaCard item={{ kind: "artist", ...artist }} />
						{/each}
					</div>
				</section>
			{/if}

			{#if showPlaylists && results && results.playlists.length > 0}
				<section>
					<h2>Playlists</h2>
					<div class="card-grid">
						{#each results.playlists as playlist (playlist.browseId)}
							<MediaCard item={{ kind: "playlist", ...playlist }} />
						{/each}
					</div>
				</section>
			{/if}
		</div>
	{/if}
</div>

<style>
	.search-page {
		padding: 24px 24px 32px;
	}

	.page-header {
		display: flex;
		flex-direction: column;
		gap: 16px;
		margin-bottom: 16px;
	}

	.search-box {
		display: flex;
		align-items: center;
		gap: 12px;
		max-width: 480px;
		padding: 10px 16px;
		border-radius: var(--radius-pill);
		background: var(--color-surface-raised);
		border: 1px solid var(--color-border);
	}

	.search-box:focus-within {
		border-color: var(--color-accent);
	}

	.search-box svg {
		width: 18px;
		height: 18px;
		color: var(--color-text-secondary);
		flex-shrink: 0;
	}

	.search-box input {
		flex: 1;
		background: none;
		border: none;
		outline: none;
		font-size: 14px;
		color: var(--color-text);
	}

	.search-box input::placeholder {
		color: var(--color-text-muted);
	}

	.chips {
		display: flex;
		gap: 8px;
	}

	.chip {
		padding: 6px 14px;
		border-radius: var(--radius-pill);
		background: var(--color-surface-raised);
		border: 1px solid var(--color-border);
		font-size: 13px;
		font-weight: 600;
		color: var(--color-text-secondary);
	}

	.chip:hover {
		border-color: rgba(255, 255, 255, 0.24);
		color: var(--color-text);
	}

	.chip.active {
		background: var(--color-text);
		color: #000;
		border-color: var(--color-text);
	}

	.status {
		color: var(--color-text-secondary);
		padding: 8px 0;
	}

	.results {
		display: flex;
		flex-direction: column;
		gap: 28px;
	}

	h2 {
		margin: 0 0 8px;
		font-size: 16px;
		font-weight: 700;
	}

	.song-list {
		display: flex;
		flex-direction: column;
		max-width: 720px;
	}

	.card-grid {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}
</style>
