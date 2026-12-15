export type ProviderKind = "claude" | "codex" | "antigravity" | "deepseek";
export type HostCliKind = "claude" | "codex" | "antigravity" | "deepseek";
export type WatermarkState = "healthy" | "sleepy" | "dizzy";
export type ThemeMode = "auto" | "dark" | "light";
export type BudgetMode = "balanced" | "cost_saver" | "custom";
export type QueuedCompactMode = "auto" | "notify";

export interface TokenBreakdown {
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
}

export interface SessionSnapshot {
  id: string;
  provider: ProviderKind;
  hostCli: HostCliKind;
  model: string;
  projectName: string;
  cwd: string;
  contextTokens: number;
  hardWindowLimit: number;
  perfBudget: number;
  perfRatio: number;
  hardRatio: number;
  watermarkState: WatermarkState;
  usage: TokenBreakdown;
  sessionCostUsd: number;
  updatedAt: number;
  lastCompactedAt?: number | null;
  isLive: boolean;
  isBusy?: boolean;
  hostAppPid?: number | null;
  hostAppName?: string | null;
  contextSource?: string | null;
  logPath?: string | null;
}

export interface DailySummary {
  totalCostUsd: number;
  byProviderUsd: Record<string, number>;
  totalTokens: number;
  cacheHitRatio: number;
}

export interface MonitorPayload {
  sessions: SessionSnapshot[];
  daily: DailySummary;
  alertCount: number;
  generatedAt: number;
}

export interface AppSettings {
  displayMode: "single" | "multi";
  maxOrbs: number;
  onlyActiveSessions: boolean;
  currency: "USD" | "CNY";
  usdToCny: number;
  budgetMode: BudgetMode;
  perfBudgetDefault: number;
  activeSkinId: string;
  lockedSessionId: string | null;
  wingExpanded: boolean;
  theme: ThemeMode;
  queuedCompactMode?: QueuedCompactMode;
  deepseekLogDir: string | null;
  compactCommands: Record<string, string>;
}

export interface SkinPack {
  id: string;
  name: string;
  mode: "states" | "spritesheet";
  builtin: boolean;
  healthySrc?: string | null;
  sleepySrc?: string | null;
  dizzySrc?: string | null;
  spritesheetSrc?: string | null;
  gridCols?: number | null;
  gridRows?: number | null;
  fps?: number | null;
}

export interface CompactResult {
  ok: boolean;
  method: "auto_injected" | "clipboard_fallback";
  message: string;
  needsPermission: boolean;
}

export type IqMatchMode = "exact" | "number" | "pattern" | "contains_all" | "json_fields";

export interface IqQuestion {
  id: string;
  title: string;
  category: "gsm_symbolic" | "cruxeval" | "bbh_logic" | "ifeval" | "custom" | string;
  prompt: string;
  expected: string;
  matchMode: IqMatchMode;
  tolerance?: number | null;
  source: string;
  custom: boolean;
}

export interface IqItemResult {
  questionId: string;
  title: string;
  category: string;
  prompt: string;
  expected: string;
  rawOutput: string;
  extractedAnswer: string;
  status: "pass" | "fail" | "error";
  reason: string;
  durationMs: number;
}

export interface IqDimensionScore {
  key: string;
  label: string;
  passed: number;
  total: number;
  pct: number;
}

export interface IqHistoryPoint {
  timestamp: number;
  score: number;
  model: string;
  hostCli: string;
  validCount: number;
  passedCount: number;
}

export interface IqReport {
  id: string;
  timestamp: number;
  hostCli: string;
  model: string;
  projectName: string;
  mode: string;
  score: number;
  validCount: number;
  passedCount: number;
  failedCount: number;
  errorCount: number;
  avgDurationMs: number;
  abortedByRateLimit: boolean;
  cancelled: boolean;
  abortReason?: string | null;
  dimensions: IqDimensionScore[];
  items: IqItemResult[];
  baselineAvg?: number | null;
  baselineDelta?: number | null;
  historyPoints: IqHistoryPoint[];
}

export interface IqProgressEvent {
  current: number;
  total: number;
  title: string;
  category: string;
  phase: string;
}

export interface IqSessionPromptBundle {
  token: string;
  promptText: string;
  questions: IqQuestion[];
  watchLogPath?: string | null;
  initialOffset: number;
}

export interface AppAboutInfo {
  version: string;
  author: string;
  repoUrl: string;
  license: string;
  platformLabel: string;
}

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseUrl: string;
  releaseNotes: string;
  assetName?: string | null;
  assetUrl?: string | null;
  assetSize: number;
  publishedAt?: string | null;
}

export interface UpdateDownloadProgress {
  phase: "downloading" | "done" | "error";
  downloadedBytes: number;
  totalBytes: number;
  pct: number;
  savedPath?: string | null;
  message?: string | null;
}

export function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 B";
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} B`;
}

export function formatTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${Math.round(n / 1_000)}k`;
  return `${n}`;
}

export function formatCost(usd: number, currency: "USD" | "CNY", rate: number): string {
  if (currency === "CNY") {
    return `¥${(usd * rate).toFixed(2)}`;
  }
  return `$${usd.toFixed(2)}`;
}

export function providerLabel(p: ProviderKind | HostCliKind): string {
  switch (p) {
    case "claude":
      return "Claude";
    case "codex":
      return "Codex";
    case "antigravity":
      return "Antigravity";
    case "deepseek":
      return "DeepSeek";
  }
}

export function shortModel(model: string): string {
  return model
    .replace(/^claude-/i, "")
    .replace(/^deepseek-/i, "DS-")
    .replace(/-202\d{5}$/, "")
    .slice(0, 16);
}
