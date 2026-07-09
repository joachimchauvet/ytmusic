<script lang="ts">
	import { appState } from "$lib/state.svelte";

	type Method = null | "cookie" | "oauth";

	let method = $state<Method>(null);
	let clientId = $state("");
	let clientSecret = $state("");
	let cookie = $state("");

	function chooseCookie() {
		appState.authError = null;
		method = "cookie";
	}

	function chooseOauth() {
		appState.authError = null;
		method = "oauth";
	}

	function submitCookie(e: Event) {
		e.preventDefault();
		if (!cookie.trim()) return;
		void appState.signInWithCookie(cookie.trim());
	}

	function submitCredentials(e: Event) {
		e.preventDefault();
		if (!clientId.trim() || !clientSecret.trim()) return;
		void appState.startDeviceFlow(clientId.trim(), clientSecret.trim());
	}

	function back() {
		method = null;
		appState.authError = null;
		appState.cancelDeviceFlow();
	}
</script>

<svelte:head>
	<title>Library · YT Music</title>
</svelte:head>

<div class="library-page">
	<header class="page-header">
		<h1>Library</h1>
	</header>

	{#if appState.auth.state === "signedIn"}
		<div class="signed-in">
			<div class="account-row">
				<div class="avatar" aria-hidden="true">{appState.auth.account?.name?.charAt(0) ?? "?"}</div>
				<div class="account-meta">
					<span class="name">{appState.auth.account?.name ?? "Signed in"}</span>
					<span class="sub">Signed in to YouTube Music</span>
				</div>
				<button class="secondary" onclick={() => appState.signOut()}>Sign out</button>
			</div>

			<div class="empty-state">
				<p>Your library is empty right now.</p>
				<p class="muted">Playlists, albums and artists you save will show up here.</p>
			</div>
		</div>
	{:else}
		<div class="signed-out">
			<div class="hero">
				<div class="hero-icon" aria-hidden="true">
					<svg viewBox="0 0 24 24" fill="currentColor"><path d="M4 4h4v16H4V4Zm6 4h4v12h-4V8Zm6-6h4v18h-4V2Z" /></svg>
				</div>
				<h2>Sign in to see your library</h2>
				<p class="muted">Your playlists, liked songs and subscriptions live here once you're signed in.</p>

				{#if appState.auth.state === "pending" && appState.deviceFlow}
					<div class="device-flow">
						<p>
							On any device, go to
							<a href={appState.deviceFlow.verificationUrl} target="_blank" rel="noreferrer">
								{appState.deviceFlow.verificationUrl}
							</a>
							and enter this code:
						</p>
						<div class="user-code">{appState.deviceFlow.userCode}</div>
						<p class="waiting">
							<span class="spinner" aria-hidden="true"></span>
							Waiting for confirmation…
						</p>
						<button class="secondary" onclick={back}>Cancel</button>
					</div>
				{:else if method === "cookie"}
					<form class="auth-form" onsubmit={submitCookie}>
						<label>
							<span>Cookie header</span>
							<textarea
								bind:value={cookie}
								rows="4"
								placeholder="VISITOR_INFO1_LIVE=…; SID=…; HSID=…; SSID=…; APISID=…; SAPISID=…"
								required
							></textarea>
						</label>
						<div class="hint">
							<p>Paste your signed-in <code>Cookie</code> header from a browser:</p>
							<ol>
								<li>Open <strong>music.youtube.com</strong> while signed in.</li>
								<li>Open DevTools → <strong>Network</strong> tab.</li>
								<li>Click any request to <strong>music.youtube.com</strong>.</li>
								<li>Under Request Headers, copy the full <strong>Cookie</strong> value.</li>
							</ol>
						</div>
						{#if appState.authError}
							<p class="error">{appState.authError}</p>
						{/if}
						<div class="form-actions">
							<button type="button" class="secondary" onclick={back}>Back</button>
							<button type="submit" class="primary" disabled={appState.authBusy}>
								{appState.authBusy ? "Signing in…" : "Sign in"}
							</button>
						</div>
					</form>
				{:else if method === "oauth"}
					<form class="auth-form" onsubmit={submitCredentials}>
						<label>
							<span>OAuth client ID</span>
							<input type="text" bind:value={clientId} placeholder="xxxxxxxx.apps.googleusercontent.com" required />
						</label>
						<label>
							<span>OAuth client secret</span>
							<input type="password" bind:value={clientSecret} placeholder="Client secret" required />
						</label>
						<p class="hint">
							Create a Google Cloud OAuth client of type "TVs and Limited Input devices" and paste its
							credentials here.
						</p>
						{#if appState.authError}
							<p class="error">{appState.authError}</p>
						{/if}
						<div class="form-actions">
							<button type="button" class="secondary" onclick={back}>Back</button>
							<button type="submit" class="primary" disabled={appState.authBusy}>
								{appState.authBusy ? "Starting…" : "Continue"}
							</button>
						</div>
					</form>
				{:else}
					<div class="method-picker">
						<button class="method-card" onclick={chooseCookie}>
							<span class="method-badge">Recommended</span>
							<span class="method-title">Sign in with cookie</span>
							<span class="method-desc">
								Paste your browser's cookie header — the quickest way in, no setup required.
							</span>
						</button>
						<button class="method-link" onclick={chooseOauth}>
							Advanced: sign in with an OAuth client
						</button>
					</div>
				{/if}
			</div>
		</div>
	{/if}
</div>

<style>
	.library-page {
		padding: 24px 24px 32px;
	}

	.page-header {
		margin-bottom: 24px;
	}

	h1 {
		margin: 0;
		font-size: 28px;
		font-weight: 700;
		letter-spacing: -0.02em;
	}

	.signed-out {
		display: flex;
		justify-content: center;
	}

	.hero {
		display: flex;
		flex-direction: column;
		align-items: center;
		text-align: center;
		gap: 12px;
		max-width: 420px;
		padding: 48px 32px;
		background: var(--color-surface-raised);
		border-radius: var(--radius-lg);
		border: 1px solid var(--color-border);
	}

	.hero-icon {
		width: 56px;
		height: 56px;
		display: flex;
		align-items: center;
		justify-content: center;
		border-radius: 50%;
		background: rgba(240, 22, 58, 0.12);
		color: var(--color-accent);
		margin-bottom: 8px;
	}

	.hero-icon svg {
		width: 28px;
		height: 28px;
	}

	h2 {
		margin: 0;
		font-size: 18px;
	}

	.muted {
		color: var(--color-text-secondary);
		font-size: 13px;
		margin: 0 0 8px;
	}

	button.primary {
		margin-top: 8px;
		padding: 10px 24px;
		border-radius: var(--radius-pill);
		background: var(--color-accent);
		color: #fff;
		font-weight: 700;
		font-size: 14px;
	}

	button.primary:hover:not(:disabled) {
		background: var(--color-accent-hover);
	}

	button.primary:disabled {
		opacity: 0.6;
		cursor: default;
	}

	button.secondary {
		padding: 8px 18px;
		border-radius: var(--radius-pill);
		border: 1px solid var(--color-border);
		color: var(--color-text-secondary);
		font-weight: 600;
		font-size: 13px;
	}

	button.secondary:hover {
		color: var(--color-text);
		border-color: rgba(255, 255, 255, 0.24);
	}

	.method-picker {
		display: flex;
		flex-direction: column;
		align-items: stretch;
		gap: 14px;
		width: 100%;
		margin-top: 8px;
	}

	.method-card {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 6px;
		text-align: left;
		padding: 16px 18px;
		border-radius: var(--radius-lg);
		background: var(--color-surface);
		border: 1px solid var(--color-border);
		transition: border-color 0.15s ease, background 0.15s ease;
	}

	.method-card:hover {
		border-color: var(--color-accent);
		background: rgba(240, 22, 58, 0.06);
	}

	.method-badge {
		align-self: flex-start;
		font-size: 10px;
		font-weight: 700;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--color-accent);
		background: rgba(240, 22, 58, 0.12);
		padding: 3px 8px;
		border-radius: var(--radius-pill);
	}

	.method-title {
		font-size: 15px;
		font-weight: 700;
		color: var(--color-text);
	}

	.method-desc {
		font-size: 12px;
		color: var(--color-text-secondary);
		line-height: 1.4;
	}

	.method-link {
		align-self: center;
		font-size: 12px;
		font-weight: 600;
		color: var(--color-text-secondary);
		padding: 4px 8px;
	}

	.method-link:hover {
		color: var(--color-text);
		text-decoration: underline;
	}

	.auth-form {
		display: flex;
		flex-direction: column;
		gap: 12px;
		width: 100%;
		text-align: left;
		margin-top: 8px;
	}

	.auth-form label {
		display: flex;
		flex-direction: column;
		gap: 4px;
		font-size: 12px;
		color: var(--color-text-secondary);
	}

	.auth-form input,
	.auth-form textarea {
		padding: 8px 12px;
		border-radius: var(--radius-sm);
		background: var(--color-surface);
		border: 1px solid var(--color-border);
		font-size: 13px;
		outline: none;
		font-family: inherit;
		color: var(--color-text);
	}

	.auth-form textarea {
		resize: vertical;
		min-height: 72px;
		line-height: 1.4;
		word-break: break-all;
	}

	.auth-form input:focus,
	.auth-form textarea:focus {
		border-color: var(--color-accent);
	}

	.hint {
		font-size: 11px;
		color: var(--color-text-muted);
		margin: 0;
	}

	.hint p {
		margin: 0 0 4px;
	}

	.hint ol {
		margin: 0;
		padding-left: 16px;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	.hint code {
		font-family: ui-monospace, monospace;
		font-size: 10px;
		padding: 1px 4px;
		border-radius: var(--radius-sm);
		background: var(--color-surface);
		border: 1px solid var(--color-border);
	}

	.error {
		font-size: 12px;
		color: var(--color-accent);
		margin: 0;
	}

	.form-actions {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
		margin-top: 4px;
	}

	.device-flow {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 10px;
		margin-top: 8px;
	}

	.device-flow a {
		color: var(--color-accent);
		text-decoration: underline;
	}

	.user-code {
		font-size: 26px;
		font-weight: 700;
		letter-spacing: 0.08em;
		padding: 10px 20px;
		border-radius: var(--radius-md);
		background: var(--color-surface);
		border: 1px solid var(--color-border);
	}

	.waiting {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: 12px;
		color: var(--color-text-secondary);
		margin: 0;
	}

	.spinner {
		width: 12px;
		height: 12px;
		border-radius: 50%;
		border: 2px solid rgba(255, 255, 255, 0.2);
		border-top-color: var(--color-accent);
		animation: spin 0.8s linear infinite;
	}

	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}

	.signed-in {
		display: flex;
		flex-direction: column;
		gap: 24px;
	}

	.account-row {
		display: flex;
		align-items: center;
		gap: 16px;
		padding: 16px;
		background: var(--color-surface-raised);
		border-radius: var(--radius-lg);
		border: 1px solid var(--color-border);
	}

	.avatar {
		width: 48px;
		height: 48px;
		border-radius: 50%;
		background: var(--color-accent);
		color: #fff;
		display: flex;
		align-items: center;
		justify-content: center;
		font-weight: 700;
		font-size: 18px;
		flex-shrink: 0;
	}

	.account-meta {
		display: flex;
		flex-direction: column;
		flex: 1;
	}

	.name {
		font-weight: 700;
		font-size: 15px;
	}

	.sub {
		font-size: 12px;
		color: var(--color-text-secondary);
	}

	.empty-state {
		text-align: center;
		padding: 48px;
		color: var(--color-text-secondary);
	}

	.empty-state p {
		margin: 4px 0;
	}
</style>
