use crate::models::{ProviderKind, TokenBreakdown};

#[derive(Debug, Clone, Copy)]
pub struct ModelPricing {
    /// USD per 1M tokens
    pub input_per_m: f64,
    pub output_per_m: f64,
    pub cache_read_per_m: f64,
    pub cache_write_per_m: f64,
    pub hard_window: u64,
}

pub fn lookup_pricing(model: &str, provider: ProviderKind) -> ModelPricing {
    let m = model.to_lowercase();

    // DeepSeek family
    if m.contains("deepseek") || provider == ProviderKind::DeepSeek {
        if m.contains("reasoner") || m.contains("r1") {
            return ModelPricing {
                input_per_m: 0.55,
                output_per_m: 2.19,
                cache_read_per_m: 0.14,
                cache_write_per_m: 0.55,
                hard_window: 128_000,
            };
        }
        return ModelPricing {
            input_per_m: 0.27,
            output_per_m: 1.10,
            cache_read_per_m: 0.07,
            cache_write_per_m: 0.27,
            hard_window: 128_000,
        };
    }

    // Claude family
    if m.contains("opus") {
        return ModelPricing {
            input_per_m: 15.0,
            output_per_m: 75.0,
            cache_read_per_m: 1.50,
            cache_write_per_m: 18.75,
            hard_window: 200_000,
        };
    }
    if m.contains("haiku") {
        return ModelPricing {
            input_per_m: 0.80,
            output_per_m: 4.0,
            cache_read_per_m: 0.08,
            cache_write_per_m: 1.0,
            hard_window: 200_000,
        };
    }
    if m.contains("claude") || m.contains("sonnet") || provider == ProviderKind::Claude {
        return ModelPricing {
            input_per_m: 3.0,
            output_per_m: 15.0,
            cache_read_per_m: 0.30,
            cache_write_per_m: 3.75,
            hard_window: 200_000,
        };
    }

    // Gemini / Antigravity family
    if m.contains("gemini") || provider == ProviderKind::Antigravity {
        if m.contains("flash") {
            return ModelPricing {
                input_per_m: 0.15,
                output_per_m: 0.60,
                cache_read_per_m: 0.04,
                cache_write_per_m: 0.15,
                hard_window: 1_000_000,
            };
        }
        return ModelPricing {
            input_per_m: 1.25,
            output_per_m: 10.0,
            cache_read_per_m: 0.31,
            cache_write_per_m: 1.25,
            hard_window: 1_000_000,
        };
    }

    // OpenAI / Codex family
    if m.contains("o3") || m.contains("o4") || m.contains("gpt-5") || m.contains("codex") {
        return ModelPricing {
            input_per_m: 2.0,
            output_per_m: 8.0,
            cache_read_per_m: 0.50,
            cache_write_per_m: 2.0,
            hard_window: 200_000,
        };
    }

    ModelPricing {
        input_per_m: 2.50,
        output_per_m: 10.0,
        cache_read_per_m: 0.625,
        cache_write_per_m: 2.50,
        hard_window: 200_000,
    }
}

pub fn calculate_cost_usd(usage: &TokenBreakdown, model: &str, provider: ProviderKind) -> f64 {
    let p = lookup_pricing(model, provider);
    let m = 1_000_000.0;
    (usage.input as f64 / m) * p.input_per_m
        + (usage.output as f64 / m) * p.output_per_m
        + (usage.cache_read as f64 / m) * p.cache_read_per_m
        + (usage.cache_write as f64 / m) * p.cache_write_per_m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_claude_sonnet_cost_with_cache() {
        let u = TokenBreakdown {
            input: 100_000,
            output: 20_000,
            cache_read: 500_000,
            cache_write: 50_000,
        };
        let cost = calculate_cost_usd(&u, "claude-sonnet-4-6", ProviderKind::Claude);
        // 0.30 + 0.30 + 0.15 + 0.1875 = 0.9375
        assert!((cost - 0.9375).abs() < 1e-6);
    }

    #[test]
    fn calculates_deepseek_chat_cost() {
        let u = TokenBreakdown {
            input: 1_000_000,
            output: 1_000_000,
            cache_read: 1_000_000,
            cache_write: 0,
        };
        let cost = calculate_cost_usd(&u, "deepseek-chat", ProviderKind::DeepSeek);
        // 0.27 + 1.10 + 0.07 = 1.44
        assert!((cost - 1.44).abs() < 1e-6);
    }
}
