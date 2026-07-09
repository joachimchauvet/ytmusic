export function formatTime(totalSeconds: number | undefined | null): string {
	if (totalSeconds == null || Number.isNaN(totalSeconds) || totalSeconds < 0) return "0:00";
	const s = Math.floor(totalSeconds);
	const m = Math.floor(s / 60);
	const sec = s % 60;
	return `${m}:${sec.toString().padStart(2, "0")}`;
}

export function formatArtists(artists: string[] | undefined): string {
	if (!artists || artists.length === 0) return "";
	return artists.join(", ");
}
