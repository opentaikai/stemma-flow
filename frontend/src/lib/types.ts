export type ThemeMode = 'Light' | 'Dark' | 'System';

export interface AppConfig {
  theme: ThemeMode;
  font_size: number;
  reverse_place_names: boolean;
  allow_online_geocoding: boolean;
  allow_online_map_tiles: boolean;
  language: string;
  people_columns: unknown[];
  saved_searches: unknown[];
  print_profiles: unknown;
  report_format: unknown;
  researcher_name: string;
}

export interface JobStatusDto {
  kind: string;
  text: string;
  is_error: boolean;
}

export interface TreeSummaryDto {
  path: string;
  people: number;
  families: number;
  events: number;
  large: boolean;
  surname_first: boolean;
  root_person_id: string | null;
}

export interface BookmarkDto {
  person_id: string;
  name: string;
}

export interface BootstrapDto {
  version: string;
  repository: string;
  issues_url: string;
  license_name: string;
  license_url: string;
  config: AppConfig;
  recent_trees: string[];
  bookmarks: BookmarkDto[];
  active_tree: TreeSummaryDto | null;
  selected_person_id: string | null;
  warnings: string[];
  status: JobStatusDto;
  busy: boolean;
  import_progress: number | null;
}

export interface PollDto {
  changed: boolean;
  tree_changed: boolean;
  rows_changed: boolean;
  people_changed: string[];
  busy: boolean;
  status: JobStatusDto;
  import_progress: number | null;
  active_tree: TreeSummaryDto | null;
  selected_person_id: string | null;
}

export interface RectDto {
  min_x: number;
  min_y: number;
  max_x: number;
  max_y: number;
}

export interface GraphNodeDto {
  person_id: string;
  display_name: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface GraphChildDto {
  person_id: string;
  x: number;
  y: number;
}

export interface GraphUnionDto {
  family_id: string;
  parents: string[];
  spouse_line: [[number, number], [number, number]] | null;
  union: [number, number];
  trunk_y: number;
  trunk_lane: number;
  parent_rank_y: number;
  children: GraphChildDto[];
}

export interface GraphSegmentDto {
  from: [number, number];
  to: [number, number];
}

export interface GraphSceneDto {
  nodes: GraphNodeDto[];
  unions: GraphUnionDto[];
  connectors: GraphSegmentDto[];
  bounds: RectDto;
  total_people: number;
  total_families: number;
  total_events: number;
  truncated: boolean;
}

export interface PeopleCursorDto {
  keys: string[];
  id: string;
}

export interface PeoplePageRequestDto {
  filter: string;
  sort: string;
  ascending: boolean;
  after: PeopleCursorDto | null;
  limit: number;
}

export interface PersonSummaryDto {
  id: string;
  display_name: string;
  given_name: string;
  middle_name: string;
  surname: string;
  nickname: string;
  name_prefix: string;
  name_suffix: string;
  gender: string;
  birth: string | null;
  birth_place: string | null;
  death: string | null;
  death_place: string | null;
}

export interface PeoplePageDto {
  people: PersonSummaryDto[];
  total: number;
  next: PeopleCursorDto | null;
}

export interface PersonDetails {
  given_name: string;
  middle_name: string;
  surname: string;
  nickname: string;
  name_prefix: string;
  name_suffix: string;
  gender: string;
  birth_date: string | null;
  birth_place: string | null;
  death_date: string | null;
  death_place: string | null;
}

export interface RelatedPersonDto {
  id: string;
  label: string;
  family_id: string | null;
  pedigree: string | null;
  marriage_date: string | null;
  marriage_place: string | null;
}

export interface FamilyLinkDto {
  id: string;
  label: string;
}

export interface RelationshipsDto {
  parents: RelatedPersonDto[];
  siblings: RelatedPersonDto[];
  spouses: RelatedPersonDto[];
  children: RelatedPersonDto[];
  families: FamilyLinkDto[];
}

export interface AlternateNameDto {
  id: string;
  name_type: string;
  display_name: string;
}

export interface NoteDto {
  id: string;
  body: string;
}

export interface PersonPrivacyDto {
  private: boolean;
  living_override: boolean | null;
  auto_living: boolean;
  effective_living: boolean;
}

export interface PersonInspectorDto {
  id: string;
  display_name: string;
  details: PersonDetails;
  relationships: RelationshipsDto;
  alternate_names: AlternateNameDto[];
  notes: NoteDto[];
  privacy: PersonPrivacyDto | null;
  bookmarked: boolean;
  is_root: boolean;
  surname_first: boolean;
}

export function blankToNull(value: string): string | null {
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : null;
}

export function emptyDetails(): PersonDetails {
  return {
    given_name: '',
    middle_name: '',
    surname: '',
    nickname: '',
    name_prefix: '',
    name_suffix: '',
    gender: 'U',
    birth_date: null,
    birth_place: null,
    death_date: null,
    death_place: null,
  };
}
