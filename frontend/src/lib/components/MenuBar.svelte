<script lang="ts">
  import { t } from '../i18n';
  import { buildMenuModel } from '../menu';
  import type { MenuEntry } from '../menu';
  import type { BookmarkDto, TreeSummaryDto } from '../types';

  let {
    activeTree = null,
    busy = false,
    recentTrees = [],
    bookmarks = [],
    onAction,
    onRecent,
    onBookmarkSelect,
    onBookmarkRemove,
  }: {
    activeTree?: TreeSummaryDto | null;
    busy?: boolean;
    recentTrees?: string[];
    bookmarks?: BookmarkDto[];
    onAction?: (id: string) => void;
    onRecent?: (path: string) => void;
    onBookmarkSelect?: (personId: string) => void;
    onBookmarkRemove?: (personId: string) => void;
  } = $props();

  let openMenu = $state<string | null>(null);
  let recentOpen = $state(false);
  let root = $state<HTMLDivElement | null>(null);

  let model = $derived(
    buildMenuModel({
      activeTree: Boolean(activeTree),
      busy,
      largeTree: activeTree?.large ?? false,
      recentTrees,
      surnameFirst: activeTree?.surname_first ?? false,
      bookmarks,
    }),
  );

  $effect(() => {
    if (openMenu && !model.some((menu) => menu.id === openMenu)) {
      openMenu = null;
      recentOpen = false;
    }
  });

  function displayName(path: string): string {
    const parts = path.split(/[\\/]/);
    return parts[parts.length - 1] || path;
  }

  function entryKey(entry: MenuEntry, index: number): string {
    if (entry.kind === 'separator') return `separator-${index}`;
    return entry.id;
  }

  function closeMenus(): void {
    openMenu = null;
    recentOpen = false;
  }

  function toggleMenu(id: string): void {
    if (openMenu === id) {
      closeMenus();
    } else {
      openMenu = id;
      recentOpen = false;
    }
  }

  function hoverMenu(id: string): void {
    if (openMenu && openMenu !== id) {
      openMenu = id;
      recentOpen = false;
    }
  }

  function handleWindowClick(event: MouseEvent): void {
    if (!openMenu) return;
    if (root && event.target instanceof Node && root.contains(event.target)) return;
    closeMenus();
  }

  function handleWindowKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      closeMenus();
    }
  }

  function runAction(id: string): void {
    closeMenus();
    onAction?.(id);
  }

  function openRecent(path: string): void {
    closeMenus();
    onRecent?.(path);
  }

  function selectBookmark(personId: string): void {
    closeMenus();
    onBookmarkSelect?.(personId);
  }
</script>

<svelte:window onclick={handleWindowClick} onkeydown={handleWindowKeydown} />

<div class="menubar" role="menubar" bind:this={root}>
  {#each model as menu (menu.id)}
    <div class="menu-root">
      <button
        class={`menu-trigger${openMenu === menu.id ? ' open' : ''}`}
        role="menuitem"
        aria-haspopup="true"
        aria-expanded={openMenu === menu.id}
        onclick={() => toggleMenu(menu.id)}
        onmouseenter={() => hoverMenu(menu.id)}
      >
        {$t(menu.labelKey)}
      </button>

      {#if openMenu === menu.id}
        <div class="menu-dropdown" role="menu">
          {#each menu.entries as entry, index (entryKey(entry, index))}
            {#if entry.kind === 'separator'}
              <div class="menu-separator" role="separator"></div>
            {:else if entry.kind === 'item'}
              {#if entry.submenu === 'recent'}
                <div
                  class="submenu-wrap"
                  role="none"
                  onmouseenter={() => (recentOpen = true)}
                  onmouseleave={() => (recentOpen = false)}
                >
                  <button
                    class="menu-item submenu-trigger"
                    role="menuitem"
                    aria-haspopup="true"
                    aria-expanded={recentOpen}
                    onclick={() => (recentOpen = !recentOpen)}
                  >
                    <span>{$t(entry.labelKey)}</span>
                    <span class="submenu-arrow">▸</span>
                  </button>
                  {#if recentOpen}
                    <div class="menu-dropdown submenu" role="menu">
                      {#each recentTrees as path}
                        <button
                          class="menu-item"
                          role="menuitem"
                          title={path}
                          onclick={() => openRecent(path)}
                        >
                          {displayName(path)}
                        </button>
                      {/each}
                    </div>
                  {/if}
                </div>
              {:else}
                <button
                  class={`menu-item${entry.checkbox ? ' checkbox-item' : ''}`}
                  role={entry.checkbox ? 'menuitemcheckbox' : 'menuitem'}
                  aria-checked={entry.checkbox ? Boolean(entry.checked) : undefined}
                  disabled={entry.disabled}
                  onclick={() => runAction(entry.id)}
                >
                  {#if entry.checkbox}
                    <span class="menu-check" aria-hidden="true">{entry.checked ? '✓' : ''}</span>
                  {/if}
                  <span>{$t(entry.labelKey)}</span>
                </button>
              {/if}
            {:else if entry.kind === 'bookmark'}
              <div class="bookmark-row">
                <button
                  class="menu-item bookmark-name"
                  role="menuitem"
                  onclick={() => selectBookmark(entry.personId)}
                >
                  {entry.label}
                </button>
                <button
                  class="bookmark-remove"
                  title={$t('bookmarks.remove')}
                  aria-label={$t('bookmarks.remove')}
                  onclick={() => onBookmarkRemove?.(entry.personId)}
                >
                  ×
                </button>
              </div>
            {:else if entry.kind === 'empty'}
              <div class="menu-empty">{$t(entry.labelKey)}</div>
            {/if}
          {/each}
        </div>
      {/if}
    </div>
  {/each}

  {#if activeTree}
    <span class="menu-tree-label" title={activeTree.path}>
      {$t('menu.active_tree', { name: displayName(activeTree.path) })}
    </span>
  {/if}
</div>

<style>
  .menubar {
    display: flex;
    align-items: center;
    gap: 2px;
    min-height: 34px;
    padding: 2px 8px;
    background: var(--panel);
    border-bottom: 1px solid var(--border);
    position: relative;
    z-index: 30;
  }
  .menu-root {
    position: relative;
  }
  .menu-trigger {
    border: 1px solid transparent;
    background: transparent;
    padding: 4px 10px;
    border-radius: 5px;
    color: var(--text);
    white-space: nowrap;
  }
  .menu-trigger:hover,
  .menu-trigger.open {
    background: var(--hover);
    border-color: var(--border);
  }
  .menu-dropdown {
    position: absolute;
    top: calc(100% + 2px);
    left: 0;
    min-width: 230px;
    max-width: min(380px, calc(100vw - 24px));
    padding: 4px 0;
    background: var(--panel);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 7px;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.25);
    z-index: 40;
  }
  .menu-item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    box-sizing: border-box;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--text);
    padding: 5px 12px;
    text-align: left;
    font: inherit;
    cursor: pointer;
    white-space: nowrap;
  }
  .menu-item:hover:not(:disabled) {
    background: var(--hover);
  }
  .menu-item:disabled {
    color: var(--muted);
    opacity: 0.55;
    cursor: default;
  }
  .menu-item.checkbox-item {
    padding-left: 8px;
  }
  .menu-check {
    width: 14px;
    display: inline-block;
    text-align: center;
    color: var(--accent);
  }
  .menu-separator {
    height: 1px;
    margin: 4px 0;
    background: var(--border);
  }
  .menu-empty {
    padding: 5px 12px;
    color: var(--muted);
    font-size: 0.85rem;
  }
  .submenu-trigger {
    justify-content: space-between;
  }
  .submenu-arrow {
    color: var(--muted);
  }
  .menu-dropdown.submenu {
    top: -4px;
    left: calc(100% - 2px);
    min-width: 190px;
  }
  .bookmark-row {
    display: flex;
    align-items: center;
  }
  .bookmark-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bookmark-remove {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 24px;
    margin-right: 4px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
  }
  .bookmark-remove:hover {
    background: var(--hover);
    color: var(--danger);
  }
  .menu-tree-label {
    margin-left: auto;
    padding-left: 12px;
    color: var(--muted);
    font-size: 0.8rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
