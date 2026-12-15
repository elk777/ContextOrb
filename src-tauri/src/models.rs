use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Claude,
    Codex,
    Antigravity,
    DeepSeek,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HostCliKind {
    Claude,
    Codex,
    Antigravity,
    DeepSeek,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WatermarkState {
    Healthy,
    Sleepy,
    Dizzy,
}

impl WatermarkState {
    /// Aligned with the 40% / 60% Smart Zone -> Dumb Zone compaction model:
    /// When `perf_budget` is set to 60% of the real context window:
    /// - ratio < 0.67  => < 40% of hard window (Healthy / Smart Zone)
    /// - 0.67..0.98    => 40%–59% of hard window (Sleepy / Ideal Compact Window)
    /// - ratio >= 0.98 => >= 60% of hard window (Dizzy / High Drift & Cost Risk)
    pub fn from_ratio(ratio: f32) -> Self {
        if ratio < 0.67 {
            Self::Healthy
        } else if ratio < 0.98 {
            Self::Sleepy
        } else {
            Self::Dizzy
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenBreakdown {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSnapshot {
    pub id: String,
    pub provider: ProviderKind,
    pub host_cli: HostCliKind,
    pub model: String,
    pub project_name: String,
    pub cwd: String,
    pub context_tokens: u64,
    pub hard_window_limit: u64,
    pub perf_budget: u64,
    pub perf_ratio: f32,
    pub hard_ratio: f32,
    pub watermark_state: WatermarkState,
    pub usage: TokenBreakdown,
    pub session_cost_usd: f64,
    pub updated_at: i64,
    pub last_compacted_at: Option<i64>,
    pub is_live: bool,
    #[serde(default)]
    pub is_busy: bool,
    #[serde(default)]
    pub host_app_pid: Option<u32>,
    #[serde(default)]
    pub host_app_name: Option<String>,
    #[serde(default)]
    pub context_source: Option<String>,
    #[serde(default)]
    pub log_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailySummary {
    pub total_cost_usd: f64,
    pub by_provider_usd: HashMap<String, f64>,
    pub total_tokens: u64,
    pub cache_hit_ratio: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorPayload {
    pub sessions: Vec<SessionSnapshot>,
    pub daily: DailySummary,
    pub alert_count: usize,
    pub generated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub display_mode: String, // "single" | "multi"
    pub max_orbs: usize,
    #[serde(default = "default_only_active")]
    pub only_active_sessions: bool,
    pub currency: String, // "USD" | "CNY"
    pub usd_to_cny: f64,
    #[serde(default = "default_budget_mode")]
    pub budget_mode: String, // "balanced" | "cost_saver" | "custom"
    pub perf_budget_default: u64,
    pub active_skin_id: String,
    pub locked_session_id: Option<String>,
    pub wing_expanded: bool,
    #[serde(default = "default_theme")]
    pub theme: String, // "auto" | "dark" | "light"
    #[serde(default = "default_queued_compact_mode")]
    pub queued_compact_mode: String, // "auto" | "notify"
    pub deepseek_log_dir: Option<String>,
    pub compact_commands: HashMap<String, String>,
}

fn default_only_active() -> bool {
    true
}

fn default_theme() -> String {
    "auto".into()
}

fn default_budget_mode() -> String {
    "balanced".into()
}

fn default_queued_compact_mode() -> String {
    "auto".into()
}

impl Default for AppSettings {
    fn default() -> Self {
        let mut compact_commands = HashMap::new();
        compact_commands.insert("claude".into(), "/compact".into());
        compact_commands.insert("codex".into(), "/compact".into());
        compact_commands.insert("antigravity".into(), "/compact".into());
        compact_commands.insert("deepseek".into(), "/compact".into());
        Self {
            display_mode: "single".into(),
            max_orbs: 4,
            only_active_sessions: true,
            currency: "USD".into(),
            usd_to_cny: 7.25,
            budget_mode: "balanced".into(),
            perf_budget_default: 160_000,
            active_skin_id: "elk-official".into(),
            locked_session_id: None,
            wing_expanded: true,
            theme: "auto".into(),
            queued_compact_mode: "auto".into(),
            deepseek_log_dir: None,
            compact_commands,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinPack {
    pub id: String,
    pub name: String,
    pub mode: String, // "states" | "spritesheet"
    pub builtin: bool,
    pub healthy_src: Option<String>,
    pub sleepy_src: Option<String>,
    pub dizzy_src: Option<String>,
    pub spritesheet_src: Option<String>,
    pub grid_cols: Option<u32>,
    pub grid_rows: Option<u32>,
    pub fps: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactResult {
    pub ok: bool,
    pub method: String, // "auto_injected" | "clipboard_fallback"
    pub message: String,
    pub needs_permission: bool,
}
