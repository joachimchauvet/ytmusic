<script lang="ts">
	import { page } from "$app/state";

	const links = [
		{ href: "/", label: "Home", icon: "home" },
		{ href: "/search", label: "Search", icon: "search" },
		{ href: "/library", label: "Library", icon: "library" }
	] as const;

	function isActive(href: string): boolean {
		if (href === "/") return page.url.pathname === "/";
		return page.url.pathname.startsWith(href);
	}
</script>

<nav class="sidebar" aria-label="Main">
	<div class="brand">
		<span class="brand-mark" aria-hidden="true"></span>
		<span class="brand-name">YT Music</span>
	</div>

	<ul class="nav-list">
		{#each links as link (link.href)}
			<li>
				<a href={link.href} class="nav-link" class:active={isActive(link.href)} aria-current={isActive(link.href) ? "page" : undefined}>
					<span class="icon" aria-hidden="true">
						{#if link.icon === "home"}
							<svg viewBox="0 0 24 24" fill="currentColor"><path d="M12 3.2 3 10.5V21h6v-6.5h6V21h6V10.5L12 3.2Z" /></svg>
						{:else if link.icon === "search"}
							<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="11" cy="11" r="7" /><path d="m21 21-4.3-4.3" /></svg>
						{:else}
							<svg viewBox="0 0 24 24" fill="currentColor"><path d="M4 4h4v16H4V4Zm6 4h4v12h-4V8Zm6-6h4v18h-4V2Z" /></svg>
						{/if}
					</span>
					<span>{link.label}</span>
				</a>
			</li>
		{/each}
	</ul>
</nav>

<style>
	.sidebar {
		width: var(--sidebar-width);
		flex-shrink: 0;
		background: var(--color-sidebar);
		border-right: 1px solid var(--color-border);
		display: flex;
		flex-direction: column;
		padding: 20px 12px;
		height: 100%;
		overflow-y: auto;
	}

	.brand {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 4px 12px 24px;
	}

	.brand-mark {
		width: 24px;
		height: 24px;
		border-radius: 50%;
		background: var(--color-accent);
		flex-shrink: 0;
	}

	.brand-name {
		font-size: 16px;
		font-weight: 700;
		letter-spacing: -0.01em;
	}

	.nav-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.nav-link {
		display: flex;
		align-items: center;
		gap: 16px;
		padding: 10px 12px;
		border-radius: var(--radius-sm);
		color: var(--color-text-secondary);
		font-size: 14px;
		font-weight: 500;
		transition:
			background 0.15s ease,
			color 0.15s ease;
	}

	.nav-link:hover {
		background: var(--color-surface-hover);
		color: var(--color-text);
	}

	.nav-link.active {
		background: var(--color-surface-raised);
		color: var(--color-text);
	}

	.icon {
		width: 20px;
		height: 20px;
		display: inline-flex;
	}

	.icon svg {
		width: 100%;
		height: 100%;
	}
</style>
