import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open, save } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import type {
  AppConfig,
  BookmarkDto,
  BootstrapDto,
  GraphSceneDto,
  PeoplePageDto,
  PeoplePageRequestDto,
  PersonDetails,
  PersonInspectorDto,
  PollDto,
} from './types';

const DB_FILTERS = [{ name: 'SQLite Database', extensions: ['db', 'sqlite'] }];
const GEDCOM_FILTERS = [{ name: 'GEDCOM File', extensions: ['ged', 'gedcom'] }];

export const api = {
  bootstrap: () => invoke<BootstrapDto>('bootstrap'),
  openTree: (path: string) => invoke<BootstrapDto>('open_tree', { path }),
  createTree: (path: string) => invoke<BootstrapDto>('create_tree', { path }),
  closeTree: () => invoke<BootstrapDto>('close_tree'),
  graphScene: () => invoke<GraphSceneDto>('graph_scene'),
  peoplePage: (request: PeoplePageRequestDto) =>
    invoke<PeoplePageDto>('people_page', { request }),
  selectPerson: (person: string | null) =>
    invoke<PersonInspectorDto | null>('select_person', { person }),
  personInspector: (person: string) =>
    invoke<PersonInspectorDto>('person_inspector', { person }),
  savePerson: (person: string, details: PersonDetails) =>
    invoke<PersonInspectorDto>('save_person', { person, details }),
  addPerson: (details: PersonDetails) =>
    invoke<PersonInspectorDto>('add_person', { details }),
  setRoot: (person: string | null) => invoke<BootstrapDto>('set_root', { person }),
  toggleBookmark: (person: string) =>
    invoke<PersonInspectorDto>('toggle_bookmark', { person }),
  listBookmarks: () => invoke<BookmarkDto[]>('list_bookmarks'),
  removeBookmark: (person: string) =>
    invoke<BookmarkDto[]>('remove_bookmark', { person }),
  setConfig: (config: AppConfig) => invoke<BootstrapDto>('set_config', { config }),
  setLanguage: (language: string) => invoke<BootstrapDto>('set_language', { language }),
  setSurnameFirst: (enabled: boolean) =>
    invoke<BootstrapDto>('set_surname_first', { enabled }),
  startImport: (source: string) => invoke<BootstrapDto>('start_import', { source }),
  startImportNew: (source: string, target: string) =>
    invoke<BootstrapDto>('start_import_new', { source, target }),
  cancelImport: () => invoke<BootstrapDto>('cancel_import'),
  pollApp: () => invoke<PollDto>('poll_app'),
};

function asPath(selected: string | string[] | null): string | null {
  if (typeof selected === 'string') return selected;
  if (Array.isArray(selected)) return selected[0] ?? null;
  return null;
}

export async function pickTreeFile(): Promise<string | null> {
  return asPath(await open({ multiple: false, directory: false, filters: DB_FILTERS }));
}

export async function pickNewTreePath(): Promise<string | null> {
  return asPath(
    await save({
      defaultPath: 'family_tree.db',
      filters: DB_FILTERS,
    }),
  );
}

export async function pickGedcomFile(): Promise<string | null> {
  return asPath(await open({ multiple: false, directory: false, filters: GEDCOM_FILTERS }));
}

export async function pickNewGedcomTreePath(): Promise<string | null> {
  return asPath(
    await save({
      defaultPath: 'family_tree.db',
      filters: DB_FILTERS,
    }),
  );
}


export async function openExternalUrl(url: string): Promise<void> {
  await openUrl(url);
}

export async function quitWindow(): Promise<void> {
  await getCurrentWindow().close();
}
