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
