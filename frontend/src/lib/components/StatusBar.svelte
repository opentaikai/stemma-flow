<script lang="ts">
  import { t } from '../i18n';
  import type { JobStatusDto } from '../types';

  let {
    status = { kind: 'idle', text: '', is_error: false },
    busy = false,
    importProgress = null,
    onCancelImport,
  }: {
    status?: JobStatusDto;
    busy?: boolean;
    importProgress?: number | null;
    onCancelImport?: () => void;
  } = $props();
</script>

<footer class={`status-bar${status.is_error ? ' error' : ''}`}>
  {#if busy && status.kind === 'running'}
    <span class="spinner" aria-hidden="true"></span>
  {/if}
  <span class="status-text">{status.text}</span>
  {#if importProgress !== null && status.kind === 'running'}
    <span class="muted">{$t('running.import_progress', { records: importProgress })}</span>
  {/if}
  {#if busy && status.kind === 'running'}
    <button class="link-button" onclick={() => onCancelImport?.()}>
      {$t('common.cancel')}
    </button>
  {/if}
</footer>

<style>
  .status-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 10px;
    border-top: 1px solid var(--border);
    background: var(--panel);
    font-size: 0.85rem;
    min-height: 26px;
  }
  .status-bar.error .status-text {
    color: var(--danger);
  }
  .status-text {
    flex: 1;
  }
  .spinner {
    width: 12px;
    height: 12px;
    border: 2px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
