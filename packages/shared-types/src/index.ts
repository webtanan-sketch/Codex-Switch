/** Public metadata only. Never add an authentication payload or token field. */
export interface Profile { id: string; name: string; identity: { email: string | null; plan: string | null }; createdAt: number; lastUsedAt: number | null; lastSyncedAt: number; disabled: boolean }
export interface ManagerState { profiles: Profile[]; activeProfileId: string | null; previousProfileId: string | null }
export interface Settings { vscodePath: string | null; codexPath: string | null; notificationsEnabled: boolean; quotaAlertsEnabled: boolean; smsEnabled: boolean; smsRecipient: string | null; smsFrom: string | null; smsConfigured: boolean }
export interface Diagnostics { windows: boolean; home: string; authPresent: boolean; configPresent: boolean; storage: "file" | "auto" | "keyring" | "ephemeral" | "unspecified"; vscodePath: string | null; codexPath: string | null; legacyMaintenancePresent: boolean; legacyProfilesPresent: boolean; recoveryPending: boolean }
export interface Snapshot { state: ManagerState; settings: Settings; diagnostics: Diagnostics; ipcReady: boolean; studioV2Enabled: boolean }
export interface RecentStudioProject { id: string; name: string; path: string }
export interface OpenedStudioProject { project: RecentStudioProject; git: {root: string; branch: string | null; linked: boolean} | null }
export interface StudioProjectChange {
  id: string;
  path: string;
  area: "staged" | "working" | "untracked";
  status: "added" | "modified" | "removed" | "type-changed" | "conflict";
}
export interface StudioProjectChanges { changes: StudioProjectChange[]; truncated: boolean }
export type StudioReviewPatch =
  | {kind: "text"; patch: string; truncated: boolean}
  | {kind: "no-text-change" | "protected" | "unavailable" | "too-large"};
export type StudioScopeStatus = "unbound" | "signed-out" | "signing-in" | "identity-mismatch" | "invalid-credentials" | "ready";
export interface StudioProjectThreads { threads: {id: string; name: string | null}[]; hasMore: boolean; nextCursor: string | null }
export interface StudioRecoveryIntent { intentId: string; createdAt: number; nativeThreadId: string | null; nativeTurnId: string | null }
export interface StudioThreadHistory {
  messages: {id: string; turnId: string; role: "user" | "assistant"; text: string; truncated: boolean}[];
  nextCursor: string | null;
}
export interface StudioDraftTarget { projectId: string; profileId: string; threadId: string | null }
export interface StudioDraftAttachment {
  id: string;
  name: string;
  kind: "image" | "text";
  external: boolean;
  size: number;
  preview: string;
}
export interface StudioDraft {
  prompt: string;
  revision: number;
  attachments: StudioDraftAttachment[];
}
export interface StudioCommandActivity {
  id: string;
  state: "inProgress" | "completed" | "failed" | "declined" | "interrupted" | "unavailable";
  command: string | null;
  exitCode: number | null;
  durationMs: number | null;
  output: string;
  redacted: boolean;
  truncated: boolean;
  testOutput: StudioTestOutput | null;
}

export type StudioTestRunner = "rust" | "nodeSpec" | "nodeTap" | "pytest";
export interface StudioStoredCommandLog {
  intent: string;
  id: string;
  name: string | null;
  exitCode: number | null;
  partial: boolean;
  redacted: boolean;
  capturedAt: number;
}
export interface StudioCommandLogPage { text: string; nextOffset: number | null }
export type StudioTestOutcome = "passed" | "failed" | "skipped" | "errors" | "cancelled" | "todo" |
  "expectedFailures" | "unexpectedPasses" | "measured" | "filtered" | "warnings";
export interface StudioTestOutput {
  summaries: Partial<Record<StudioTestRunner, {reports: number; counts: Partial<Record<StudioTestOutcome, number>>}>>;
  details: string[];
  detailsLimited: boolean;
}

export interface StudioMcpStartup {
  name: string;
  environmentId: string | null;
  state: "starting" | "ready" | "failed" | "cancelled";
  reauthenticationRequired: boolean;
}

export type StudioConfigSource = "packagedDefaults" | "mdm" | "system" | "enterpriseManaged" | "user" | "project" |
  "sessionFlags" | "legacyManagedConfigTomlFromFile" | "legacyManagedConfigTomlFromMdm" | "unknown";
export type StudioSandboxMode = "read-only" | "workspace-write" | "danger-full-access";
export type StudioApprovalPolicy = "never" | "on-request" | "untrusted" | "on-failure" | "granular";
type StudioInspection<T> = {status: "ready"; value: T} | {status: "unsupported" | "unavailable"};
type StudioInventory<T> = {items: T[]; limited: boolean};

export interface StudioConfigurationReport {
  model: string | null;
  provider: string | null;
  configuredSandbox: StudioSandboxMode | null;
  configuredApproval: StudioApprovalPolicy | null;
  hooksEnabled: boolean | null;
  layers: StudioInventory<{source: StudioConfigSource; active: boolean}>;
  mcp: StudioInventory<{name: string; enabled: boolean; required: boolean;
    transport: "stdio" | "http" | "unknown"; source: StudioConfigSource | null}>;
  requirements: StudioInspection<{managed: boolean; sandboxModes: StudioSandboxMode[] | null;
    approvalPolicies: StudioApprovalPolicy[] | null; allowLocal: boolean | null}>;
  hooks: StudioInspection<{enabled: number; disabled: number; errors: number; warnings: number}>;
  windowsSandbox: StudioInspection<"ready" | "notConfigured" | "updateRequired" | "unknown">;
  sources: {scope: "studio" | "project"; instructions: string | null; rules: StudioInventory<string>; readable: boolean}[];
}

export interface StudioSearchHit {
  path: string;
  source: "tracked" | "untracked" | "local";
  size: number;
  modifiedAt: number | null;
  sha256: string | null;
  lines: {number: number; excerpt: string}[];
  moreLines: boolean;
}

export interface StudioProjectSearchResults {
  files: StudioSearchHit[];
  inspected: number;
  skipped: number;
  limited: boolean;
  gitInventory: boolean;
}

export interface StudioSkill {
  id: string;
  name: string;
  description: string;
  source: "repo" | "user" | "system" | "admin" | "unknown";
  external: boolean;
  enabled: boolean;
  available: boolean;
  dependencies: number;
}

export interface StudioSkillInventory {
  skills: StudioSkill[];
  skipped: number;
  discoveryErrors: number;
}

export interface StudioModelOption {
  id: string; model: string; displayName: string;
  defaultReasoningEffort: string;
  supportedReasoningEfforts: {reasoningEffort: string; description: string}[];
  inputModalities: string[] | null; isDefault: boolean;
}
export interface StudioModelCatalog {models: StudioModelOption[]; complete: boolean}

export interface StudioModelChoice {model: string; effort: string}

export interface StudioSubmissionOptions {
  attachmentIds: string[];
  shareExternal: boolean;
  reviewChanges: boolean;
  workspaceWrite?: boolean;
  fullAccess?: boolean;
  skillIds: string[];
  shareExternalSkills: boolean;
  tokenBudget: number | null;
  retainCommandLogs: boolean;
  deferredId?: string;
  modelChoice?: StudioModelChoice;
}

export interface StudioTokenCounts {
  inputTokens: number;
  cachedInputTokens: number;
  cacheWriteInputTokens: number | null;
  outputTokens: number;
  reasoningOutputTokens: number;
  totalTokens: number;
}

export interface StudioTurnUsage {
  thread: StudioTokenCounts;
  latest: StudioTokenCounts;
  turn: StudioTokenCounts | null;
  modelContextWindow: number | null;
  budget: number | null;
  budgetReached: boolean;
}

export interface StudioUsageTotals {
  recordedTurns: number;
  measuredTurns: number;
  totalTokens: number | null;
}

export interface StudioTokenLedger {
  project: StudioUsageTotals;
  thread: StudioUsageTotals | null;
  recent: {model: string; provider: string; turn: StudioTokenCounts | null; threadTokens: number;
    budgetTokens: number | null; recordedAt: number}[];
}

export type StudioSteerStatus = "accepted" | "rejected" | "unsupported" | "not-sent" | "unknown";
export interface StudioSteerReply {status: StudioSteerStatus; draftCleared: boolean}
export interface StudioSteeringIntent {
  id: string; threadId: string; turnId: string; draftRevision: number;
  status: "pending" | "unknown"; createdAt: number;
}
export interface StudioDeferredDraft {
  id: string; threadId: string | null; draftRevision: number; createdAt: number;
  unchangedTextOnly: boolean; scopeHasUnfinishedTurn: boolean;
  threadHasUnresolvedSteering: boolean;
}
export interface StudioHostResources {
  logicalParallelism: number | null;
  totalMemoryMib: number | null;
  availableMemoryMib: number | null;
  occupiedRunSlots: number;
  currentDispatchLimit: number;
  managedConnections: number | null;
  managedConnectionLimit: number;
  additionalWorkerHint: number | null;
}
export interface ActiveStudioRun {
  projectId: string; profileId: string; id: string;
  state: "starting" | "running" | "stopping" | "settling";
  awaitingApproval: boolean;
}
export interface StudioChatSnapshot {
  id: string;
  threadId: string | null;
  turnId: string | null;
  revision: number;
  prompt: string;
  attachmentNames: string[];
  skillNames: string[];
  mcpStartup: StudioMcpStartup[];
  model: string | null;
  requestedReasoningEffort?: string | null;
  usage: StudioTurnUsage | null;
  tokenBudget: number | null;
  usageStorageProblem: boolean;
  messages: {id: string; text: string}[];
  steeredMessages?: {id: string; text: string}[];
  commands: StudioCommandActivity[];
  commandsLimited: boolean;
  commandLogProblem: boolean;
  reviewChanges: boolean;
  workspaceWrite?: boolean;
  fullAccess?: boolean;
  approval: StudioApprovalPrompt | null;
  truncated: boolean;
  state: "starting" | "running" | "stopping" | "completed" | "interrupted" | "failed" | "quota" | "sign-in-required" | "review-required";
  problem: string | null;
}
export interface StudioApprovalPrompt {
  id: number;
  kind: "file-change" | "command";
  files: {path: string; operation: "add" | "update" | "delete"; moveTo: string | null; diff: string}[];
  command: string | null;
  cwd: string | null;
  reason: string | null;
}
export interface UsageWindow { kind: "primary" | "secondary"; usedPercent: number; durationMins: number | null; resetsAt: number | null }
export interface UsageBucket { id: string; name: string; windows: UsageWindow[] }
export interface UsageResetCredit { title: string | null; status: "available" | "redeeming" | "redeemed" | "unknown"; expiresAt: number | null }
export interface UsageSnapshot {
  profileId: string;
  checkedAt: number;
  windows: UsageWindow[];
  ordinaryUsageAllowed: boolean | null;
  providerBlocked: boolean;
  spendLimitReached: boolean;
  spendLimit: { remainingPercent: number; resetsAt: number | null } | null;
  resetCreditsAvailable: number | null;
  resetCredits: UsageResetCredit[] | null;
  additionalLimits: UsageBucket[];
}
export interface ProfileUsageRecord { profileId: string; usage: UsageSnapshot | null; error: string | null }
export interface UsageAlert { profileName: string; createdAt: number; kind: "quota-exhausted"; smsStatus: "disabled" | "sent" | "failed"; notificationStatus: "disabled" | "sent" | "failed" }
export interface UsageDashboard { records: ProfileUsageRecord[]; refreshing: boolean; lastAlert: UsageAlert | null; lastCheckedAt: number | null; networkPausedUntil: number | null }
export interface ProfileEvent { version: 1; type: "STATUS" | "PROFILE_CHANGED"; homeKey: string; profileId: string | null; profileName: string | null; timestamp: number }
