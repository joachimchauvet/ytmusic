export function formatTime(totalSeconds: number | undefined | null): string {
	if (totalSeconds == null || Number.isNaN(totalSeconds) || totalSeconds < 0) return "0:00";
	const s = Math.floor(totalSeconds);
	const m = Math.floor(s / 60);
	const sec = s % 60;
	return `${m}:${sec.toString().padStart(2, "0")}`;
}

// Accepts the backend ArtistRef shape ({ name }) and, defensively, plain
// strings (used by mock data), so it renders correctly in both modes.
export function formatArtists(
	artists: ReadonlyArray<{ name: string } | string> | undefined
): string {
	if (!artists || artists.length === 0) return "";
	return artists
		.map((a) => (typeof a === "string" ? a : (a?.name ?? "")))
		.filter(Boolean)
		.join(", ");
}
