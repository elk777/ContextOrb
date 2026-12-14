use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedContextWindow {
    pub hard_window: u64,
    pub auto_compact_limit: Option<u64>,
    pub source_label: String,
}

#[derive(Debug, Default, Clone)]
pub struct LocalModelRegistry {
    /// Lowercase model/alias name -> ResolvedContextWindow
    by_model: HashMap<String, ResolvedContextWindow>,
    /// Whether `~/.claude/settings.json` declares any 1M model for Claude Code
    claude_has_1m_default: bool,
}

impl LocalModelRegistry {
    /// Load dynamic context-window declarations from local CLI configs:
    /// - `~/.claude/settings.json` (Claude Code / cc-switch / Magpie `[1m]` mappings)
    /// - `~/.codex/config.toml` -> `model_catalog_json` (Codex / cc-switch catalog)
    pub fn load() -> Self {
        let mut reg = Self::default();
        let Some(home) = dirs::home_dir() else {
            return reg;
        };
        reg.load_claude_settings(&home.join(".claude").join("settings.json"));
        reg.load_codex_config(&home.join(".codex").join("config.toml"));
        reg
    }

    pub fn resolve(
        &self,
        model: &str,
        host_cli: &str,
        log_hard_window: Option<u64>,
        fallback_hard_window: u64,
    ) -> ResolvedContextWindow {
        let low = model.trim().to_lowercase();

        // 1. Direct `[1m]` suffix in model ID itself (e.g. `claude-opus-5[1m]`)
        if low.contains("[1m]") || low.ends_with("-1m") {
            return ResolvedContextWindow {
                hard_window: 1_000_000,
                auto_compact_limit: None,
                source_label: "1M 声明".into(),
            };
        }

        // 2. Exact match in local config registry (Codex catalog / Claude cc-switch / Magpie)
        if let Some(found) = self.by_model.get(&low) {
            return found.clone();
        }
        // Prefix/base match (strip `[1m]` or date suffix)
        let stripped = low.replace("[1m]", "");
        if let Some(found) = self.by_model.get(&stripped) {
            return found.clone();
        }

        // 3. Session log explicitly reported `model_context_window` (e.g. Codex JSONL)
        if let Some(hw) = log_hard_window {
            if hw >= 32_000 {
                return ResolvedContextWindow {
                    hard_window: hw,
                    auto_compact_limit: None,
                    source_label: format!("{} 日志", fmt_k(hw)),
                };
            }
        }

        // 4. Claude Code session where `~/.claude/settings.json` maps default models to 1M
        if host_cli == "claude" && self.claude_has_1m_default {
            return ResolvedContextWindow {
                hard_window: 1_000_000,
                auto_compact_limit: None,
                source_label: "1M 配置".into(),
            };
        }

        // 5. Model family standard window fallback
        ResolvedContextWindow {
            hard_window: fallback_hard_window.max(32_000),
            auto_compact_limit: None,
            source_label: format!("{} 标准", fmt_k(fallback_hard_window)),
        }
    }

    fn load_claude_settings(&mut self, path: &Path) {
        let Ok(content) = fs::read_to_string(path) else {
            return;
        };
        self.parse_claude_settings_json(&content);
    }

    pub fn parse_claude_settings_json(&mut self, content: &str) {
        let Ok(v) = serde_json::from_str::<Value>(content) else {
            return;
        };
        let Some(env) = v.get("env").and_then(|x| x.as_object()) else {
            return;
        };

        // Check role-grouped env vars written by Claude Code / cc-switch / Magpie:
        // ANTHROPIC_DEFAULT_{SONNET,OPUS,HAIKU,FABLE}_MODEL / _MODEL_NAME / _MODEL_DESCRIPTION
        for role in ["SONNET", "OPUS", "HAIKU", "FABLE"] {
            let model_key = format!("ANTHROPIC_DEFAULT_{role}_MODEL");
            let name_key = format!("ANTHROPIC_DEFAULT_{role}_MODEL_NAME");
            let desc_key = format!("ANTHROPIC_DEFAULT_{role}_MODEL_DESCRIPTION");

            let model_val = env.get(&model_key).and_then(|x| x.as_str()).unwrap_or("");
            let name_val = env.get(&name_key).and_then(|x| x.as_str()).unwrap_or("");
            let desc_val = env.get(&desc_key).and_then(|x| x.as_str()).unwrap_or("");

            let combined_low = format!("{model_val} {name_val} {desc_val}").to_lowercase();
            let is_1m = combined_low.contains("[1m]")
                || combined_low.contains("· 1m")
                || combined_low.contains(" 1m")
                || combined_low.ends_with("1m");

            if is_1m {
                self.claude_has_1m_default = true;
                let entry = ResolvedContextWindow {
                    hard_window: 1_000_000,
                    auto_compact_limit: None,
                    source_label: "1M 配置".into(),
                };
                if !model_val.is_empty() {
                    let clean = model_val.to_lowercase().replace("[1m]", "");
                    self.by_model.insert(model_val.to_lowercase(), entry.clone());
                    self.by_model.insert(clean, entry.clone());
                }
                if !name_val.is_empty() {
                    self.by_model.insert(name_val.to_lowercase(), entry);
                }
            }
        }
    }

    fn load_codex_config(&mut self, config_path: &Path) {
        let Ok(content) = fs::read_to_string(config_path) else {
            return;
        };
        let Some(catalog_path) = extract_toml_string_field(&content, "model_catalog_json") else {
            return;
        };
        let resolved_path = if catalog_path.starts_with("~/") {
            dirs::home_dir()
                .map(|h| h.join(&catalog_path[2..]))
                .unwrap_or_else(|| PathBuf::from(&catalog_path))
        } else {
            PathBuf::from(&catalog_path)
        };
        if let Ok(cat_json) = fs::read_to_string(&resolved_path) {
            self.parse_codex_catalog_json(&cat_json);
        }
    }

    pub fn parse_codex_catalog_json(&mut self, content: &str) {
        let Ok(v) = serde_json::from_str::<Value>(content) else {
            return;
        };
        let models = v
            .get("models")
            .and_then(|x| x.as_array())
            .or_else(|| v.as_array());
        let Some(arr) = models else {
            return;
        };
        for item in arr {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let ctx = obj
                .get("context_window")
                .or_else(|| obj.get("max_context_window"))
                .and_then(|x| x.as_u64())
                .unwrap_or(0);
            if ctx < 32_000 {
                continue;
            }
            let auto_compact = obj.get("auto_compact_token_limit").and_then(|x| x.as_u64());
            let entry = ResolvedContextWindow {
                hard_window: ctx,
                auto_compact_limit: auto_compact,
                source_label: format!("{} 配置", fmt_k(ctx)),
            };
            for key in ["slug", "display_name", "id", "name"] {
                if let Some(s) = obj.get(key).and_then(|x| x.as_str()) {
                    if !s.is_empty() {
                        self.by_model.insert(s.to_lowercase(), entry.clone());
                    }
                }
            }
        }
    }
}

fn extract_toml_string_field(content: &str, key: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.is_empty() {
            continue;
        }
        let Some((k, rest)) = trimmed.split_once('=') else {
            continue;
        };
        if k.trim() == key {
            let val = rest.trim();
            if let Some(inner) = val.strip_prefix('"').and_then(|s| s.split('"').next()) {
                return Some(inner.to_string());
            }
            if let Some(inner) = val.strip_prefix('\'').and_then(|s| s.split('\'').next()) {
                return Some(inner.to_string());
            }
        }
    }
    None
}

pub fn fmt_k(tokens: u64) -> String {
    if tokens >= 1_000_000 && tokens % 1_000_000 == 0 {
        format!("{}M", tokens / 1_000_000)
    } else if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else {
        format!("{}k", tokens / 1_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_claude_cc_switch_1m_mappings() {
        let json = r#"{
          "env": {
            "ANTHROPIC_DEFAULT_SONNET_MODEL": "claude-sonnet-5[1m]",
            "ANTHROPIC_DEFAULT_SONNET_MODEL_NAME": "gemini-4-carbon",
            "ANTHROPIC_DEFAULT_SONNET_MODEL_DESCRIPTION": "Proxy · gemini-4-carbon · 1M"
          }
        }"#;
        let mut reg = LocalModelRegistry::default();
        reg.parse_claude_settings_json(json);

        let r1 = reg.resolve("gemini-4-carbon", "claude", None, 200_000);
        assert_eq!(r1.hard_window, 1_000_000);
        assert_eq!(r1.source_label, "1M 配置");

        let r2 = reg.resolve("claude-sonnet-5", "claude", None, 200_000);
        assert_eq!(r2.hard_window, 1_000_000);
    }

    #[test]
    fn parses_codex_model_catalog_272k() {
        let json = r#"{
          "models": [
            {
              "slug": "gpt-6.3-astra",
              "display_name": "gpt-6.3-astra",
              "context_window": 272000,
              "auto_compact_token_limit": 244800
            }
          ]
        }"#;
        let mut reg = LocalModelRegistry::default();
        reg.parse_codex_catalog_json(json);

        let r = reg.resolve("gpt-6.3-astra", "codex", None, 200_000);
        assert_eq!(r.hard_window, 272_000);
        assert_eq!(r.auto_compact_limit, Some(244_800));
        assert_eq!(r.source_label, "272k 配置");
    }
}
