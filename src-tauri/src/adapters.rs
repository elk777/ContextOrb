use crate::live::{detect_live_processes, normalize_cwd_key, LiveProcessInfo};
use crate::model_config::{fmt_k, LocalModelRegistry};
use crate::models::{
    AppSettings, DailySummary, HostCliKind, MonitorPayload, ProviderKind, SessionSnapshot,
    TokenBreakdown, WatermarkState,
};
use crate::pricing::{calculate_cost_usd, lookup_pricing};
use chrono::{DateTime, Local, Utc};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

#[derive(Clone)]
struct CachedFile {
    mtime: i64,
    len: u64,
    perf_budget: u64,
    snapshot: Option<SessionSnapshot>,
}

static PARSE_CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedFile>>> = OnceLock::new();

fn file_sig(path: &Path) -> (i64, u64) {
    let Ok(meta) = fs::metadata(path) else {
        return (0, 0);
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    (mtime, meta.len())
}

fn cached_parse(
    path: &Path,
    mtime: i64,
    perf_budget: u64,
    parser: impl FnOnce() -> Option<SessionSnapshot>,
) -> Option<SessionSnapshot> {
    let (_, len) = file_sig(path);
    let cache = PARSE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(entry) = guard.get(path) {
            if entry.mtime == mtime && entry.len == len && entry.perf_budget == perf_budget {
                return entry.snapshot.clone();
            }
        }
    }
    let mut parsed = parser();
    if let Some(ref mut snap) = parsed {
        if snap.log_path.is_none() {
            snap.log_path = Some(path.to_string_lossy().to_string());
        }
    }
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 256 {
            guard.clear();
        }
        guard.insert(
            path.to_path_buf(),
            CachedFile {
                mtime,
                len,
                perf_budget,
                snapshot: parsed.clone(),
            },
        );
    }
    parsed
}

const MAX_SCAN_AGE_SECS: i64 = 48 * 3600;
const RECENT_WRITE_LIVE_SECS: i64 = 180; // 3 min fallback for active writes
const MAX_FILES_PER_PROVIDER: usize = 24;

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn file_mtime_secs(path: &Path) -> i64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn project_name_from_cwd(cwd: &str) -> String {
    let trimmed = cwd.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return "workspace".into();
    }
    Path::new(trimmed)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(trimmed)
        .to_string()
}

fn decode_claude_project_dir(dir_name: &str) -> String {
    let parts: Vec<&str> = dir_name.split('-').filter(|s| !s.is_empty()).collect();
    if parts.len() >= 2 {
        format!("{}-{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        dir_name.to_string()
    }
}

fn classify_provider(model: &str, default_provider: ProviderKind) -> ProviderKind {
    if model.to_lowercase().contains("deepseek") {
        ProviderKind::DeepSeek
    } else {
        default_provider
    }
}

fn read_lines_maybe_zst(path: &Path) -> Option<Vec<String>> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if ext == "zst" {
        let file = File::open(path).ok()?;
        let mut decoder = zstd::stream::read::Decoder::new(file).ok()?;
        let mut content = String::new();
        decoder.read_to_string(&mut content).ok()?;
        Some(content.lines().map(|l| l.to_string()).collect())
    } else {
        let file = File::open(path).ok()?;
        let reader = BufReader::new(file);
        Some(reader.lines().map_while(Result::ok).collect())
    }
}

fn collect_recent_files(
    root: &Path,
    extra_live_files: &HashSet<PathBuf>,
    predicate: impl Fn(&Path) -> bool,
) -> Vec<(PathBuf, i64)> {
    if !root.exists() {
        return Vec::new();
    }
    let cutoff = now_ts() - MAX_SCAN_AGE_SECS;
    let mut files: Vec<(PathBuf, i64)> = WalkDir::new(root)
        .max_depth(6)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && predicate(e.path()))
        .map(|e| {
            let p = e.into_path();
            let mt = file_mtime_secs(&p);
            (p, mt)
        })
        .filter(|(p, mt)| *mt >= cutoff || extra_live_files.contains(p))
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1));
    files.truncate(MAX_FILES_PER_PROVIDER);
    files
}

#[allow(clippy::too_many_arguments)]
fn build_snapshot(
    id: String,
    host_cli: HostCliKind,
    default_provider: ProviderKind,
    model: String,
    cwd: String,
    project_name: String,
    context_tokens: u64,
    hard_window_override: Option<u64>,
    usage: TokenBreakdown,
    updated_at: i64,
    last_compacted_at: Option<i64>,
    is_live: bool,
    settings: &AppSettings,
) -> SessionSnapshot {
    let provider = classify_provider(&model, default_provider);
    let pricing = lookup_pricing(&model, provider);
    let hard_window = hard_window_override.unwrap_or(pricing.hard_window).max(1);
    let perf_budget = settings.perf_budget_default.min(hard_window).max(1);
    let perf_ratio = (context_tokens as f32 / perf_budget as f32).clamp(0.0, 1.5);
    let hard_ratio = (context_tokens as f32 / hard_window as f32).clamp(0.0, 1.0);
    let session_cost_usd = calculate_cost_usd(&usage, &model, provider);

    SessionSnapshot {
        id,
        provider,
        host_cli,
        model,
        project_name,
        cwd,
        context_tokens,
        hard_window_limit: hard_window,
        perf_budget,
        perf_ratio,
        hard_ratio,
        watermark_state: WatermarkState::from_ratio(perf_ratio),
        usage,
        session_cost_usd,
        updated_at,
        last_compacted_at,
        is_live,
        is_busy: false,
        host_app_pid: None,
        host_app_name: None,
        context_source: None,
        log_path: None,
    }
}

pub fn apply_dynamic_budget(
    s: &mut SessionSnapshot,
    registry: &LocalModelRegistry,
    settings: &AppSettings,
) {
    let pricing = lookup_pricing(&s.model, s.provider);
    let cli_key = format!("{:?}", s.host_cli).to_lowercase();
    let log_override = if s.hard_window_limit != pricing.hard_window && s.hard_window_limit >= 32_000
    {
        Some(s.hard_window_limit)
    } else {
        None
    };

    let resolved = registry.resolve(&s.model, &cli_key, log_override, pricing.hard_window);
    let hard_window = resolved.hard_window.max(32_000);

    let (perf_budget, source_label) = match settings.budget_mode.as_str() {
        "cost_saver" => {
            let sixty_pct = (hard_window * 60 / 100).max(32_000);
            if sixty_pct > 200_000 {
                (200_000, format!("{} · 200k 省钱线", resolved.source_label))
            } else {
                (sixty_pct, resolved.source_label)
            }
        }
        "custom" => {
            let custom = settings.perf_budget_default.min(hard_window).max(32_000);
            (custom, format!("手动 {}", fmt_k(custom)))
        }
        _ => {
            // "balanced" (default): 40% Yellow / 60% Red Smart-Zone model
            let sixty_pct = (hard_window * 60 / 100).max(32_000);
            (sixty_pct, resolved.source_label)
        }
    };

    s.hard_window_limit = hard_window;
    s.perf_budget = perf_budget;
    s.perf_ratio = (s.context_tokens as f32 / perf_budget as f32).clamp(0.0, 1.5);
    s.hard_ratio = (s.context_tokens as f32 / hard_window as f32).clamp(0.0, 1.0);
    s.watermark_state = WatermarkState::from_ratio(s.perf_ratio);
    s.context_source = Some(source_label);
}

pub fn parse_claude_lines(
    lines: &[String],
    file_stem: &str,
    parent_dir_name: &str,
    mtime: i64,
    is_live: bool,
    settings: &AppSettings,
) -> Option<SessionSnapshot> {
    let mut model = String::new();
    let mut cwd = String::new();
    let mut total_usage = TokenBreakdown::default();
    let mut latest_context: u64 = 0;
    let mut last_compacted_at: Option<i64> = None;
    let mut in_flight_turn = false;

    for line in lines {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(c) = v.get("cwd").and_then(|x| x.as_str()) {
            if !c.is_empty() {
                cwd = c.to_string();
            }
        }
        let line_type = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
        if line_type == "user" {
            in_flight_turn = true;
        }
        if line_type == "system" {
            if let Some(sub) = v.get("subtype").and_then(|x| x.as_str()) {
                if sub.contains("compact") {
                    last_compacted_at = Some(mtime);
                    in_flight_turn = false;
                }
            }
        }
        if line_type == "assistant" {
            if let Some(msg) = v.get("message") {
                match msg.get("stop_reason").and_then(|x| x.as_str()) {
                    Some("end_turn") | Some("stop_sequence") | Some("max_tokens") => {
                        in_flight_turn = false;
                    }
                    Some("tool_use") | None => {
                        in_flight_turn = true;
                    }
                    _ => {}
                }
                let m = msg.get("model").and_then(|x| x.as_str()).unwrap_or("");
                if m.is_empty() || m == "<synthetic>" {
                    continue;
                }
                model = m.to_string();
                if let Some(u) = msg.get("usage") {
                    let inp = u.get("input_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
                    let out = u.get("output_tokens").and_then(|x| x.as_u64()).unwrap_or(0);
                    let cr = u
                        .get("cache_read_input_tokens")
                        .and_then(|x| x.as_u64())
                        .unwrap_or(0);
                    let cw = u
                        .get("cache_creation_input_tokens")
                        .and_then(|x| x.as_u64())
                        .unwrap_or(0);
                    total_usage.input += inp;
                    total_usage.output += out;
                    total_usage.cache_read += cr;
                    total_usage.cache_write += cw;
                    let ctx = inp + cr + cw + out;
                    if ctx > 0 {
                        latest_context = ctx;
                    }
                }
            }
        }
    }

    if model.is_empty() && latest_context == 0 {
        return None;
    }
    if model.is_empty() {
        model = "claude-sonnet-4-6".into();
    }
    let project_name = if !cwd.is_empty() {
        project_name_from_cwd(&cwd)
    } else {
        decode_claude_project_dir(parent_dir_name)
    };

    let mut snap = build_snapshot(
        format!("claude:{file_stem}"),
        HostCliKind::Claude,
        ProviderKind::Claude,
        model,
        cwd,
        project_name,
        latest_context,
        None,
        total_usage,
        mtime,
        last_compacted_at,
        is_live,
        settings,
    );
    snap.is_busy = in_flight_turn;
    Some(snap)
}

pub fn parse_codex_lines(
    lines: &[String],
    file_stem: &str,
    mtime: i64,
    is_live: bool,
    settings: &AppSettings,
) -> Option<SessionSnapshot> {
    let mut model = String::new();
    let mut cwd = String::new();
    let mut session_id = file_stem.to_string();
    let mut latest_context: u64 = 0;
    let mut hard_window: Option<u64> = None;
    let mut total_usage = TokenBreakdown::default();
    let mut last_compacted_at: Option<i64> = None;
    let mut in_flight_task = false;

    for line in lines {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let t = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
        let payload = v.get("payload");
        match t {
            "session_meta" => {
                if let Some(p) = payload {
                    // Skip Codex subagent threads (e.g. trellis-implement / trellis-check)
                    // so they never duplicate or shadow the parent conversation
                    if p.get("source")
                        .and_then(|s| s.get("subagent"))
                        .is_some()
                    {
                        return None;
                    }
                    if let Some(c) = p.get("cwd").and_then(|x| x.as_str()) {
                        cwd = c.to_string();
                    }
                    if let Some(sid) = p.get("session_id").and_then(|x| x.as_str()) {
                        session_id = sid.to_string();
                    }
                }
            }
            "turn_context" => {
                if let Some(m) = payload
                    .and_then(|p| p.get("model"))
                    .and_then(|x| x.as_str())
                {
                    if !m.is_empty() {
                        model = m.to_string();
                    }
                }
            }
            "compacted" => {
                last_compacted_at = Some(mtime);
                in_flight_task = false;
            }
            "event_msg" => {
                if let Some(p) = payload {
                    let pt = p.get("type").and_then(|x| x.as_str()).unwrap_or("");
                    match pt {
                        "task_started" => {
                            in_flight_task = true;
                        }
                        "task_complete" | "turn_aborted" => {
                            in_flight_task = false;
                        }
                        _ => {}
                    }
                    if pt == "token_count" {
                        if let Some(info) = p.get("info") {
                            if let Some(win) =
                                info.get("model_context_window").and_then(|x| x.as_u64())
                            {
                                hard_window = Some(win);
                            }
                            if let Some(last) = info.get("last_token_usage") {
                                let tot = last
                                    .get("total_tokens")
                                    .and_then(|x| x.as_u64())
                                    .unwrap_or(0);
                                if tot > 0 {
                                    latest_context = tot;
                                }
                            }
                            if let Some(tot) = info.get("total_token_usage") {
                                // OpenAI/Codex input_tokens already includes cached_input_tokens;
                                // store uncached input separately so cache_read isn't double-billed.
                                let raw_in = tot
                                    .get("input_tokens")
                                    .and_then(|x| x.as_u64())
                                    .unwrap_or(0);
                                let cached = tot
                                    .get("cached_input_tokens")
                                    .and_then(|x| x.as_u64())
                                    .unwrap_or(0);
                                total_usage.input = raw_in.saturating_sub(cached);
                                total_usage.cache_read = cached;
                                total_usage.output = tot
                                    .get("output_tokens")
                                    .and_then(|x| x.as_u64())
                                    .unwrap_or(0);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if latest_context == 0 && total_usage.input == 0 {
        return None;
    }
    if model.is_empty() {
        model = "gpt-5.3-codex".into();
    }
    let project_name = project_name_from_cwd(&cwd);
    let mut snap = build_snapshot(
        format!("codex:{session_id}"),
        HostCliKind::Codex,
        ProviderKind::Codex,
        model,
        cwd,
        project_name,
        latest_context,
        hard_window,
        total_usage,
        mtime,
        last_compacted_at,
        is_live,
        settings,
    );
    snap.is_busy = in_flight_task;
    Some(snap)
}

fn read_antigravity_byom_model() -> Option<String> {
    let home = dirs::home_dir()?;
    let candidates = [
        home.join(".gemini/antigravity-cli/magpie-settings.json"),
        home.join(".gemini/antigravity/magpie-settings.json"),
    ];
    for path in candidates {
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        if let Some(m) = v.get("model").and_then(|x| x.as_str()) {
            let tail = m.rsplit('/').next().unwrap_or(m).trim();
            let base = tail.split(':').next().unwrap_or(tail).trim();
            if !base.is_empty() {
                return Some(base.to_string());
            }
        }
    }
    None
}

fn normalize_antigravity_model(raw: &str, byom_model: Option<&str>) -> Option<String> {
    let cleaned = raw.trim().trim_matches('`').trim();
    if cleaned.len() < 3 || cleaned.len() > 64 {
        return None;
    }
    if cleaned.chars().any(|c| {
        matches!(
            c,
            '"' | '\'' | '{' | '}' | '(' | ')' | '[' | ']' | ';' | ':' | '\n' | '\r' | '<' | '>' | '\\'
        )
    }) {
        return None;
    }
    let upper = cleaned.to_uppercase();
    if upper.starts_with("MODEL_") {
        if upper.contains("BYOM") || upper.contains("INTERNAL") {
            if let Some(bm) = byom_model {
                return Some(bm.to_string());
            }
            if upper.contains("GEMINI") {
                return Some("gemini-byom".into());
            }
        }
        let stripped = upper
            .trim_start_matches("MODEL_")
            .trim_start_matches("GOOGLE_")
            .trim_start_matches("ANTHROPIC_")
            .trim_start_matches("OPENAI_");
        let pretty = stripped.to_lowercase().replace('_', "-");
        if pretty.len() >= 3 {
            return Some(pretty);
        }
        return None;
    }
    Some(cleaned.to_string())
}

fn parse_antigravity_lines(
    lines: &[String],
    conv_id: &str,
    live_cwd: Option<&String>,
    byom_model: Option<&str>,
    mtime: i64,
    is_live: bool,
    settings: &AppSettings,
) -> Option<SessionSnapshot> {
    let mut model = byom_model
        .map(|s| s.to_string())
        .unwrap_or_else(|| String::from("gemini-2.5-pro"));
    let mut total_chars: u64 = 0;
    let mut latest_context: u64 = 0;
    let mut total_usage = TokenBreakdown::default();
    let mut last_compacted_at: Option<i64> = None;
    let mut inferred_cwd = String::new();

    for line in lines {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if inferred_cwd.is_empty() {
            if let Some(c) = v
                .get("cwd")
                .or_else(|| v.get("workspace"))
                .or_else(|| v.get("workingDirectory"))
                .and_then(|x| x.as_str())
            {
                if !c.trim().is_empty() {
                    inferred_cwd = c.trim().to_string();
                }
            }
        }
        let t = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
        if t == "CHECKPOINT" {
            last_compacted_at = Some(mtime);
        }
        if let Some(m_raw) = v.get("model").and_then(|x| x.as_str()) {
            if let Some(norm) = normalize_antigravity_model(m_raw, byom_model) {
                model = norm;
            }
        }
        if let Some(content) = v.get("content").and_then(|x| x.as_str()) {
            total_chars += content.len() as u64;
            if inferred_cwd.is_empty() {
                if let Some(idx) = content.find("Command Working Directory:") {
                    let rest = &content[idx + "Command Working Directory:".len()..];
                    if let Some(first_line) = rest.lines().next() {
                        let cand = first_line.trim();
                        if cand.len() >= 3 && (cand.starts_with('/') || cand.contains(":\\") || cand.contains(":/")) {
                            inferred_cwd = cand.to_string();
                        }
                    }
                }
            }
            // Only parse "Model Selection" notices from system/checkpoint events, never arbitrary tool/code output
            if matches!(t, "SYSTEM" | "CHECKPOINT" | "system" | "checkpoint" | "") {
                if let Some(idx) = content.find("Model Selection` from") {
                    let slice = &content[idx..];
                    if let Some(to_idx) = slice.find(" to ") {
                        let rest = &slice[to_idx + 4..];
                        if let Some(end) = rest.find('.') {
                            if let Some(norm) = normalize_antigravity_model(&rest[..end], byom_model) {
                                model = norm;
                            }
                        }
                    }
                }
            }
        }
        let usage_obj = v.get("usage").or_else(|| v.get("token_usage")).unwrap_or(&v);
        let inp = usage_obj
            .get("input_tokens")
            .or_else(|| usage_obj.get("prompt_tokens"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let out = usage_obj
            .get("output_tokens")
            .or_else(|| usage_obj.get("completion_tokens"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let cr = usage_obj
            .get("cache_read_tokens")
            .or_else(|| usage_obj.get("cached_tokens"))
            .or_else(|| usage_obj.get("cache_read_input_tokens"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        if inp + out + cr > 0 {
            total_usage.input += inp;
            total_usage.output += out;
            total_usage.cache_read += cr;
            latest_context = inp + cr + out;
        }
    }

    if latest_context == 0 && total_chars > 0 {
        latest_context = total_chars / 4;
        total_usage.input = (latest_context as f64 * 0.78) as u64;
        total_usage.output = (latest_context as f64 * 0.22) as u64;
    }
    if latest_context == 0 {
        return None;
    }

    let short_id: String = conv_id.chars().take(8).collect();
    let cwd = live_cwd
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or(inferred_cwd);
    let project_name = if !cwd.is_empty() {
        project_name_from_cwd(&cwd)
    } else {
        format!("agy-{short_id}")
    };

    Some(build_snapshot(
        format!("antigravity:{conv_id}"),
        HostCliKind::Antigravity,
        ProviderKind::Antigravity,
        model,
        cwd,
        project_name,
        latest_context,
        None,
        total_usage,
        mtime,
        last_compacted_at,
        is_live,
        settings,
    ))
}

fn is_recently_written(mtime: i64, now: i64) -> bool {
    now.saturating_sub(mtime) <= RECENT_WRITE_LIVE_SECS
}

fn scan_claude(settings: &AppSettings, live: &LiveProcessInfo, now: i64) -> Vec<SessionSnapshot> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let root = home.join(".claude").join("projects");
    let files = collect_recent_files(&root, &live.live_files, |p| {
        p.extension().and_then(|e| e.to_str()) == Some("jsonl")
            && !p.to_string_lossy().to_lowercase().contains("subagents")
    });
    let live_ids = live.live_session_ids.get("claude");
    let live_cwds = live.live_cwds.get("claude");
    let mut matched_live_cwds: HashMap<String, usize> = HashMap::new();

    files
        .into_iter()
        .filter_map(|(path, mt)| {
            let stem = path.file_stem()?.to_str()?.to_string();
            let parent = path
                .parent()?
                .file_name()?
                .to_str()
                .unwrap_or("claude")
                .to_string();
            let mut snap = cached_parse(&path, mt, settings.perf_budget_default, || {
                let lines = read_lines_maybe_zst(&path)?;
                parse_claude_lines(&lines, &stem, &parent, mt, false, settings)
            })?;

            let norm_cwd = normalize_cwd_key(&snap.cwd);
            let allowed_for_cwd = live
                .live_cwd_counts
                .get(&("claude".to_string(), norm_cwd.clone()))
                .copied()
                .unwrap_or(1);
            let used_for_cwd = matched_live_cwds.get(&norm_cwd).copied().unwrap_or(0);

            let exact_resume = live_ids.is_some_and(|ids| ids.contains(&stem));
            let cwd_match = !norm_cwd.is_empty()
                && live_cwds.is_some_and(|cwds| cwds.contains(&norm_cwd))
                && used_for_cwd < allowed_for_cwd;

            if exact_resume || cwd_match || (!live.detection_available && is_recently_written(mt, now))
            {
                snap.is_live = true;
                if !norm_cwd.is_empty() {
                    *matched_live_cwds.entry(norm_cwd).or_insert(0) += 1;
                }
            }
            Some(snap)
        })
        .collect()
}

fn scan_codex(settings: &AppSettings, live: &LiveProcessInfo, now: i64) -> Vec<SessionSnapshot> {
    let root = std::env::var("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            dirs::home_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".codex")
        })
        .join("sessions");
    let files = collect_recent_files(&root, &live.live_files, |p| {
        let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        name.starts_with("rollout-") && (name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"))
    });
    let live_cwds = live.live_cwds.get("codex");
    let mut matched_live_cwds: HashMap<String, usize> = HashMap::new();

    files
        .into_iter()
        .filter_map(|(path, mt)| {
            let stem = path.file_stem()?.to_str()?.to_string();
            let mut snap = cached_parse(&path, mt, settings.perf_budget_default, || {
                let lines = read_lines_maybe_zst(&path)?;
                parse_codex_lines(&lines, &stem, mt, false, settings)
            })?;

            let norm_cwd = normalize_cwd_key(&snap.cwd);
            let allowed_for_cwd = live
                .live_cwd_counts
                .get(&("codex".to_string(), norm_cwd.clone()))
                .copied()
                .unwrap_or(1);
            let used_for_cwd = matched_live_cwds.get(&norm_cwd).copied().unwrap_or(0);

            let open_fd = live.live_files.contains(&path);
            let cwd_match = !norm_cwd.is_empty()
                && live_cwds.is_some_and(|cwds| cwds.contains(&norm_cwd))
                && used_for_cwd < allowed_for_cwd;

            if open_fd || cwd_match || is_recently_written(mt, now) {
                snap.is_live = true;
                if !norm_cwd.is_empty() {
                    *matched_live_cwds.entry(norm_cwd).or_insert(0) += 1;
                }
            }
            Some(snap)
        })
        .collect()
}

fn scan_antigravity(
    settings: &AppSettings,
    live: &LiveProcessInfo,
    now: i64,
) -> Vec<SessionSnapshot> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let roots = [
        home.join(".gemini").join("antigravity").join("brain"),
        home.join(".gemini").join("antigravity-cli").join("brain"),
    ];
    let live_ids = live.live_session_ids.get("antigravity");
    let live_cwds = live.live_cwds.get("antigravity");
    let byom_model = read_antigravity_byom_model();
    let mut matched_live_cwds: HashMap<String, usize> = HashMap::new();
    let mut results = Vec::new();

    for root in roots {
        let files = collect_recent_files(&root, &live.live_files, |p| {
            p.file_name().and_then(|s| s.to_str()) == Some("transcript.jsonl")
        });
        for (path, mt) in files {
            let Some(conv_id) = path
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.parent())
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
            else {
                continue;
            };
            let live_cwd = live.agy_conv_cwds.get(&conv_id);
            let parsed = cached_parse(&path, mt, settings.perf_budget_default, || {
                let lines = read_lines_maybe_zst(&path)?;
                parse_antigravity_lines(
                    &lines,
                    &conv_id,
                    None,
                    byom_model.as_deref(),
                    mt,
                    false,
                    settings,
                )
            });
            if let Some(mut snap) = parsed {
                if let Some(cwd) = live_cwd {
                    snap.cwd = cwd.clone();
                    snap.project_name = project_name_from_cwd(cwd);
                }
                let norm_cwd = normalize_cwd_key(&snap.cwd);
                let allowed_for_cwd = live
                    .live_cwd_counts
                    .get(&("antigravity".to_string(), norm_cwd.clone()))
                    .copied()
                    .unwrap_or(1);
                let used_for_cwd = matched_live_cwds.get(&norm_cwd).copied().unwrap_or(0);
                let cwd_match = !norm_cwd.is_empty()
                    && live_cwds.is_some_and(|cwds| cwds.contains(&norm_cwd))
                    && used_for_cwd < allowed_for_cwd;

                snap.is_live = live_ids.is_some_and(|ids| ids.contains(&conv_id))
                    || cwd_match
                    || is_recently_written(mt, now);
                if snap.is_live && !norm_cwd.is_empty() {
                    *matched_live_cwds.entry(norm_cwd).or_insert(0) += 1;
                }
                results.push(snap);
            }
        }
    }
    results
}

fn scan_standalone_deepseek(
    settings: &AppSettings,
    live: &LiveProcessInfo,
    now: i64,
) -> Vec<SessionSnapshot> {
    let root = if let Some(custom) = &settings.deepseek_log_dir {
        PathBuf::from(custom)
    } else if let Some(home) = dirs::home_dir() {
        home.join(".deepseek").join("sessions")
    } else {
        return Vec::new();
    };
    let files = collect_recent_files(&root, &live.live_files, |p| {
        p.extension().and_then(|e| e.to_str()) == Some("jsonl")
    });
    let live_cwds = live.live_cwds.get("deepseek");

    files
        .into_iter()
        .filter_map(|(path, mt)| {
            let lines = read_lines_maybe_zst(&path)?;
            let stem = path.file_stem()?.to_str()?;
            let mut snap = parse_codex_lines(&lines, stem, mt, false, settings)
                .or_else(|| parse_claude_lines(&lines, stem, "deepseek", mt, false, settings))?;
            snap.host_cli = HostCliKind::DeepSeek;
            snap.provider = ProviderKind::DeepSeek;
            snap.id = format!("deepseek:{stem}");
            let norm_cwd = normalize_cwd_key(&snap.cwd);
            snap.is_live = live.live_files.contains(&path)
                || (!norm_cwd.is_empty()
                    && live_cwds.is_some_and(|cwds| cwds.contains(&norm_cwd)))
                || is_recently_written(mt, now);
            Some(snap)
        })
        .collect()
}

pub fn collect_all_sessions(settings: &AppSettings) -> MonitorPayload {
    let now = now_ts();
    let live = detect_live_processes();
    let registry = LocalModelRegistry::load();

    let mut all_sessions = Vec::new();
    all_sessions.extend(scan_claude(settings, &live, now));
    all_sessions.extend(scan_codex(settings, &live, now));
    all_sessions.extend(scan_antigravity(settings, &live, now));
    all_sessions.extend(scan_standalone_deepseek(settings, &live, now));

    all_sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));

    // Process-count quota promotion (especially critical on Windows where open-handle lsof is unavailable
    // or a process PEB CWD cannot be read): if OS sees N live processes of a CLI, ensure at least N
    // recent sessions (updated within 12h) for that CLI are marked live.
    if !live.active_cli_counts.is_empty() {
        let mut live_by_cli: HashMap<String, usize> = HashMap::new();
        for s in &all_sessions {
            if s.is_live {
                let k = format!("{:?}", s.host_cli).to_lowercase();
                *live_by_cli.entry(k).or_insert(0) += 1;
            }
        }
        for s in &mut all_sessions {
            if s.is_live || now.saturating_sub(s.updated_at) > 12 * 3600 {
                continue;
            }
            let k = format!("{:?}", s.host_cli).to_lowercase();
            let target = live.active_cli_counts.get(&k).copied().unwrap_or(0);
            let cur = live_by_cli.get(&k).copied().unwrap_or(0);
            if cur < target {
                s.is_live = true;
                *live_by_cli.entry(k).or_insert(0) += 1;
            }
        }
    }

    // DailySummary always counts ALL sessions updated today (even closed terminals)
    let today_local = Local::now().date_naive();
    let mut daily = DailySummary::default();
    let mut total_in_cr_cw: u64 = 0;
    let mut total_cr: u64 = 0;

    for s in &all_sessions {
        let dt_utc = DateTime::<Utc>::from_timestamp(s.updated_at, 0).unwrap_or_else(Utc::now);
        if dt_utc.with_timezone(&Local).date_naive() == today_local {
            daily.total_cost_usd += s.session_cost_usd;
            let key = format!("{:?}", s.provider).to_lowercase();
            *daily.by_provider_usd.entry(key).or_insert(0.0) += s.session_cost_usd;
            daily.total_tokens +=
                s.usage.input + s.usage.output + s.usage.cache_read + s.usage.cache_write;
            total_in_cr_cw += s.usage.input + s.usage.cache_read + s.usage.cache_write;
            total_cr += s.usage.cache_read;
        }
    }
    daily.cache_hit_ratio = if total_in_cr_cw == 0 {
        0.0
    } else {
        total_cr as f32 / total_in_cr_cw as f32
    };

    // Filter displayed sessions:
    // - only_active_sessions == true (default): ONLY live running/actively developing projects
    // - only_active_sessions == false: all live sessions + today's historical sessions
    let mut visible: Vec<SessionSnapshot> = if settings.only_active_sessions {
        all_sessions.into_iter().filter(|s| s.is_live).collect()
    } else {
        all_sessions
            .into_iter()
            .filter(|s| {
                if s.is_live {
                    return true;
                }
                let dt_utc =
                    DateTime::<Utc>::from_timestamp(s.updated_at, 0).unwrap_or_else(Utc::now);
                dt_utc.with_timezone(&Local).date_naive() == today_local
            })
            .collect()
    };

    // Keep live sessions prioritized on top, then by most recently updated
    visible.sort_by(|a, b| b.is_live.cmp(&a.is_live).then(b.updated_at.cmp(&a.updated_at)));

    // Deduplicate multiple log files belonging to the same (project, host_cli),
    // while preserving up to K concurrent live tabs opened in the same project directory.
    let mut seen_counts = HashMap::<String, usize>::new();
    visible.retain(|s| {
        let cli_key = format!("{:?}", s.host_cli).to_lowercase();
        let proj_key = if !s.cwd.is_empty() {
            normalize_cwd_key(&s.cwd)
        } else {
            s.project_name.to_lowercase()
        };
        let key = format!("{}::{}", proj_key, cli_key);
        let allowed = if s.is_live && !s.cwd.is_empty() {
            live.live_cwd_counts
                .get(&(cli_key, proj_key))
                .copied()
                .unwrap_or(1)
                .max(1)
        } else {
            1
        };
        let count = seen_counts.entry(key).or_insert(0);
        if *count < allowed {
            *count += 1;
            true
        } else {
            false
        }
    });

    visible.truncate(20);

    // Attach resolved host GUI app (pid + name) & dynamic per-model context budget
    for s in &mut visible {
        apply_dynamic_budget(s, &registry, settings);
        let cli_key = format!("{:?}", s.host_cli).to_lowercase();
        let raw_id = s
            .id
            .split_once(':')
            .map(|(_, rest)| rest)
            .unwrap_or(s.id.as_str());
        let cwd_key = normalize_cwd_key(&s.cwd);

        let host = live
            .session_host_apps
            .get(raw_id)
            .or_else(|| {
                if !cwd_key.is_empty() {
                    live.cwd_host_apps.get(&(cli_key.clone(), cwd_key))
                } else {
                    None
                }
            })
            .or_else(|| {
                if s.is_live {
                    live.cli_host_apps.get(&cli_key)
                } else {
                    None
                }
            });

        if let Some(app) = host {
            s.host_app_pid = Some(app.pid);
            s.host_app_name = Some(app.name.clone());
        }
        // Only treat a session as actively busy if it's live and recently written (<= 180s),
        // preventing stale "busy" lock if a CLI crashed mid-turn without writing task_complete.
        s.is_busy = s.is_busy && s.is_live && now.saturating_sub(s.updated_at) <= 180;
    }

    let alert_count = visible
        .iter()
        .filter(|s| s.watermark_state == WatermarkState::Dizzy)
        .count();

    MonitorPayload {
        sessions: visible,
        daily,
        alert_count,
        generated_at: now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_codex_deepseek_protocol_routing() {
        let lines = vec![
            r#"{"type":"session_meta","payload":{"session_id":"s1","cwd":"/Users/dev/project-web"}}"#.to_string(),
            r#"{"type":"turn_context","payload":{"model":"deepseek-chat"}}"#.to_string(),
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"model_context_window":128000,"last_token_usage":{"total_tokens":96000},"total_token_usage":{"input_tokens":80000,"cached_input_tokens":10000,"output_tokens":6000}}}}"#.to_string(),
        ];
        let settings = AppSettings::default();
        let snap = parse_codex_lines(&lines, "rollout-1", 1_700_000_000, true, &settings).unwrap();
        assert_eq!(snap.provider, ProviderKind::DeepSeek);
        assert_eq!(snap.host_cli, HostCliKind::Codex);
        assert_eq!(snap.project_name, "project-web");
        assert_eq!(snap.context_tokens, 96_000);
        assert_eq!(snap.usage.input, 70_000);
        assert_eq!(snap.usage.cache_read, 10_000);
        assert_eq!(snap.watermark_state, WatermarkState::Sleepy);
        assert!(snap.is_live);
        assert!(!snap.is_busy);
    }

    #[test]
    fn detects_codex_in_flight_task_busy_state() {
        let settings = AppSettings::default();
        let busy_lines = vec![
            r#"{"type":"session_meta","payload":{"session_id":"s2","cwd":"/Users/dev/app"}}"#.to_string(),
            r#"{"type":"turn_context","payload":{"model":"gpt-6.3-astra"}}"#.to_string(),
            r#"{"type":"event_msg","payload":{"type":"task_started"}}"#.to_string(),
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"model_context_window":272000,"last_token_usage":{"total_tokens":120000},"total_token_usage":{"input_tokens":100000,"cached_input_tokens":0,"output_tokens":20000}}}}"#.to_string(),
        ];
        let snap_busy = parse_codex_lines(&busy_lines, "rollout-2", 1_700_000_000, true, &settings).unwrap();
        assert!(snap_busy.is_busy);

        let mut done_lines = busy_lines;
        done_lines.push(r#"{"type":"event_msg","payload":{"type":"task_complete"}}"#.to_string());
        let snap_done = parse_codex_lines(&done_lines, "rollout-2", 1_700_000_010, true, &settings).unwrap();
        assert!(!snap_done.is_busy);
    }

    #[test]
    fn detects_claude_in_flight_turn_busy_state() {
        let settings = AppSettings::default();
        let busy_lines = vec![
            r#"{"type":"user","cwd":"/Users/dev/app","message":{"role":"user","content":"run tests"}}"#.to_string(),
            r#"{"type":"assistant","cwd":"/Users/dev/app","message":{"model":"claude-sonnet-4-6","stop_reason":"tool_use","usage":{"input_tokens":40000,"output_tokens":500,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}"#.to_string(),
        ];
        let snap_busy = parse_claude_lines(&busy_lines, "c1", "dev-app", 1_700_000_000, true, &settings).unwrap();
        assert!(snap_busy.is_busy);

        let mut done_lines = busy_lines;
        done_lines.push(
            r#"{"type":"assistant","cwd":"/Users/dev/app","message":{"model":"claude-sonnet-4-6","stop_reason":"end_turn","usage":{"input_tokens":45000,"output_tokens":600,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}"#.to_string(),
        );
        let snap_done = parse_claude_lines(&done_lines, "c1", "dev-app", 1_700_000_010, true, &settings).unwrap();
        assert!(!snap_done.is_busy);
    }

    #[test]
    fn parses_antigravity_top_level_tokens_and_ignores_code_snippets() {
        let settings = AppSettings::default();
        let lines = vec![
            r#"{"type":"tool_result","content":"489: if let Some(idx) = content.find(\"Model Selection` from\") { 491: if let Some(to_idx) = slice.find(\" to \") { 492: let rest = &slice[to_idx + 4..]; }"}"#.to_string(),
            r#"{"type":"assistant","model":"MODEL_GOOGLE_GEMINI_INTERNAL_BYOM","input_tokens":3333,"output_tokens":679,"cache_read_tokens":91592}"#.to_string(),
        ];
        let cwd = "/Users/dev/elk-monitor".to_string();
        let snap = parse_antigravity_lines(
            &lines,
            "conv-1234",
            Some(&cwd),
            Some("gemini-4-neon"),
            1_700_000_000,
            true,
            &settings,
        )
        .unwrap();
        assert_eq!(snap.model, "gemini-4-neon");
        assert_eq!(snap.context_tokens, 3333 + 679 + 91592);
        assert_eq!(snap.usage.cache_read, 91592);
    }
}
