<script lang="ts">
	import { appState } from "$lib/state.svelte";
</script>

{#if appState.castPickerOpen}
	<div class="scrim">
		<button class="scrim-backdrop" aria-label="Close cast picker" onclick={() => appState.closeCastPicker()}></button>
		<div
			class="popover"
			role="dialog"
			aria-label="Cast devices"
		>
			<div class="header">
				<h2>Cast to</h2>
				<button class="close" aria-label="Close" onclick={() => appState.closeCastPicker()}>
					<svg viewBox="0 0 24 24" fill="currentColor"><path d="m6.4 5 12.6 12.6-1.4 1.4L5 6.4 6.4 5Zm12.6 1.4L6.4 19 5 17.6 17.6 5 19 6.4Z" /></svg>
				</button>
			</div>

			{#if appState.connectedDevice}
				<div class="connected-card">
					<div class="dot on"></div>
					<div class="connected-meta">
						<span class="name">{appState.connectedDevice.name}</span>
						<span class="sub">{appState.connectedDevice.model} · Connected</span>
					</div>
					<button class="disconnect" onclick={() => appState.disconnect()}>Disconnect</button>
				</div>
			{/if}

			<div class="list-header">
				<span>Available devices</span>
				{#if appState.discovering}
					<span class="scanning">Scanning…</span>
				{/if}
			</div>

			{#if appState.devices.length === 0 && !appState.discovering}
				<p class="empty">No devices found on your network yet.</p>
			{/if}

			<ul class="device-list">
				{#each appState.devices as device (device.id)}
					<li>
						<button
							class="device"
							class:current={appState.connectedDevice?.id === device.id}
							disabled={appState.connectingId === device.id}
							onclick={() => appState.connectTo(device)}
						>
							<svg viewBox="0 0 24 24" fill="currentColor" class="device-icon">
								<path
									d="M3 6a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1h-4v-2h3V7H4v3H2V6a1 1 0 0 1 1-1Zm-1 9h2a3 3 0 0 1 3 3H2v-3Zm0 4h6a5 5 0 0 0-5-5v-2a7 7 0 0 1 7 7H2v-0Z"
								/>
							</svg>
							<span class="device-meta">
								<span class="name">{device.name}</span>
								<span class="sub">{device.model} · {device.address}</span>
							</span>
							{#if appState.connectingId === device.id}
								<span class="status">Connecting…</span>
							{:else if appState.connectedDevice?.id === device.id}
								<span class="status">Connected</span>
							{/if}
						</button>
					</li>
				{/each}
			</ul>
		</div>
	</div>
{/if}

<style>
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 40;
		display: flex;
		align-items: flex-end;
		justify-content: flex-end;
		padding: 0 16px calc(var(--player-bar-height) + 16px) 0;
	}

	.scrim-backdrop {
		position: fixed;
		inset: 0;
		background: rgba(0, 0, 0, 0.5);
		border: none;
		padding: 0;
		cursor: default;
	}

	.popover {
		position: relative;
		width: 340px;
		max-height: 70vh;
		display: flex;
		flex-direction: column;
		background: var(--color-surface-raised);
		border: 1px solid var(--color-border);
		border-radius: var(--radius-lg);
		box-shadow: 0 16px 48px rgba(0, 0, 0, 0.5);
		padding: 16px;
		gap: 12px;
	}

	.header {
		display: flex;
		align-items: center;
		justify-content: space-between;
	}

	.header h2 {
		margin: 0;
		font-size: 15px;
	}

	.close {
		width: 28px;
		height: 28px;
		display: flex;
		align-items: center;
		justify-content: center;
		border-radius: 50%;
		color: var(--color-text-secondary);
	}

	.close:hover {
		background: var(--color-surface-hover);
		color: var(--color-text);
	}

	.close svg {
		width: 14px;
		height: 14px;
	}

	.connected-card {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 10px 12px;
		border-radius: var(--radius-md);
		background: rgba(240, 22, 58, 0.1);
		border: 1px solid rgba(240, 22, 58, 0.3);
	}

	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		flex-shrink: 0;
	}

	.dot.on {
		background: var(--color-accent);
		box-shadow: 0 0 0 3px rgba(240, 22, 58, 0.2);
	}

	.connected-meta {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
	}

	.name {
		font-size: 13px;
		font-weight: 600;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.sub {
		font-size: 11px;
		color: var(--color-text-secondary);
	}

	.disconnect {
		font-size: 12px;
		font-weight: 600;
		color: var(--color-text-secondary);
		padding: 4px 8px;
		border-radius: var(--radius-sm);
		flex-shrink: 0;
	}

	.disconnect:hover {
		color: var(--color-text);
		background: var(--color-surface-hover);
	}

	.list-header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		font-size: 11px;
		text-transform: uppercase;
		letter-spacing: 0.04em;
		color: var(--color-text-muted);
	}

	.scanning {
		color: var(--color-text-secondary);
	}

	.empty {
		font-size: 13px;
		color: var(--color-text-secondary);
		margin: 8px 0;
	}

	.device-list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
		overflow-y: auto;
	}

	.device {
		display: flex;
		align-items: center;
		gap: 12px;
		width: 100%;
		padding: 8px;
		border-radius: var(--radius-md);
		text-align: left;
	}

	.device:hover:not(:disabled) {
		background: var(--color-surface-hover);
	}

	.device:disabled {
		opacity: 0.6;
		cursor: default;
	}

	.device-icon {
		width: 20px;
		height: 20px;
		color: var(--color-text-secondary);
		flex-shrink: 0;
	}

	.device.current .device-icon {
		color: var(--color-accent);
	}

	.device-meta {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
	}

	.status {
		font-size: 11px;
		color: var(--color-accent);
		flex-shrink: 0;
	}
</style>
