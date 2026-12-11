/** Types mirroring the backend JSON contracts (see docs/API.md). */

export type ToolId = 'claude_code' | 'codex' | 'opencode' | 'antigravity';
export const TOOL_IDS: ToolId[] = ['claude_code', 'codex', 'opencode', 'antigravity'];
export type Kind = 'skill' | 'plugin';
export type Scope = 'global' | 'local';
export type InstallStatus = 'active' | 'disabled' | 'problem' | 'unknown';
export type Mechanism = 'hub' | 'command' | 'unsupported';
export type CompatStatus = 'compatible' | 'partial' | 'incompatible' | 'unverified';
export type UpdateStatus = 'available' | 'pinned_newer' | 'up_to_date' | 'error' | 'not_checkable' | 'unknown';
export type Priority = 'low' | 'medium' | 'high' | 'critical';
export type Category =
  | 'updates'
  | 'security'
  | 'compatibility'
  | 'tools'
  | 'integrations'
  | 'projects'
  | 'installations'
  | 'system'
  | 'general';
export const CATEGORIES: Category[] = [
  'updates',
  'security',
  'compatibility',
  'tools',
  'integrations',
  'projects',
  'installations',
  'system',
  'general',
];
export const PRIORITIES: Priority[] = ['critical', 'high', 'medium', 'low'];

export interface Paged<T> {
  items: T[];
  total: number;
  page: number;
  page_size: number;
}

export interface SourceInfo {
  url: string | null;
  ref: string | null;
  ref_kind: string | null;
  commit: string | null;
  subpath: string | null;
  evidence: string | null;
}

export interface CommitInfo {
  sha: string;
  author?: string;
  date?: string;
  subject: string;
}

export interface UpdateSummary {
  branch?: string | null;
  to_commit?: string | null;
  to_version?: string | null;
  from_commit?: string | null;
  pinned?: boolean;
  note?: string | null;
  commits?: CommitInfo[];
  commit_count?: number;
  compare_url?: string;
  changelog?: { file: string; excerpt: string } | null;
  changed_files?: string[];
  breaking_hints?: string[];
  release?: { tag?: string; name?: string; url?: string; notes?: string; published_at?: string } | null;
  newest_tag?: string | null;
  [k: string]: unknown;
}

export interface UpdateInfo {
  status: UpdateStatus | null;
  available_version: string | null;
  available_commit: string | null;
  summary: UpdateSummary | null;
  checked_at: string | null;
  error: string | null;
}

export interface CapabilityRes {
  mechanism: Mechanism;
  commands: string[];
  reason: string | null;
}

export interface Installation {
  id: string;
  integration_id: string;
  tool: ToolId;
  kind: Kind;
  scope: Scope;
  project_id: string | null;
  project_name: string | null;
  project_path: string | null;
  path: string;
  tool_key: string | null;
  origin: string;
  format: string;
  name: string;
  description: string | null;
  version: string | null;
  version_source: string | null;
  status: InstallStatus;
  status_detail: string | null;
  read_only: boolean;
  managed_by_hub: boolean;
  source: SourceInfo;
  pinned: boolean;
  installed_at: string | null;
  installed_at_confidence: 'proven' | 'estimated' | 'unknown' | null;
  installed_at_source: string | null;
  first_seen_at: string;
  last_seen_at: string;
  last_modified_at: string | null;
  content_hash: string | null;
  locally_modified: boolean | null;
  update: UpdateInfo;
  missing_since: string | null;
  metadata: Record<string, unknown>;
  capabilities?: { toggle: CapabilityRes; toggle_to: 'enable' | 'disable'; remove: CapabilityRes };
  backups?: Backup[];
}

export interface IntegrationStats {
  installations: number;
  tools: number;
  paths: number;
  versions: number;
  globals: number;
  locals: number;
  updates: number;
  pinned_newer: number;
  problems: number;
  active: number;
  disabled: number;
  modified: number;
  unknown_source: number;
  managed: number;
}

export interface Integration {
  id: string;
  kind: Kind;
  name: string;
  display_name: string | null;
  description: string | null;
  homepage: string | null;
  license: string | null;
  source_url: string | null;
  first_seen_at: string;
  tools: ToolId[];
  stats: IntegrationStats;
  flags: {
    duplicate: boolean;
    version_conflict: boolean;
    modified: boolean;
    problem: boolean;
    unknown_source: boolean;
    update_available: boolean;
  };
  last_modified_at: string | null;
  installed_at: string | null;
  installations: Installation[];
}

export interface Evidence {
  kind: string;
  detail: string;
  source: string | null;
}

export interface CompatResult {
  tool: ToolId;
  status: CompatStatus;
  details: { summary: string; works: string[]; not_working: string[]; adaptations: string[]; unavailable: string[] };
  evidence: Evidence[];
  evaluated_at?: string;
  origin?: 'auto' | 'user';
}

export interface IntegrationDetail extends Integration {
  compatibility: CompatResult[];
  operations: Operation[];
}

export interface DocSource {
  file: string;
  path: string;
  kind: string;
  content: string;
  truncated: boolean;
}

export interface DocSection {
  heading: string;
  level: number;
  content: string;
  file: string;
}

export interface ToolUsage {
  invocation: string[];
  automatic: string;
  restart: string;
  sources: string[];
}

export interface ToolDoc {
  tool: ToolId;
  installed: boolean;
  installations: { id: string; scope: Scope; project_name: string | null; path: string; status: InstallStatus }[];
  compatibility: CompatResult | null;
  usage: ToolUsage | null;
  invocation: string[];
  package_sections: DocSection[];
  capabilities: { kind: Kind; operation: string; mechanism: Mechanism; note: string }[];
}

export interface IntegrationDocs {
  integration_id: string;
  representative_path: string | null;
  sources: DocSource[];
  components: { commands: string[]; skills: string[]; agents: string[]; hooks: boolean; mcp: boolean };
  tool_sections: { tool: ToolId; sections: DocSection[] }[];
  generated_at: string;
  tools: ToolDoc[];
  frontmatter: Record<string, unknown> | null;
}

export interface Notification {
  id: string;
  dedup_key: string;
  category: Category;
  priority: Priority;
  event_type: string;
  params: Record<string, unknown>;
  tool: ToolId | null;
  integration_id: string | null;
  integration_name: string | null;
  installation_id: string | null;
  project_id: string | null;
  project_name: string | null;
  source_label: string | null;
  source_url: string | null;
  action: { kind: string; route: string | null; url: string | null } | null;
  push_eligible: boolean;
  occurrences: number;
  created_at: string;
  last_occurred_at: string;
  read_at: string | null;
  archived_at: string | null;
  dismissed_at: string | null;
  expires_at: string | null;
  delivery: { sent: number; failed: number; pending: number };
}

export interface NotificationCounts {
  unread: number;
  by_priority: Partial<Record<Priority, number>>;
  by_category?: Partial<Record<Category, number>>;
}

export type OperationKind = 'install' | 'update' | 'remove' | 'enable' | 'disable' | 'rollback' | 'tool_update';
export const OPERATION_KINDS: OperationKind[] = [
  'install',
  'update',
  'remove',
  'enable',
  'disable',
  'rollback',
  'tool_update',
];

/** How GinHub can run official tool commands (`GET /host-commands`). */
export type RunnerMode = 'direct' | 'host_agent' | 'none';
export type RunnerReason = 'disabled' | 'agent_not_installed' | 'agent_not_running' | 'agent_outdated';
export interface RunnerStatus {
  mode: RunnerMode;
  available: boolean;
  reason: RunnerReason | null;
  in_container: boolean;
  agent: { version: string; pid: number; os: string; started_at: string; heartbeat_at: string } | null;
}

export interface ToolUpdatePlan {
  plan_id: string;
  tool: ToolId;
  name: string;
  detected: boolean;
  installed_version: string | null;
  latest_version: string | null;
  update_available: boolean | null;
  command: string | null;
  manual_command: string | null;
  runnable: boolean;
  run_via: RunnerMode | null;
  runner_reason: RunnerReason | null;
  reason: string | null;
  docs_url: string;
  release_notes_url: string | null;
  executable: number;
}

/** Output of an official command GinHub ran (operation details). */
export interface CommandRunDetails {
  command?: string;
  exit_code?: number | null;
  output?: string;
  via?: RunnerMode;
  timed_out?: boolean;
  approval?: { command: string; sha256: string };
}

export interface Operation {
  id: string;
  batch_id: string | null;
  kind: OperationKind;
  status: 'pending' | 'running' | 'succeeded' | 'failed' | 'skipped' | 'interrupted';
  tool: ToolId | null;
  scope: Scope | null;
  project_id: string | null;
  project_name: string | null;
  installation_id: string | null;
  integration_name: string | null;
  from_version: string | null;
  to_version: string | null;
  progress: number;
  message: string | null;
  error: string | null;
  details: Record<string, unknown> | null;
  backup_id: string | null;
  backup_restorable: boolean | null;
  backup_restored_at: string | null;
  created_at: string;
  started_at: string | null;
  finished_at: string | null;
}

export interface Batch {
  batch_id: string;
  done: boolean;
  total: number;
  succeeded: number;
  failed: number;
  skipped: number;
  running: number;
  pending: number;
  interrupted: number;
  operations: Operation[];
}

export interface Backup {
  id: string;
  installation_id: string | null;
  operation_id: string | null;
  tool: ToolId | null;
  original_path: string;
  content_path: string | null;
  content_is_file: boolean;
  config_files: { original: string; backup: string | null }[];
  file_count: number;
  size_bytes: number;
  created_at: string;
  restored_at: string | null;
  restorable: boolean;
  metadata: Record<string, unknown>;
}

export interface ToolInfo {
  id: ToolId;
  name: string;
  detected: boolean;
  installed_version: string | null;
  version_source: string | null;
  version_detected_at: string | null;
  latest_version: string | null;
  latest_version_source: string | null;
  latest_checked_at: string | null;
  latest_check_error: string | null;
  update_available: boolean | null;
  release_notes_url: string | null;
  changelog_excerpt: string | null;
  extra: Record<string, unknown> | null;
  config_dirs: { label: string; path: string; exists: boolean; writable: boolean }[];
  update_command: string | null;
  docs_url: string | null;
  capabilities: { kind: Kind; operation: string; mechanism: Mechanism; note: string }[];
  usage: Partial<Record<Kind, ToolUsage>>;
  watch_paths: string[];
  counts: { skills: number; plugins: number; global: number; local: number; problems: number; updates: number };
}

export interface Project {
  id: string;
  name: string;
  path: string;
  created_at: string;
  last_scanned_at: string | null;
  status: string;
  installations: number;
  skills: number;
  plugins: number;
  updates_available: number;
}

export interface Job {
  id: string;
  interval_secs: number;
  min_interval_secs: number;
  enabled: boolean;
  next_run_at: string | null;
  last_started_at: string | null;
  last_finished_at: string | null;
  last_status: string | null;
  last_error: string | null;
  consecutive_failures: number;
  running: boolean;
  last_run: {
    trigger: string;
    started_at: string;
    finished_at: string | null;
    status: string;
    summary: unknown;
    error: string | null;
  } | null;
}

export interface WorkerStatus {
  active: boolean;
  owner: string | null;
  lease_expires_at: string | null;
}

export interface InventorySummary {
  integrations: number;
  skills: number;
  plugins: number;
  installations: number;
  global: number;
  local: number;
  updates_available: number;
  pinned_newer: number;
  update_errors: number;
  problems: number;
  locally_modified: number;
  unknown_source: number;
  missing: number;
  managed_by_hub: number;
  duplicates: number;
  version_conflicts: number;
  projects: number;
  projects_missing: number;
  tool_updates: number;
  by_tool: {
    tool: ToolId;
    skills: number;
    plugins: number;
    global: number;
    local: number;
    updates: number;
    problems: number;
    disabled: number;
  }[];
}

export interface Dashboard {
  inventory: InventorySummary;
  notifications: NotificationCounts;
  jobs: Job[];
  worker: WorkerStatus;
  worker_enabled: boolean;
  tools: Pick<
    ToolInfo,
    | 'id'
    | 'name'
    | 'detected'
    | 'installed_version'
    | 'latest_version'
    | 'update_available'
    | 'counts'
    | 'latest_checked_at'
  >[];
  recent_operations: Operation[];
  recent_notifications: Notification[];
  projects: number;
  push_subscriptions: number;
}

export interface Meta {
  name: string;
  version: string;
  access_token_required: boolean;
  authenticated: boolean;
  vapid_public_key: string;
  repository: string;
  home?: string;
  project_roots?: string[];
  writable_roots?: string[];
  data_dir?: string;
  host_probe?: string | null;
  worker_enabled?: boolean;
  watch_enabled?: boolean;
  github_token?: boolean;
}

export interface NotificationPrefs {
  enabled: boolean;
  categories: Record<Category, { enabled: boolean; push: boolean }>;
  push_min_priority: Priority;
  muted_tools: ToolId[];
  muted_integrations: string[];
  snooze_until: string | null;
  quiet_hours: { enabled: boolean; start: string; end: string };
  utc_offset_minutes: number;
  max_push_per_hour: number;
  dedup_window_hours: number;
  retention_days: number;
  push_language: 'pt-BR' | 'en-US';
}

export interface HubSettings {
  check_on_open: boolean;
  check_on_open_min_minutes: number;
  backup_retention_days: number;
  missing_retention_days: number;
}

export interface PushSubscription {
  id: string;
  endpoint_host: string;
  label: string | null;
  user_agent: string | null;
  created_at: string;
  last_success_at: string | null;
  last_failure_at: string | null;
  failure_count: number;
  enabled: boolean;
}

/* ---- Operation plans ---- */

export interface FileDiff {
  added: string[];
  removed: string[];
  modified: string[];
}

export interface EditPreview {
  file: string;
  description: string;
  creates_file: boolean;
  changed: boolean;
  removed_lines: string[];
  added_lines: string[];
}

export interface Risk {
  code: string;
  level: 'info' | 'warning' | 'danger' | string;
  detail: string;
}

export interface ResolvedRef {
  requested: string | null;
  name: string | null;
  kind: 'branch' | 'tag' | 'commit' | 'default';
  commit: string;
}

export interface RefChoice {
  name: string;
  kind: 'branch' | 'tag' | 'commit' | 'default';
  commit: string;
}

export interface TargetMechanism {
  mechanism: Mechanism;
  destination: string | null;
  commands: string[];
  reason: string | null;
}

export interface TargetOption {
  tool: ToolId;
  tool_detected: boolean;
  strategy: 'package' | 'bundled_skills' | 'none';
  format: string | null;
  global: TargetMechanism;
  local: TargetMechanism;
}

export interface PackageDto {
  id: string;
  kind: Kind;
  formats: string[];
  name: string;
  display_name: string | null;
  description: string | null;
  version: string | null;
  license: string | null;
  subpath: string;
  single_file: boolean;
  file_count: number;
  total_bytes: number;
  bundled_skills: string[];
  features: Record<string, unknown>;
  risks: Risk[];
  frontmatter: Record<string, unknown> | null;
  compatibility: CompatResult[];
  targets: TargetOption[];
}

export interface DocumentedCommand {
  file: string;
  heading: string | null;
  command: string;
}

export interface Analysis {
  analysis_id: string;
  url: string;
  reference: ResolvedRef;
  branches: RefChoice[];
  tags: RefChoice[];
  packages: PackageDto[];
  readme: { path: string; content: string } | null;
  license: string | null;
  symlinks_excluded: string[];
  documented_commands: DocumentedCommand[];
  declared_tools: string[];
  warnings: string[];
}

export interface InstallPlanUnit {
  key: string;
  package_id: string;
  name: string;
  kind: Kind;
  format: string | null;
  subpath: string;
  tools: ToolId[];
  scope: Scope;
  project_id: string | null;
  project_name: string | null;
  project_path: string | null;
  mechanism: Mechanism;
  destination: string | null;
  commands: string[];
  reason: string | null;
  blocked: { code: string; message: string } | null;
  also_loaded_by: ToolId[];
  file_count: number;
  total_bytes: number;
  version: string | null;
  risks: Risk[];
  note: string | null;
}

export interface InstallPlan {
  plan_id: string;
  analysis_id: string;
  url: string;
  reference: ResolvedRef;
  pinned: boolean;
  units: InstallPlanUnit[];
  executable: number;
  commands_only: number;
  blocked: number;
  documented_commands: DocumentedCommand[];
  created_at: string;
}

export interface AffectedInstallation {
  id: string;
  tool: ToolId;
  name: string;
  scope: Scope;
  project_name: string | null;
}

export interface RemovalUnit {
  key: string;
  installation_ids: string[];
  name: string;
  tool: ToolId;
  scope: Scope;
  project_id: string | null;
  project_name: string | null;
  path: string;
  mechanism: Mechanism;
  paths: string[];
  file_count: number;
  total_bytes: number;
  config_changes: EditPreview[];
  commands: string[];
  reason: string | null;
  blocked: string | null;
  also_affected: AffectedInstallation[];
  managed_by_hub: boolean;
  locally_modified: boolean | null;
}

export interface RemovalPlan {
  plan_id: string;
  units: RemovalUnit[];
  executable: number;
  commands_only: number;
  blocked: number;
}

export interface ToggleUnit {
  installation_id: string;
  name: string;
  tool: ToolId;
  scope: Scope;
  project_id: string | null;
  project_name: string | null;
  path: string;
  current_status: InstallStatus;
  mechanism: Mechanism;
  config_changes: EditPreview[];
  commands: string[];
  reason: string | null;
  blocked: string | null;
  restart_note: string;
}

export interface TogglePlan {
  plan_id: string;
  enable: boolean;
  units: ToggleUnit[];
  executable: number;
}

export interface UpdateUnit {
  installation_id: string;
  name: string;
  tool: ToolId;
  kind: Kind;
  scope: Scope;
  project_id: string | null;
  project_name: string | null;
  path: string;
  source_url: string | null;
  from_version: string | null;
  from_commit: string | null;
  to_version: string | null;
  to_commit: string | null;
  to_ref: string | null;
  pinned_change: boolean;
  mechanism: Mechanism;
  commands: string[];
  reason: string | null;
  runnable: boolean;
  run_via: RunnerMode | null;
  runner_reason: RunnerReason | null;
  blocked: string | null;
  changes: FileDiff;
  local_modifications: FileDiff | null;
  conflicts: string[];
  preserved_files: string[];
  baseline_known: boolean;
  also_affected: ToolId[];
  summary: UpdateSummary | null;
}

export interface UpdatePlan {
  plan_id: string;
  policy: 'overwrite' | 'keep_local';
  units: UpdateUnit[];
  executable: number;
  commands_only: number;
  blocked: number;
}

export interface RollbackPlan {
  operation: Operation;
  backup_id: string;
  original_path: string;
  restores_content: boolean;
  removes_path: boolean;
  config_files: string[];
  backup_created_at: string;
  file_count: number;
}

export type HubEvent =
  | { type: 'hello' }
  | { type: 'resync'; missed: number }
  | { type: 'notification'; notification: Notification; new: boolean }
  | { type: 'notifications_changed' }
  | { type: 'operation'; operation: Operation }
  | { type: 'batch_finished'; batch_id: string; summary: Batch }
  | { type: 'inventory_changed'; summary: unknown }
  | { type: 'tools_changed' }
  | { type: 'job'; job_id: string; status: string };

export type MatrixRow = Omit<Integration, 'installations'> & {
  compatibility: Partial<Record<ToolId, { status: CompatStatus; origin: 'auto' | 'user' }>>;
};

export interface Facets {
  tool: Partial<Record<ToolId, number>>;
  kind: Partial<Record<Kind, number>>;
  scope: Partial<Record<Scope, number>>;
  status: Partial<Record<InstallStatus, number>>;
  origin: Record<string, number>;
  update_status: Partial<Record<UpdateStatus, number>>;
}
