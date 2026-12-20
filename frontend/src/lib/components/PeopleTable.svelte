<script lang="ts">
  import { t } from '../i18n';
  import type { PeoplePageDto } from '../types';

  let {
    page = null,
    loading = false,
    selectedId = null,
    filter = '',
    canGoBack = false,
    onSelect,
    onSearch,
    onNext,
    onPrevious,
  }: {
    page?: PeoplePageDto | null;
    loading?: boolean;
    selectedId?: string | null;
    filter?: string;
    canGoBack?: boolean;
    onSelect?: (personId: string) => void;
    onSearch?: (filter: string) => void;
    onNext?: () => void;
    onPrevious?: () => void;
  } = $props();

  let localFilter = $state('');

  $effect(() => {
    localFilter = filter;
  });

  function submitSearch(event: SubmitEvent): void {
    event.preventDefault();
    onSearch?.(localFilter);
  }
</script>

<div class="people-view">
  <form class="people-toolbar" onsubmit={submitSearch}>
    <input
      type="search"
      bind:value={localFilter}
      placeholder={$t('people.filter_hint')}
      aria-label={$t('common.filter')}
    />
    <button type="submit">{$t('common.search')}</button>
    <span class="muted">{page ? `${page.total}` : ''}</span>
  </form>
  <div class="table-wrap">
    <table>
      <thead>
        <tr>
          <th>{$t('common.name')}</th>
          <th>{$t('inspector.gender')}</th>
          <th>{$t('inspector.birth_date')}</th>
          <th>{$t('inspector.death_date')}</th>
        </tr>
      </thead>
      <tbody>
        {#if loading && !page}
          <tr><td colspan="4" class="muted">Loading…</td></tr>
        {:else if page}
          {#each page.people as person (person.id)}
            <tr
              class={person.id === selectedId ? 'selected' : ''}
              onclick={() => onSelect?.(person.id)}
            >
              <td>{person.display_name}</td>
              <td>{person.gender === 'M' ? $t('inspector.male') : person.gender === 'F' ? $t('inspector.female') : $t('inspector.unknown')}</td>
              <td>{person.birth ?? ''}</td>
              <td>{person.death ?? ''}</td>
            </tr>
          {:else}
            <tr><td colspan="4" class="muted">{$t('common.no_people')}</td></tr>
          {/each}
        {/if}
      </tbody>
    </table>
  </div>
  <div class="pager">
    <button disabled={!canGoBack || loading} onclick={() => onPrevious?.()}>←</button>
    <button disabled={!page?.next || loading} onclick={() => onNext?.()}>→</button>
  </div>
</div>

<style>
  .people-view {
    flex: 1;
    width: 100%;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .people-toolbar {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 8px 10px;
    border-bottom: 1px solid var(--border);
  }
  .people-toolbar input {
    flex: 1;
    max-width: 360px;
    padding: 5px 8px;
    border: 1px solid var(--border);
    border-radius: 5px;
    background-color: var(--input-bg);
    color: var(--text);
  }
  .table-wrap {
    flex: 1;
    width: 100%;
    min-width: 0;
    overflow: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.9rem;
  }
  th,
  td {
    text-align: left;
    padding: 6px 10px;
    border-bottom: 1px solid var(--border);
  }
  th {
    position: sticky;
    top: 0;
    background: var(--panel);
    z-index: 1;
  }
  tbody tr {
    cursor: pointer;
  }
  tbody tr:hover {
    background: var(--hover);
  }
  tbody tr.selected {
    background: var(--accent-soft);
  }
  .pager {
    display: flex;
    gap: 6px;
    padding: 8px 10px;
    border-top: 1px solid var(--border);
  }
</style>
