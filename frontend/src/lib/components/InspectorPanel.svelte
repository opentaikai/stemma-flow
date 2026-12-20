<script lang="ts">
  import { t } from '../i18n';
  import type { PersonDetails, PersonInspectorDto } from '../types';

  let {
    inspector = null,
    saving = false,
    onSave,
    onBookmark,
    onRoot,
    onSelect,
    onClose,
  }: {
    inspector?: PersonInspectorDto | null;
    saving?: boolean;
    onSave?: (details: PersonDetails) => void;
    onBookmark?: (personId: string) => void;
    onRoot?: (personId: string | null) => void;
    onSelect?: (personId: string) => void;
    onClose?: () => void;
  } = $props();

  let formId = $state('');
  let given = $state('');
  let middle = $state('');
  let surname = $state('');
  let nickname = $state('');
  let prefix = $state('');
  let suffix = $state('');
  let gender = $state('U');
  let birthDate = $state('');
  let birthPlace = $state('');
  let deathDate = $state('');
  let deathPlace = $state('');

  function resetForm(person: PersonInspectorDto): void {
    formId = person.id;
    given = person.details.given_name;
    middle = person.details.middle_name;
    surname = person.details.surname;
    nickname = person.details.nickname;
    prefix = person.details.name_prefix;
    suffix = person.details.name_suffix;
    gender = person.details.gender;
    birthDate = person.details.birth_date ?? '';
    birthPlace = person.details.birth_place ?? '';
    deathDate = person.details.death_date ?? '';
    deathPlace = person.details.death_place ?? '';
  }

  function nullIfBlank(value: string): string | null {
    const trimmed = value.trim();
    return trimmed.length > 0 ? trimmed : null;
  }

  function submit(): void {
    if (!inspector) return;
    onSave?.({
      given_name: given.trim(),
      middle_name: middle.trim(),
      surname: surname.trim(),
      nickname: nickname.trim(),
      name_prefix: prefix.trim(),
      name_suffix: suffix.trim(),
      gender,
      birth_date: nullIfBlank(birthDate),
      birth_place: nullIfBlank(birthPlace),
      death_date: nullIfBlank(deathDate),
      death_place: nullIfBlank(deathPlace),
    });
  }

  $effect(() => {
    if (inspector && inspector.id !== formId) {
      resetForm(inspector);
    }
  });
</script>

{#if inspector}
  <aside class="inspector">
    <header class="inspector-header">
      <div>
        <h2>{inspector.display_name}</h2>
        <div class="badges">
          {#if inspector.is_root}
            <span class="badge">{$t('root.badge')}</span>
          {/if}
          {#if inspector.bookmarked}
            <span class="badge">★</span>
          {/if}
        </div>
      </div>
      <div class="header-actions">
        <button
          title={inspector.bookmarked ? $t('bookmarks.remove_current') : $t('bookmarks.add_current')}
          onclick={() => onBookmark?.(inspector.id)}
        >
          {inspector.bookmarked ? '★' : '☆'}
        </button>
        <button onclick={() => onRoot?.(inspector.is_root ? null : inspector.id)}>
          {inspector.is_root ? $t('root.clear') : $t('root.set')}
        </button>
        <button onclick={() => onClose?.()}>×</button>
      </div>
    </header>

    <div class="inspector-body">
      <section class="card">
        <h3>{$t('inspector.card_profile')}</h3>
        <label>{$t('inspector.given_name')} <input bind:value={given} /></label>
        <label>{$t('inspector.middle_name')} <input bind:value={middle} /></label>
        <label>{$t('inspector.surname')} <input bind:value={surname} /></label>
        <label>{$t('inspector.prefix')} <input bind:value={prefix} /></label>
        <label>{$t('inspector.suffix')} <input bind:value={suffix} /></label>
        <label>{$t('inspector.nickname')} <input bind:value={nickname} /></label>
        <label>
          {$t('inspector.gender')}
          <select bind:value={gender}>
            <option value="M">{$t('inspector.male')}</option>
            <option value="F">{$t('inspector.female')}</option>
            <option value="U">{$t('inspector.unknown')}</option>
          </select>
        </label>
      </section>

      <section class="card">
        <h3>{$t('inspector.card_vital')}</h3>
        <label>{$t('inspector.birth_date')} <input bind:value={birthDate} placeholder="e.g. 12 JAN 1850" /></label>
        <label>{$t('inspector.birth_place')} <input bind:value={birthPlace} /></label>
        <label>{$t('inspector.death_date')} <input bind:value={deathDate} /></label>
        <label>{$t('inspector.death_place')} <input bind:value={deathPlace} /></label>
      </section>

      <section class="card">
        <h3>{$t('inspector.card_relationships')}</h3>
        {#each [
          { titleKey: 'inspector.parents', people: inspector.relationships.parents },
          { titleKey: 'inspector.siblings', people: inspector.relationships.siblings },
          { titleKey: 'inspector.spouses', people: inspector.relationships.spouses },
          { titleKey: 'inspector.children', people: inspector.relationships.children },
        ] as group}
          <div class="relation-group">
            <div class="relation-title">{$t(group.titleKey)}</div>
            {#if group.people.length === 0}
              <span class="muted">{$t('inspector.none')}</span>
            {:else}
              {#each group.people as person}
                <button class="relation-row" onclick={() => onSelect?.(person.id)}>
                  <span>{person.label}</span>
                  {#if person.marriage_date}
                    <span class="muted">· {person.marriage_date}</span>
                  {/if}
                </button>
              {/each}
            {/if}
          </div>
        {/each}
      </section>

      {#if inspector.alternate_names.length > 0}
        <section class="card">
          <h3>{$t('inspector.card_names')}</h3>
          {#each inspector.alternate_names as name}
            <div>{name.display_name} <span class="muted">({name.name_type})</span></div>
          {/each}
        </section>
      {/if}

      {#if inspector.notes.length > 0}
        <section class="card">
          <h3>{$t('inspector.card_notes')}</h3>
          {#each inspector.notes as note}
            <pre class="note-body">{note.body}</pre>
          {/each}
        </section>
      {/if}
    </div>

    <footer class="inspector-footer">
      <button class="primary" disabled={saving} onclick={submit}>
        {$t('inspector.save_changes')}
      </button>
    </footer>
  </aside>
{:else}
  <aside class="inspector empty">
    <p class="muted">{$t('inspector.not_found')}</p>
  </aside>
{/if}

<style>
  .inspector {
    width: 480px;
    min-width: 420px;
    flex: 0 0 auto;
    display: flex;
    flex-direction: column;
    border-left: 1px solid var(--border);
    background: var(--panel);
    overflow: hidden;
  }
  .inspector.empty {
    align-items: center;
    justify-content: center;
    padding: 24px;
  }
  .inspector-header {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    padding: 12px;
    border-bottom: 1px solid var(--border);
  }
  .inspector-header h2 {
    margin: 0 0 4px;
    font-size: 1.1rem;
  }
  .header-actions {
    display: flex;
    gap: 4px;
    align-items: flex-start;
  }
  .header-actions button {
    white-space: nowrap;
  }
  .badges {
    display: flex;
    gap: 4px;
  }
  .badge {
    font-size: 0.75rem;
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
  }
  .inspector-body {
    flex: 1;
    overflow: auto;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .card {
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 10px 12px;
    background: var(--card-bg);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .card h3 {
    margin: 0 0 2px;
    font-size: 0.95rem;
  }
  label {
    display: grid;
    grid-template-columns: 130px 1fr;
    align-items: center;
    gap: 8px;
    font-size: 0.9rem;
  }
  input,
  select {
    width: 100%;
    box-sizing: border-box;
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
  .relation-group {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .relation-title {
    font-size: 0.8rem;
    color: var(--muted);
    margin-top: 4px;
  }
  .relation-row {
    display: flex;
    gap: 4px;
    text-align: left;
    border: 0;
    background: transparent;
    color: var(--text);
    padding: 2px 0;
    cursor: pointer;
    font: inherit;
  }
  .relation-row:hover {
    color: var(--accent);
  }
  .note-body {
    margin: 0;
    white-space: pre-wrap;
    font-family: ui-monospace, monospace;
    font-size: 0.85rem;
  }
  .inspector-footer {
    padding: 10px 12px;
    border-top: 1px solid var(--border);
  }
  .inspector-footer button {
    width: 100%;
  }
</style>
