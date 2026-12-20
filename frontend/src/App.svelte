<script lang="ts">
  import { onMount } from 'svelte';
  import {
    api,
    openExternalUrl,
    pickGedcomFile,
    pickNewGedcomTreePath,
    pickNewTreePath,
    pickTreeFile,
    quitWindow,
  } from './lib/api';
  import { setLanguage, t, tr } from './lib/i18n';
  import type {
    AppConfig,
    BookmarkDto,
    BootstrapDto,
    GraphSceneDto,
    JobStatusDto,
    PeopleCursorDto,
    PeoplePageDto,
    PersonDetails,
    PersonInspectorDto,
    TreeSummaryDto,
  } from './lib/types';
  import AboutDialog from './lib/components/AboutDialog.svelte';
  import GraphCanvas from './lib/components/GraphCanvas.svelte';
  import MenuBar from './lib/components/MenuBar.svelte';
  import InspectorPanel from './lib/components/InspectorPanel.svelte';
  import PeopleTable from './lib/components/PeopleTable.svelte';
  import SettingsDialog from './lib/components/SettingsDialog.svelte';
  import StatusBar from './lib/components/StatusBar.svelte';

  let boot = $state.raw<BootstrapDto | null>(null);
  let config = $state.raw<AppConfig | null>(null);
  let recentTrees = $state<string[]>([]);
  let bookmarks = $state.raw<BookmarkDto[]>([]);
  let activeTree = $state.raw<TreeSummaryDto | null>(null);
  let selectedId = $state<string | null>(null);
  let graphScene = $state.raw<GraphSceneDto | null>(null);
  let peoplePage = $state.raw<PeoplePageDto | null>(null);
  let peopleFilter = $state('');
  let peopleCursors = $state.raw<(PeopleCursorDto | null)[]>([null]);
  let peopleCursorIndex = $state(0);
  let loadingPeople = $state(false);
  let inspector = $state.raw<PersonInspectorDto | null>(null);
  let status = $state<JobStatusDto>({ kind: 'idle', text: '', is_error: false });
  let busy = $state(false);
  let importProgress = $state<number | null>(null);
  let tab = $state<'graph' | 'people'>('graph');
  let showSettings = $state(false);
  let showAbout = $state(false);
  let showAddPerson = $state(false);
  let addGiven = $state('');
  let addSurname = $state('');
  let addGender = $state('U');
  let savingPerson = $state(false);
  let errorMessage = $state('');
  let noticeMessage = $state('');
  let warnings = $state<string[]>([]);
  let polling = false;

  let treeName = $derived(
    activeTree ? (activeTree.path.split(/[\\/]/).pop() ?? activeTree.path) : '',
  );

  function errorText(error: unknown): string {
    if (error instanceof Error) return error.message;
    return String(error);
  }

  function applyTheme(current: AppConfig): void {
    const root = document.documentElement;
    root.dataset.theme = current.theme.toLowerCase();
    root.style.setProperty('--base-font-size', `${current.font_size}px`);
  }

  function applyBootstrap(next: BootstrapDto): void {
    boot = next;
    config = next.config;
    recentTrees = next.recent_trees;
    bookmarks = next.bookmarks;
    activeTree = next.active_tree;
    selectedId = next.selected_person_id;
    status = next.status;
    busy = next.busy;
    importProgress = next.import_progress;
    warnings = next.warnings;
    setLanguage(next.config.language);
    applyTheme(next.config);
  }

  async function loadGraph(): Promise<void> {
    if (!activeTree) {
      graphScene = null;
      return;
    }
    try {
      graphScene = await api.graphScene();
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function loadPeople(reset = false): Promise<void> {
    if (!activeTree) {
      peoplePage = null;
      return;
    }
    if (reset) {
      peopleCursors = [null];
      peopleCursorIndex = 0;
    }
    loadingPeople = true;
    try {
      peoplePage = await api.peoplePage({
        filter: peopleFilter,
        sort: 'surname',
        ascending: true,
        after: peopleCursors[peopleCursorIndex] ?? null,
        limit: 100,
      });
    } catch (error) {
      errorMessage = errorText(error);
    } finally {
      loadingPeople = false;
    }
  }

  async function loadInspector(id: string): Promise<void> {
    try {
      inspector = await api.personInspector(id);
    } catch (error) {
      inspector = null;
      errorMessage = errorText(error);
    }
  }

  async function refreshAll(clearSelection = false): Promise<void> {
    try {
      const next = await api.bootstrap();
      applyBootstrap(next);
      if (clearSelection) {
        inspector = null;
      }
      if (next.active_tree) {
        await Promise.all([loadGraph(), loadPeople(true)]);
      } else {
        graphScene = null;
        peoplePage = null;
        inspector = null;
      }
      if (!clearSelection && next.selected_person_id) {
        await loadInspector(next.selected_person_id);
      }
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function selectPerson(personId: string | null): Promise<void> {
    try {
      inspector = await api.selectPerson(personId);
      selectedId = personId;
      if (activeTree?.large) await loadGraph();
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function savePerson(details: PersonDetails): Promise<void> {
    if (!inspector) return;
    savingPerson = true;
    try {
      inspector = await api.savePerson(inspector.id, details);
      await Promise.all([loadGraph(), loadPeople(false)]);
    } catch (error) {
      errorMessage = errorText(error);
    } finally {
      savingPerson = false;
    }
  }

  async function toggleBookmark(personId: string): Promise<void> {
    try {
      inspector = await api.toggleBookmark(personId);
      bookmarks = await api.listBookmarks();
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function removeBookmark(personId: string): Promise<void> {
    try {
      bookmarks = await api.removeBookmark(personId);
      if (inspector?.id === personId) await loadInspector(personId);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function setSurnameFirst(enabled: boolean): Promise<void> {
    try {
      const next = await api.setSurnameFirst(enabled);
      applyBootstrap(next);
      await Promise.all([loadGraph(), loadPeople(true)]);
      if (selectedId) await loadInspector(selectedId);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function reportBug(): Promise<void> {
    try {
      if (boot?.issues_url) await openExternalUrl(boot.issues_url);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function openUrl(url: string): Promise<void> {
    try {
      await openExternalUrl(url);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function quitApp(): Promise<void> {
    try {
      await quitWindow();
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function handleMenuAction(id: string): Promise<void> {
    switch (id) {
      case 'file.new_tree':
        await createTree();
        break;
      case 'file.open_tree':
        await openTree();
        break;
      case 'file.import_gedcom':
        if (activeTree) {
          await importIntoActive();
        } else {
          await importNewTree();
        }
        break;
      case 'file.close_tree':
        await closeTree();
        break;
      case 'file.settings':
        showSettings = true;
        break;
      case 'file.quit':
        await quitApp();
        break;
      case 'view.surname_first':
        await setSurnameFirst(!(activeTree?.surname_first ?? false));
        break;
      case 'help.about':
        showAbout = true;
        break;
      case 'help.report_bug':
        await reportBug();
        break;
      default:
        noticeMessage = tr('experiment.not_available');
        break;
    }
  }

  async function setRoot(personId: string | null): Promise<void> {
    try {
      const next = await api.setRoot(personId);
      applyBootstrap(next);
      if (selectedId) await loadInspector(selectedId);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function openTree(): Promise<void> {
    try {
      const path = await pickTreeFile();
      if (!path) return;
      const next = await api.openTree(path);
      applyBootstrap(next);
      inspector = null;
      await Promise.all([loadGraph(), loadPeople(true)]);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function openTreeAt(path: string): Promise<void> {
    try {
      const next = await api.openTree(path);
      applyBootstrap(next);
      inspector = null;
      await Promise.all([loadGraph(), loadPeople(true)]);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function createTree(): Promise<void> {
    try {
      const path = await pickNewTreePath();
      if (!path) return;
      const next = await api.createTree(path);
      applyBootstrap(next);
      inspector = null;
      await Promise.all([loadGraph(), loadPeople(true)]);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function closeTree(): Promise<void> {
    try {
      const next = await api.closeTree();
      applyBootstrap(next);
      graphScene = null;
      peoplePage = null;
      inspector = null;
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function importIntoActive(): Promise<void> {
    try {
      const source = await pickGedcomFile();
      if (!source) return;
      const next = await api.startImport(source);
      applyBootstrap(next);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function importNewTree(): Promise<void> {
    try {
      const source = await pickGedcomFile();
      if (!source) return;
      const target = await pickNewGedcomTreePath();
      if (!target) return;
      const next = await api.startImportNew(source, target);
      applyBootstrap(next);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function cancelImport(): Promise<void> {
    try {
      const next = await api.cancelImport();
      applyBootstrap(next);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function addPerson(): Promise<void> {
    if (!addGiven.trim() && !addSurname.trim()) return;
    try {
      const details: PersonDetails = {
        given_name: addGiven.trim(),
        middle_name: '',
        surname: addSurname.trim(),
        nickname: '',
        name_prefix: '',
        name_suffix: '',
        gender: addGender,
        birth_date: null,
        birth_place: null,
        death_date: null,
        death_place: null,
      };
      inspector = await api.addPerson(details);
      selectedId = inspector.id;
      addGiven = '';
      addSurname = '';
      addGender = 'U';
      showAddPerson = false;
      await Promise.all([loadGraph(), loadPeople(true)]);
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function saveSettings(nextConfig: AppConfig, nextSurnameFirst: boolean): Promise<void> {
    try {
      let next = await api.setConfig(nextConfig);
      if (activeTree && next.active_tree?.surname_first !== nextSurnameFirst) {
        next = await api.setSurnameFirst(nextSurnameFirst);
      }
      applyBootstrap(next);
      showSettings = false;
      await refreshAll();
    } catch (error) {
      errorMessage = errorText(error);
    }
  }

  async function onSearch(filter: string): Promise<void> {
    peopleFilter = filter;
    await loadPeople(true);
  }

  async function nextPage(): Promise<void> {
    if (!peoplePage?.next) return;
    peopleCursors = [...peopleCursors.slice(0, peopleCursorIndex + 1), peoplePage.next];
    peopleCursorIndex += 1;
    await loadPeople(false);
  }

  async function previousPage(): Promise<void> {
    if (peopleCursorIndex === 0) return;
    peopleCursorIndex -= 1;
    await loadPeople(false);
  }

  async function pollOnce(): Promise<void> {
    if (polling || !boot) return;
    polling = true;
    try {
      const poll = await api.pollApp();
      status = poll.status;
      busy = poll.busy;
      importProgress = poll.import_progress;
      const previousPath = activeTree?.path ?? null;
      activeTree = poll.active_tree;
      selectedId = poll.selected_person_id;
      if (poll.tree_changed || (poll.active_tree?.path ?? null) !== previousPath) {
        await refreshAll();
      } else if (poll.rows_changed) {
        await loadPeople(false);
        if (selectedId) await loadInspector(selectedId);
      } else if (selectedId && poll.people_changed.includes(selectedId)) {
        await loadInspector(selectedId);
      }
      if (poll.changed && poll.active_tree) {
        const latest = await api.bootstrap();
        recentTrees = latest.recent_trees;
      }
    } catch (error) {
      errorMessage = errorText(error);
    } finally {
      polling = false;
    }
  }

  onMount(() => {
    void refreshAll();
    const timer = window.setInterval(() => {
      void pollOnce();
    }, 300);
    return () => window.clearInterval(timer);
  });
</script>

{#if !boot || !config}
  <div class="loading-screen">Loading…</div>
{:else}
  <div class="app-shell">
    <MenuBar
      {activeTree}
      {busy}
      {recentTrees}
      {bookmarks}
      onAction={handleMenuAction}
      onRecent={openTreeAt}
      onBookmarkSelect={selectPerson}
      onBookmarkRemove={removeBookmark}
    />
    <header class="topbar">
      <div class="brand">{$t('app.stemma_flow')} <span class="experiment-tag">Tauri experiment</span></div>
      {#if activeTree}
        <nav class="tabs">
          <button class={tab === 'graph' ? 'active' : ''} onclick={() => (tab = 'graph')}>{$t('tabs.graph')}</button>
          <button class={tab === 'people' ? 'active' : ''} onclick={() => (tab = 'people')}>{$t('tabs.people')}</button>
        </nav>
        <div class="tree-info" title={activeTree.path}>
          <strong>{treeName}</strong>
          <span class="muted">{$t('tabs.people')}: {activeTree.people}</span>
        </div>
        <div class="top-actions">
          <button onclick={() => (showAddPerson = true)}>{$t('common.add')}</button>
          <button onclick={importIntoActive}>{$t('menu.import_gedcom')}</button>
          <button onclick={() => (showSettings = true)}>{$t('app.settings')}</button>
          <button onclick={closeTree}>{$t('menu.close_tree')}</button>
        </div>
      {:else}
        <div class="top-actions">
          <button onclick={() => (showSettings = true)}>{$t('app.settings')}</button>
        </div>
      {/if}
    </header>

    {#if warnings.length > 0}
      <div class="banner warning">
        {warnings.join(' ')}
        <button onclick={() => (warnings = [])}>×</button>
      </div>
    {/if}
    {#if errorMessage}
      <div class="banner error">
        {errorMessage}
        <button onclick={() => (errorMessage = '')}>×</button>
      </div>
    {/if}
    {#if noticeMessage}
      <div class="banner notice">
        {noticeMessage}
        <button onclick={() => (noticeMessage = '')}>×</button>
      </div>
    {/if}

    <div class="main-area">
      {#if !activeTree}
        <section class="welcome">
          <div class="welcome-card">
            <h1>{$t('app.stemma_flow')}</h1>
            <p class="muted">{$t('welcome.tagline')}</p>
            <div class="welcome-actions">
              <button class="primary" onclick={createTree}>{$t('welcome.create')}</button>
              <button onclick={openTree}>{$t('welcome.open')}</button>
              <button onclick={importNewTree}>{$t('welcome.import')}</button>
            </div>
            <h3>{$t('welcome.recent')}</h3>
            {#if recentTrees.length === 0}
              <p class="muted">{$t('welcome.no_recent')}</p>
            {:else}
              <ul class="recent-list">
                {#each recentTrees as path}
                  <li>
                    <button onclick={() => openTreeAt(path)}>{path}</button>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        </section>
      {:else}
        <div class="workspace">
          <main class="content">
            {#if tab === 'graph'}
              <GraphCanvas
                scene={graphScene}
                {selectedId}
                onselect={(personId) => selectPerson(personId)}
                onedit={(personId) => selectPerson(personId)}
              />
            {:else}
              <PeopleTable
                page={peoplePage}
                loading={loadingPeople}
                {selectedId}
                filter={peopleFilter}
                canGoBack={peopleCursorIndex > 0}
                onSelect={(personId) => selectPerson(personId)}
                onSearch={onSearch}
                onNext={nextPage}
                onPrevious={previousPage}
              />
            {/if}
          </main>
          {#if selectedId}
            <InspectorPanel
              {inspector}
              saving={savingPerson}
              onSave={savePerson}
              onBookmark={toggleBookmark}
              onRoot={setRoot}
              onSelect={(personId) => selectPerson(personId)}
              onClose={() => selectPerson(null)}
            />
          {/if}
        </div>
      {/if}
    </div>

    <StatusBar {status} {busy} {importProgress} onCancelImport={cancelImport} />
  </div>
{/if}

{#if config && showSettings}
  <SettingsDialog
    {config}
    surnameFirst={activeTree?.surname_first ?? false}
    onSave={saveSettings}
    onClose={() => (showSettings = false)}
  />
{/if}

{#if showAbout && boot}
  <AboutDialog
    version={boot.version}
    repository={boot.repository}
    licenseName={boot.license_name}
    licenseUrl={boot.license_url}
    onOpenUrl={openUrl}
    onReportBug={reportBug}
    onClose={() => (showAbout = false)}
  />
{/if}

{#if showAddPerson}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(event) => {
      if (event.currentTarget === event.target) showAddPerson = false;
    }}
  >
    <div class="modal small-modal" role="dialog" aria-modal="true" aria-label={$t('new_person.title')}>
      <header>
        <h2>{$t('new_person.title')}</h2>
        <button onclick={() => (showAddPerson = false)}>×</button>
      </header>
      <div class="modal-body">
        <label>{$t('inspector.given_name')} <input bind:value={addGiven} /></label>
        <label>{$t('inspector.surname')} <input bind:value={addSurname} /></label>
        <label>
          {$t('inspector.gender')}
          <select bind:value={addGender}>
            <option value="M">{$t('inspector.male')}</option>
            <option value="F">{$t('inspector.female')}</option>
            <option value="U">{$t('inspector.unknown')}</option>
          </select>
        </label>
      </div>
      <footer>
        <button onclick={() => (showAddPerson = false)}>{$t('common.cancel')}</button>
        <button class="primary" disabled={!addGiven.trim() && !addSurname.trim()} onclick={addPerson}>
          {$t('new_person.create')}
        </button>
      </footer>
    </div>
  </div>
{/if}
