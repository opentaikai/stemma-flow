import type { BookmarkDto } from './types';

export type MenuId = 'file' | 'view' | 'tools' | 'reports' | 'bookmarks' | 'help';

export type MenuEntry =
  | { kind: 'separator' }
  | {
      kind: 'item';
      id: string;
      labelKey: string;
      disabled: boolean;
      checked?: boolean;
      checkbox?: boolean;
      submenu?: 'recent';
      placeholder?: boolean;
    }
  | { kind: 'bookmark'; id: string; personId: string; label: string }
  | { kind: 'empty'; id: string; labelKey: string };

export interface MenuDefinition {
  id: MenuId;
  labelKey: string;
  entries: MenuEntry[];
}

export interface MenuContext {
  activeTree: boolean;
  busy: boolean;
  largeTree: boolean;
  recentTrees: string[];
  surnameFirst: boolean;
  bookmarks: BookmarkDto[];
}

function item(
  id: string,
  labelKey: string,
  disabled = false,
  extra: Partial<Omit<Extract<MenuEntry, { kind: 'item' }>, 'kind' | 'id' | 'labelKey' | 'disabled'>> = {},
): Extract<MenuEntry, { kind: 'item' }> {
  return { kind: 'item', id, labelKey, disabled, ...extra };
}

const separator: MenuEntry = { kind: 'separator' };

function fileMenu(context: MenuContext): MenuDefinition {
  const hasTree = context.activeTree;
  const entries: MenuEntry[] = [
    item('file.new_tree', 'menu.new_tree'),
    item('file.open_tree', 'menu.open_tree'),
    item('file.import_gedcom', 'menu.import_gedcom'),
    item('file.export_gedcom', 'menu.export_gedcom', !hasTree || context.busy, {
      placeholder: true,
    }),
    separator,
    item('file.backup_tree', 'menu.backup_tree', !hasTree || context.busy, {
      placeholder: true,
    }),
    item('file.restore_backup', 'menu.restore_backup', context.busy, {
      placeholder: true,
    }),
  ];
  if (context.recentTrees.length > 0) {
    entries.push(item('file.recent', 'menu.recent', false, { submenu: 'recent' }));
  }
  if (hasTree) {
    entries.push(separator);
    entries.push(item('file.close_tree', 'menu.close_tree'));
  }
  entries.push(separator);
  entries.push(item('file.settings', 'menu.settings'));
  entries.push(separator);
  entries.push(item('file.quit', 'menu.quit'));
  return { id: 'file', labelKey: 'menu.file', entries };
}

function viewMenu(context: MenuContext): MenuDefinition {
  return {
    id: 'view',
    labelKey: 'menu.view',
    entries: [
      item('view.surname_first', 'menu.surname_first', false, {
        checkbox: true,
        checked: context.surnameFirst,
      }),
    ],
  };
}

function toolsMenu(context: MenuContext): MenuDefinition {
  const active = context.activeTree;
  const idle = !context.busy;
  return {
    id: 'tools',
    labelKey: 'tools.menu',
    entries: [
      item('tools.find', 'tools.find', !active || !idle, { placeholder: true }),
      item('tools.calculator', 'tools.calculator', false, { placeholder: true }),
      item('tools.event_comparison', 'tools.event_comparison', !active || !idle, {
        placeholder: true,
      }),
      item('tools.date_calculator', 'tools.date_calculator', false, { placeholder: true }),
      item('tools.soundex', 'tools.soundex', false, { placeholder: true }),
      item('tools.merge_people', 'tools.merge_people', !active, { placeholder: true }),
      item('tools.database', 'tools.database', !active || !idle, { placeholder: true }),
      item('tools.dataclean', 'tools.dataclean', !active || !idle, { placeholder: true }),
      item('tools.placeclean', 'tools.placeclean', !active || !idle, { placeholder: true }),
      item('tools.geocode', 'tools.geocode', !active || !idle, { placeholder: true }),
      item('tools.gazetteer', 'tools.gazetteer', !active || !idle, { placeholder: true }),
      item('tools.media_repair', 'tools.media_repair', !active || !idle, { placeholder: true }),
      item('tools.share_bundle', 'tools.share_bundle', !active || !idle, { placeholder: true }),
      item('tools.replace', 'tools.replace', !active || !idle, { placeholder: true }),
    ],
  };
}

function reportsMenu(context: MenuContext): MenuDefinition {
  const reportDisabled = !context.activeTree || context.busy;
  const report = (id: string, labelKey: string): MenuEntry =>
    item(`reports.${id}`, labelKey, reportDisabled, { placeholder: true });
  return {
    id: 'reports',
    labelKey: 'menu.reports',
    entries: [
      report('photo_tree', 'tools.photo_tree'),
      report('scrapbook', 'tools.scrapbook'),
      separator,
      report('pedigree_chart', 'tools.pedigree_chart'),
      report('fan_chart', 'tools.fan_chart'),
      report('hourglass_chart', 'tools.hourglass_chart'),
      report('wall_chart', 'tools.wall_chart'),
      separator,
      report('ahnentafel_list', 'tools.ahnentafel_list'),
      report('descendant_list', 'tools.descendant_list'),
      report('family_sheet', 'tools.family_sheet'),
      report('individual_summary', 'tools.individual_summary'),
      report('individual_list', 'tools.individual_list'),
      report('kinship_report', 'tools.kinship_report'),
      report('calendar_reports', 'tools.calendar_reports'),
      report('timeline', 'tools.timeline'),
      report('administrative_lists', 'tools.administrative_lists'),
      report('audit_log', 'tools.audit_log'),
      report('cleanup_reports', 'tools.cleanup_reports'),
      separator,
      report('family_book', 'tools.family_book'),
      report('website', 'tools.website'),
      separator,
      item('reports.print_settings', 'tools.print_settings', false, { placeholder: true }),
    ],
  };
}

function bookmarksMenu(context: MenuContext): MenuDefinition {
  const entries: MenuEntry[] =
    context.bookmarks.length === 0
      ? [{ kind: 'empty', id: 'bookmarks.empty', labelKey: 'bookmarks.empty' }]
      : context.bookmarks.map((bookmark) => ({
          kind: 'bookmark',
          id: `bookmarks.${bookmark.person_id}`,
          personId: bookmark.person_id,
          label: bookmark.name,
        }));
  return { id: 'bookmarks', labelKey: 'bookmarks.menu', entries };
}

function helpMenu(): MenuDefinition {
  return {
    id: 'help',
    labelKey: 'menu.help',
    entries: [
      item('help.about', 'menu.about'),
      separator,
      item('help.report_bug', 'menu.report_bug'),
    ],
  };
}

export function buildMenuModel(context: MenuContext): MenuDefinition[] {
  const menus: MenuDefinition[] = [fileMenu(context)];
  if (context.activeTree) {
    menus.push(viewMenu(context));
  }
  if (!context.largeTree) {
    menus.push(toolsMenu(context), reportsMenu(context));
  }
  if (context.activeTree) {
    menus.push(bookmarksMenu(context));
  }
  menus.push(helpMenu());
  return menus;
}
