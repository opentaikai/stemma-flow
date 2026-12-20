<script lang="ts">
  import { availableLanguages, t } from '../i18n';
  import type { AppConfig, ThemeMode } from '../types';

  let {
    config,
    surnameFirst = false,
    onSave,
    onClose,
  }: {
    config: AppConfig;
    surnameFirst?: boolean;
    onSave?: (config: AppConfig, surnameFirst: boolean) => void;
    onClose?: () => void;
  } = $props();

  let theme = $state<ThemeMode>('Light');
  let fontSize = $state(18);
  let language = $state('en');
  let reversePlaces = $state(false);
  let surnameFirstLocal = $state(false);

  $effect(() => {
    theme = config.theme;
    fontSize = config.font_size;
    language = config.language;
    reversePlaces = config.reverse_place_names;
    surnameFirstLocal = surnameFirst;
  });

  function save(): void {
    onSave?.(
      {
        ...config,
        theme,
        font_size: Number(fontSize),
        language,
        reverse_place_names: reversePlaces,
      },
      surnameFirstLocal,
    );
  }
</script>

<div
  class="modal-backdrop"
  role="presentation"
  onclick={(event) => {
    if (event.currentTarget === event.target) onClose?.();
  }}
>
  <div class="modal" role="dialog" aria-modal="true" aria-label={$t('app.settings')}>
    <header>
      <h2>{$t('app.settings')}</h2>
      <button onclick={() => onClose?.()}>×</button>
    </header>
    <div class="modal-body">
      <label>
        {$t('settings.theme')}
        <select bind:value={theme}>
          <option value="Light">{$t('common.light')}</option>
          <option value="Dark">{$t('common.dark')}</option>
          <option value="System">{$t('common.system')}</option>
        </select>
      </label>
      <label>
        {$t('settings.font_size')}
        <input type="number" min="10" max="24" step="1" bind:value={fontSize} />
      </label>
      <label>
        {$t('app.language')}
        <select bind:value={language}>
          {#each availableLanguages as item}
            <option value={item.code}>{item.label}</option>
          {/each}
        </select>
      </label>
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={reversePlaces} />
        {$t('settings.reverse_places')}
      </label>
      <label class="checkbox-row">
        <input type="checkbox" bind:checked={surnameFirstLocal} />
        {$t('menu.surname_first')}
      </label>
    </div>
    <footer>
      <button onclick={() => onClose?.()}>{$t('common.cancel')}</button>
      <button class="primary" onclick={save}>{$t('common.save')}</button>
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
    justify-content: flex-end;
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
  label {
    display: grid;
    grid-template-columns: 130px 1fr;
    align-items: center;
    gap: 8px;
  }
  label.checkbox-row {
    display: flex;
    justify-content: flex-start;
  }
  input,
  select {
    padding: 4px 6px;
    border: 1px solid var(--border);
    border-radius: 5px;
    background-color: var(--input-bg);
    color: var(--text);
    font: inherit;
  }
  select {
    padding-right: 28px;
  }
</style>
