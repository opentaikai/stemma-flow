import { describe, expect, it } from 'vitest';
import { buildMenuModel } from '../src/lib/menu';
import type { BookmarkDto } from '../src/lib/types';

const baseContext = {
  activeTree: false,
  busy: false,
  largeTree: false,
  recentTrees: [] as string[],
  surnameFirst: false,
  bookmarks: [] as BookmarkDto[],
};

function entriesOf(id: string, context = baseContext) {
  const menu = buildMenuModel(context).find((candidate) => candidate.id === id);
  expect(menu, `menu ${id}`).toBeDefined();
  return menu!.entries;
}

function itemLabels(entries: ReturnType<typeof entriesOf>): string[] {
  return entries.flatMap((entry) => (entry.kind === 'item' ? [entry.labelKey] : []));
}

describe('application menu model', () => {
  it('matches the egui File menu ordering without a tree', () => {
    const menus = buildMenuModel(baseContext);
    expect(menus.map((menu) => menu.id)).toEqual(['file', 'tools', 'reports', 'help']);
    const file = entriesOf('file');
    expect(itemLabels(file)).toEqual([
      'menu.new_tree',
      'menu.open_tree',
      'menu.import_gedcom',
      'menu.export_gedcom',
      'menu.backup_tree',
      'menu.restore_backup',
      'menu.settings',
      'menu.quit',
    ]);
    expect(file.filter((entry) => entry.kind === 'separator')).toHaveLength(3);
    expect(file.find((entry) => entry.kind === 'item' && entry.id === 'file.export_gedcom')).toMatchObject({
      disabled: true,
      placeholder: true,
    });
    expect(file.find((entry) => entry.kind === 'item' && entry.id === 'file.backup_tree')).toMatchObject({
      disabled: true,
    });
    expect(file.find((entry) => entry.kind === 'item' && entry.id === 'file.restore_backup')).toMatchObject({
      disabled: false,
    });
    expect(file.some((entry) => entry.kind === 'item' && entry.id === 'file.close_tree')).toBe(false);
  });

  it('adds View, Bookmarks, Recent and Close Tree when a tree is active', () => {
    const context = {
      ...baseContext,
      activeTree: true,
      recentTrees: ['/tmp/family.db'],
    };
    const menus = buildMenuModel(context);
    expect(menus.map((menu) => menu.id)).toEqual([
      'file',
      'view',
      'tools',
      'reports',
      'bookmarks',
      'help',
    ]);
    const file = entriesOf('file', context);
    expect(file.find((entry) => entry.kind === 'item' && entry.id === 'file.recent')).toMatchObject({
      submenu: 'recent',
    });
    expect(file.find((entry) => entry.kind === 'item' && entry.id === 'file.close_tree')).toMatchObject({
      disabled: false,
    });
    expect(itemLabels(entriesOf('view', context))).toEqual(['menu.surname_first']);
    expect(entriesOf('bookmarks', context)).toEqual([
      { kind: 'empty', id: 'bookmarks.empty', labelKey: 'bookmarks.empty' },
    ]);
  });

  it('enables report and tool items based on tree and busy state', () => {
    const busyContext = { ...baseContext, activeTree: true, busy: true };
    const busyFile = entriesOf('file', busyContext);
    expect(busyFile.find((entry) => entry.kind === 'item' && entry.id === 'file.export_gedcom')).toMatchObject({
      disabled: true,
    });
    expect(busyFile.find((entry) => entry.kind === 'item' && entry.id === 'file.restore_backup')).toMatchObject({
      disabled: true,
    });
    const busyTools = entriesOf('tools', busyContext);
    expect(busyTools.find((entry) => entry.kind === 'item' && entry.id === 'tools.find')).toMatchObject({
      disabled: true,
    });
    expect(
      busyTools.find((entry) => entry.kind === 'item' && entry.id === 'tools.date_calculator'),
    ).toMatchObject({ disabled: false });
    expect(
      busyTools.find((entry) => entry.kind === 'item' && entry.id === 'tools.merge_people'),
    ).toMatchObject({ disabled: false });
    const busyReports = entriesOf('reports', busyContext);
    expect(
      busyReports.find((entry) => entry.kind === 'item' && entry.id === 'reports.photo_tree'),
    ).toMatchObject({ disabled: true });
    expect(
      busyReports.find((entry) => entry.kind === 'item' && entry.id === 'reports.print_settings'),
    ).toMatchObject({ disabled: false });
  });

  it('keeps the egui Reports ordering and separators', () => {
    const context = { ...baseContext, activeTree: true };
    const reports = entriesOf('reports', context);
    expect(itemLabels(reports)).toEqual([
      'tools.photo_tree',
      'tools.scrapbook',
      'tools.pedigree_chart',
      'tools.fan_chart',
      'tools.hourglass_chart',
      'tools.wall_chart',
      'tools.ahnentafel_list',
      'tools.descendant_list',
      'tools.family_sheet',
      'tools.individual_summary',
      'tools.individual_list',
      'tools.kinship_report',
      'tools.calendar_reports',
      'tools.timeline',
      'tools.administrative_lists',
      'tools.audit_log',
      'tools.cleanup_reports',
      'tools.family_book',
      'tools.website',
      'tools.print_settings',
    ]);
    expect(reports.filter((entry) => entry.kind === 'separator')).toHaveLength(4);
  });

  it('renders bookmarks and hides tools/reports for large trees', () => {
    const context = {
      ...baseContext,
      activeTree: true,
      largeTree: true,
      surnameFirst: true,
      bookmarks: [{ person_id: 'p1', name: 'Ada King' }],
    };
    const menus = buildMenuModel(context);
    expect(menus.map((menu) => menu.id)).toEqual(['file', 'view', 'bookmarks', 'help']);
    expect(entriesOf('view', context)).toEqual([
      {
        kind: 'item',
        id: 'view.surname_first',
        labelKey: 'menu.surname_first',
        disabled: false,
        checkbox: true,
        checked: true,
      },
    ]);
    expect(entriesOf('bookmarks', context)).toEqual([
      { kind: 'bookmark', id: 'bookmarks.p1', personId: 'p1', label: 'Ada King' },
    ]);
  });
});
