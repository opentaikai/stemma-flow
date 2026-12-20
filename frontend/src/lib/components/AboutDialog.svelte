<script lang="ts">
  import { t } from '../i18n';

  let {
    version,
    repository,
    licenseName,
    licenseUrl,
    onOpenUrl,
    onReportBug,
    onClose,
  }: {
    version: string;
    repository: string;
    licenseName: string;
    licenseUrl: string;
    onOpenUrl?: (url: string) => void;
    onReportBug?: () => void;
    onClose?: () => void;
  } = $props();
</script>

<div
  class="modal-backdrop"
  role="presentation"
  onclick={(event) => {
    if (event.currentTarget === event.target) onClose?.();
  }}
>
  <div class="modal about-modal" role="dialog" aria-modal="true" aria-label={$t('about.title')}>
    <header>
      <h2>{$t('about.title')}</h2>
      <button onclick={() => onClose?.()}>×</button>
    </header>
    <div class="modal-body">
      <p class="version">{$t('about.version', { version })}</p>
      <dl class="details">
        <dt>{$t('about.project')}</dt>
        <dd>
          <a
            href={repository}
            onclick={(event) => {
              event.preventDefault();
              onOpenUrl?.(repository);
            }}
          >
            {repository}
          </a>
        </dd>
        <dt>{$t('about.license')}</dt>
        <dd>
          <a
            href={licenseUrl}
            onclick={(event) => {
              event.preventDefault();
              onOpenUrl?.(licenseUrl);
            }}
          >
            {licenseName}
          </a>
        </dd>
      </dl>
    </div>
    <footer>
      <button onclick={() => onReportBug?.()}>{$t('menu.report_bug')}</button>
      <button class="primary" onclick={() => onClose?.()}>{$t('common.close')}</button>
    </footer>
  </div>
</div>

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.35);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 50;
  }
  .modal {
    width: min(440px, calc(100vw - 32px));
    background: var(--panel);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 10px;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.25);
    overflow: hidden;
  }
  header,
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 14px;
    border-bottom: 1px solid var(--border);
  }
  footer {
    border-top: 1px solid var(--border);
    border-bottom: 0;
    gap: 8px;
  }
  h2 {
    margin: 0;
    font-size: 1rem;
  }
  .modal-body {
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .version {
    margin: 0;
    color: var(--muted);
    font-size: 0.9rem;
  }
  .details {
    display: grid;
    grid-template-columns: 90px 1fr;
    gap: 6px 12px;
    margin: 6px 0 0;
    font-size: 0.9rem;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    min-width: 0;
  }
  a {
    color: var(--accent);
    word-break: break-all;
  }
  footer {
    justify-content: space-between;
  }
</style>
