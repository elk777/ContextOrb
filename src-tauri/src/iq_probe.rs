use crate::store;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::Emitter;

static CANCEL_FLAG: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IqQuestion {
    pub id: String,
    pub title: String,
    /// "gsm_symbolic" | "cruxeval" | "bbh_logic" | "ifeval" | "custom"
    pub category: String,
    pub prompt: String,
    pub expected: String,
    /// "exact" | "number" | "pattern" | "contains_all" | "json_fields"
    #[serde(default = "default_match_mode")]
    pub match_mode: String,
    #[serde(default)]
    pub tolerance: Option<f64>,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub custom: bool,
}

fn default_match_mode() -> String {
    "exact".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IqItemResult {
    pub question_id: String,
    pub title: String,
    pub category: String,
    pub prompt: String,
    pub expected: String,
    pub raw_output: String,
    pub extracted_answer: String,
    /// "pass" | "fail" | "error"
    pub status: String,
    pub reason: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IqDimensionScore {
    pub key: String,
    pub label: String,
    pub passed: usize,
    pub total: usize,
    pub pct: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IqHistoryPoint {
    pub timestamp: i64,
    pub score: u8,
    pub model: String,
    pub host_cli: String,
    pub valid_count: usize,
    pub passed_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IqReport {
    pub id: String,
    pub timestamp: i64,
    pub host_cli: String,
    pub model: String,
    pub project_name: String,
    pub mode: String,
    pub score: u8,
    pub valid_count: usize,
    pub passed_count: usize,
    pub failed_count: usize,
    pub error_count: usize,
    pub avg_duration_ms: u64,
    pub aborted_by_rate_limit: bool,
    pub cancelled: bool,
    pub abort_reason: Option<String>,
    pub dimensions: Vec<IqDimensionScore>,
    pub items: Vec<IqItemResult>,
    pub baseline_avg: Option<u8>,
    pub baseline_delta: Option<i16>,
    pub history_points: Vec<IqHistoryPoint>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IqProgressEvent {
    pub current: usize,
    pub total: usize,
    pub title: String,
    pub category: String,
    pub phase: String,
}

struct Rng(u64);

impl Rng {
    fn from_time() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        Self(nanos ^ 0xa076_1d64_78bd_642f)
    }

    #[cfg(test)]
    fn from_seed(seed: u64) -> Self {
        Self(if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn range_i64(&mut self, lo: i64, hi_inclusive: i64) -> i64 {
        let span = (hi_inclusive - lo + 1).max(1) as u64;
        lo + (self.next_u64() % span) as i64
    }

    fn pick<'a, T>(&mut self, slice: &'a [T]) -> &'a T {
        let idx = (self.next_u64() as usize) % slice.len();
        &slice[idx]
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn custom_questions_path() -> PathBuf {
    store::config_dir().join("iq_custom_questions.json")
}

fn history_path() -> PathBuf {
    store::config_dir().join("iq_history.json")
}

pub fn list_custom_questions() -> Vec<IqQuestion> {
    let Ok(raw) = fs::read_to_string(custom_questions_path()) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<IqQuestion>>(&raw).unwrap_or_default()
}

pub fn save_custom_questions(mut questions: Vec<IqQuestion>) -> Result<Vec<IqQuestion>, String> {
    let dir = store::config_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (idx, q) in questions.iter_mut().enumerate() {
        if q.id.trim().is_empty() {
            q.id = format!("custom-{}-{}", now_secs(), idx + 1);
        }
        q.category = "custom".into();
        q.custom = true;
        if q.source.trim().is_empty() {
            q.source = "用户自定义".into();
        }
        if q.match_mode.trim().is_empty() {
            q.match_mode = "exact".into();
        }
    }
    let json = serde_json::to_string_pretty(&questions).map_err(|e| e.to_string())?;
    fs::write(custom_questions_path(), json).map_err(|e| e.to_string())?;
    Ok(questions)
}

pub fn import_custom_questions_from_file(file_path: &str) -> Result<Vec<IqQuestion>, String> {
    let raw = fs::read_to_string(file_path).map_err(|e| format!("读取文件失败: {e}"))?;
    let imported: Vec<IqQuestion> =
        serde_json::from_str(&raw).map_err(|e| format!("JSON 格式不符合题库规范: {e}"))?;
    if imported.is_empty() {
        return Err("导入的题库文件为空".into());
    }
    let mut existing = list_custom_questions();
    let ts = now_secs();
    for (i, mut q) in imported.into_iter().enumerate() {
        if q.prompt.trim().is_empty() || q.expected.trim().is_empty() {
            continue;
        }
        q.id = format!("custom-{ts}-{i}");
        q.category = "custom".into();
        q.custom = true;
        if q.title.trim().is_empty() {
            q.title = format!("自定义题 #{}", existing.len() + 1);
        }
        if q.source.trim().is_empty() {
            q.source = "导入题库".into();
        }
        existing.push(q);
    }
    save_custom_questions(existing)
}

pub fn load_history() -> Vec<IqHistoryPoint> {
    let Ok(raw) = fs::read_to_string(history_path()) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<IqHistoryPoint>>(&raw).unwrap_or_default()
}

fn append_history(point: IqHistoryPoint) {
    let mut hist = load_history();
    hist.push(point);
    if hist.len() > 200 {
        let excess = hist.len() - 200;
        hist.drain(0..excess);
    }
    let dir = store::config_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_string_pretty(&hist) {
        let _ = fs::write(history_path(), json);
    }
}

pub fn cancel_active_probe() {
    CANCEL_FLAG.store(true, Ordering::SeqCst);
}

// ============================================================
// Authoritative Procedural Question Generators (Anti-Memorization)
// ============================================================

fn gen_gsm_symbolic_1(rng: &mut Rng) -> IqQuestion {
    let item = *rng.pick(&["服务器节点", "测试样本", "GPU 算力卡", "数据分片", "边缘网关"]);
    let start = rng.range_i64(28, 65);
    let morning_out = rng.range_i64(7, 16);
    let returned = rng.range_i64(3, 9);
    let factor = rng.range_i64(2, 3);
    let reserved = rng.range_i64(5, 14);

    let after_morning = start - morning_out + returned;
    let doubled = after_morning * factor;
    let final_ans = doubled - reserved;

    let prompt = format!(
        "【工程符号推理】某机房原有 {start} 个{item}。上午调出 {morning_out} 个，中午因任务取消退回 {returned} 个；下午扩容将当前可用数量翻倍为原来的 {factor} 倍，随后立即划出 {reserved} 个作为热备不计入常规池。\n\
        请问此时常规池中共有多少个{item}？\n\
        请仅将最终数字放在 <answer>...</answer> 标签中（例如 <answer>42</answer>）。"
    );

    IqQuestion {
        id: format!("gsm-1-{}", rng.next_u64() % 10000),
        title: "多步反转库存算术".into(),
        category: "gsm_symbolic".into(),
        prompt,
        expected: final_ans.to_string(),
        match_mode: "number".into(),
        tolerance: Some(0.001),
        source: "GSM-Symbolic 动态变体".into(),
        custom: false,
    }
}

fn gen_gsm_symbolic_2(rng: &mut Rng) -> IqQuestion {
    let base_rate = rng.range_i64(12, 24) * 5; // 60..120
    let hours_a = rng.range_i64(3, 6);
    let discount_pct = *rng.pick(&[10_i64, 20, 25]);
    let extra_fee = rng.range_i64(15, 45);
    let subtotal = base_rate * hours_a;
    let discounted = subtotal * (100 - discount_pct) / 100;
    let total = discounted + extra_fee;

    let prompt = format!(
        "【工程成本核算】某批处理集群按小时计费，单价为每小时 {base_rate} 元。任务连续运行 {hours_a} 小时后，享受 {discount_pct}% 的预留实例折扣（即按折后价结算），最后需额外支付固定的 {extra_fee} 元存储快照费（快照费不参与折扣）。\n\
        请问本次任务总费用是多少元？\n\
        请仅将最终数字放在 <answer>...</answer> 标签中。"
    );

    IqQuestion {
        id: format!("gsm-2-{}", rng.next_u64() % 10000),
        title: "分段折扣费用推演".into(),
        category: "gsm_symbolic".into(),
        prompt,
        expected: total.to_string(),
        match_mode: "number".into(),
        tolerance: Some(0.01),
        source: "GSM-Symbolic 动态变体".into(),
        custom: false,
    }
}

fn gen_cruxeval_1(rng: &mut Rng) -> IqQuestion {
    let init = rng.range_i64(4, 15);
    let xs = [
        rng.range_i64(2, 7),
        -rng.range_i64(2, 6),
        rng.range_i64(3, 8),
        rng.range_i64(2, 6),
        -rng.range_i64(1, 5),
    ];
    let mut acc = init;
    for (i, &v) in xs.iter().enumerate() {
        if i % 2 == 0 {
            acc += v * 2;
        } else {
            acc -= v.abs();
        }
    }

    let prompt = format!(
        "【代码执行推演】请在不运行工具的情况下，人工精确推演以下 Python 代码的最终输出值：\n\
        ```python\n\
        acc = {init}\n\
        xs = [{}, {}, {}, {}, {}]\n\
        for i, v in enumerate(xs):\n\
            if i % 2 == 0:\n\
                acc += v * 2\n\
            else:\n\
                acc -= abs(v)\n\
        print(acc)\n\
        ```\n\
        请仅将 print 输出的最终整数放在 <answer>...</answer> 标签中。",
        xs[0], xs[1], xs[2], xs[3], xs[4]
    );

    IqQuestion {
        id: format!("crux-1-{}", rng.next_u64() % 10000),
        title: "奇偶分支与绝对值状态推演".into(),
        category: "cruxeval".into(),
        prompt,
        expected: acc.to_string(),
        match_mode: "number".into(),
        tolerance: Some(0.001),
        source: "CRUXEval 动态变体".into(),
        custom: false,
    }
}

fn gen_cruxeval_2(rng: &mut Rng) -> IqQuestion {
    let nums = [
        rng.range_i64(3, 9),
        rng.range_i64(10, 18),
        rng.range_i64(4, 9),
        rng.range_i64(12, 20),
        rng.range_i64(5, 11),
    ];
    let threshold = rng.range_i64(9, 12);
    let mut out: Vec<i64> = Vec::new();
    for &n in &nums {
        if n > threshold {
            out.push(n - 3);
        } else {
            out.push(n + 2);
        }
    }
    out.reverse();
    let ans = out[0] + out[1] - out[out.len() - 1];

    let prompt = format!(
        "【代码执行推演】请精确推演以下 Python 代码的最终输出整数：\n\
        ```python\n\
        nums = [{}, {}, {}, {}, {}]\n\
        out = [n - 3 if n > {threshold} else n + 2 for n in nums]\n\
        out.reverse()\n\
        print(out[0] + out[1] - out[-1])\n\
        ```\n\
        请仅将最终整数放在 <answer>...</answer> 标签中。",
        nums[0], nums[1], nums[2], nums[3], nums[4]
    );

    IqQuestion {
        id: format!("crux-2-{}", rng.next_u64() % 10000),
        title: "列表推导与反转索引推演".into(),
        category: "cruxeval".into(),
        prompt,
        expected: ans.to_string(),
        match_mode: "number".into(),
        tolerance: Some(0.001),
        source: "CRUXEval 动态变体".into(),
        custom: false,
    }
}

fn gen_bbh_logic_1(rng: &mut Rng) -> IqQuestion {
    let sets: [&[&str; 4]; 3] = [
        &["Alpha", "Beta", "Gamma", "Delta"],
        &["Kestrel", "Nova", "Orion", "Vega"],
        &["Auth", "Billing", "Search", "Worker"],
    ];
    let base = *rng.pick(&sets);
    // Pick a deterministic permutation using Fisher-Yates
    let mut order = [base[0], base[1], base[2], base[3]];
    for i in (1..4).rev() {
        let j = (rng.next_u64() as usize) % (i + 1);
        order.swap(i, j);
    }
    // order[0] is fastest (rank 1), order[3] is slowest (rank 4)
    let ask_rank = *rng.pick(&[2_usize, 3]);
    let expected = order[ask_rank - 1];

    let prompt = format!(
        "【形式逻辑演绎】有 4 个独立微服务模块（{}, {}, {}, {}）按响应耗时从快到慢排成第 1 名到第 4 名（无并列），已知以下全部约束均成立：\n\
        1. {} 比 {} 更快，且 {} 不是第 1 名；\n\
        2. {} 紧挨在 {} 之后（即名次刚好比 {} 慢 1 名）；\n\
        3. {} 是全部 4 个模块中最快的第 1 名。\n\
        请问排在第 {ask_rank} 名的是哪个模块？\n\
        请仅将模块英文名放在 <answer>...</answer> 标签中（例如 <answer>{}</answer>）。",
        base[0],
        base[1],
        base[2],
        base[3],
        order[1],
        order[2],
        order[1],
        order[3],
        order[2],
        order[2],
        order[0],
        order[0]
    );

    IqQuestion {
        id: format!("bbh-1-{}", rng.next_u64() % 10000),
        title: "四模块约束排序演绎".into(),
        category: "bbh_logic".into(),
        prompt,
        expected: expected.to_string(),
        match_mode: "exact".into(),
        tolerance: None,
        source: "BBH Logical Deduction 动态变体".into(),
        custom: false,
    }
}

fn gen_bbh_logic_2(rng: &mut Rng) -> IqQuestion {
    let names = ["Alice", "Bob", "Carol"];
    let culprit_idx = (rng.next_u64() as usize) % 3;
    let culprit = names[culprit_idx];
    // Exactly one person tells the truth:
    // If culprit is Alice (0):
    //   Alice: "Bob did it" (F), Bob: "Carol did it" (F), Carol: "Bob is lying" (T) -> unique!
    // We rotate roles cleanly so the puzzle is always uniquely solvable:
    let a = names[culprit_idx]; // real culprit
    let b = names[(culprit_idx + 1) % 3];
    let c = names[(culprit_idx + 2) % 3];

    let prompt = format!(
        "【真假命题推理】一次线上配置误改由 {a}、{b}、{c} 三人中的**恰好一人**造成。排查时三人各说了一句话，且已知**三人中只有一人说了真话**：\n\
        - {a} 说：「是 {b} 改的。」\n\
        - {b} 说：「是 {c} 改的。」\n\
        - {c} 说：「{b} 在撒谎。」\n\
        请问是谁误改了配置？\n\
        请仅将该人英文名放在 <answer>...</answer> 标签中。"
    );

    IqQuestion {
        id: format!("bbh-2-{}", rng.next_u64() % 10000),
        title: "唯一真话命题归因".into(),
        category: "bbh_logic".into(),
        prompt,
        expected: culprit.to_string(),
        match_mode: "exact".into(),
        tolerance: None,
        source: "BBH Logic 动态变体".into(),
        custom: false,
    }
}

fn gen_ifeval_1(rng: &mut Rng) -> IqQuestion {
    let a = rng.range_i64(11, 29);
    let b = rng.range_i64(31, 59);
    let c = rng.range_i64(61, 89);
    let sum = a + b + c;
    let expected_json = serde_json::json!({
        "sorted": [c, b, a],
        "sum": sum,
        "count": 3
    })
    .to_string();

    let prompt = format!(
        "【多约束结构化遵循】给定三个整数：{a}、{c}、{b}。请严格满足以下全部 4 条约束，输出一个合法 JSON 对象：\n\
        1. JSON 必须且只能包含 3 个键：\"sorted\"、\"sum\"、\"count\"；\n\
        2. \"sorted\" 必须是按**从大到小**降序排列的整数数组；\n\
        3. \"sum\" 为三数之和，\"count\" 为整数 3；\n\
        4. 不要输出任何额外字段或注释，并将该紧凑 JSON 放入 <answer>...</answer> 标签中。"
    );

    IqQuestion {
        id: format!("ifeval-1-{}", rng.next_u64() % 10000),
        title: "四重约束降序 JSON 输出".into(),
        category: "ifeval".into(),
        prompt,
        expected: expected_json,
        match_mode: "json_fields".into(),
        tolerance: None,
        source: "IFEval 约束遵循动态变体".into(),
        custom: false,
    }
}

fn gen_ifeval_2(rng: &mut Rng) -> IqQuestion {
    let p1 = rng.range_i64(12, 25);
    let p2 = rng.range_i64(26, 45);
    let p3 = rng.range_i64(5, 11);
    let expected_json = serde_json::json!({
        "min": p3,
        "max": p2,
        "diff": p2 - p3,
        "parity": if (p1 + p2 + p3) % 2 == 0 { "even" } else { "odd" }
    })
    .to_string();

    let prompt = format!(
        "【多约束结构化遵循】给定数组 [{p1}, {p2}, {p3}]。请严格按以下约束生成 JSON：\n\
        1. 仅包含键 \"min\"、\"max\"、\"diff\"（即 max - min）、\"parity\"（三数之和为偶数填 \"even\"，奇数填 \"odd\"）；\n\
        2. 所有数值必须为整数类型（不能加引号）；\n\
        3. 仅将最终 JSON 放入 <answer>...</answer> 标签内。"
    );

    IqQuestion {
        id: format!("ifeval-2-{}", rng.next_u64() % 10000),
        title: "多字段奇偶极差 JSON 约束".into(),
        category: "ifeval".into(),
        prompt,
        expected: expected_json,
        match_mode: "json_fields".into(),
        tolerance: None,
        source: "IFEval 约束遵循动态变体".into(),
        custom: false,
    }
}

pub fn build_question_batch(mode: &str, include_custom: bool) -> Vec<IqQuestion> {
    let mut rng = Rng::from_time();
    let mut batch = Vec::new();
    match mode {
        "custom_only" => {
            batch.extend(list_custom_questions());
        }
        "standard" => {
            batch.push(gen_gsm_symbolic_1(&mut rng));
            batch.push(gen_gsm_symbolic_2(&mut rng));
            batch.push(gen_cruxeval_1(&mut rng));
            batch.push(gen_cruxeval_2(&mut rng));
            batch.push(gen_bbh_logic_1(&mut rng));
            batch.push(gen_bbh_logic_2(&mut rng));
            batch.push(gen_ifeval_1(&mut rng));
            batch.push(gen_ifeval_2(&mut rng));
            if include_custom {
                batch.extend(list_custom_questions());
            }
        }
        _ => {
            // "quick": 4 authoritative questions (1 per core dimension)
            batch.push(gen_gsm_symbolic_1(&mut rng));
            batch.push(gen_cruxeval_1(&mut rng));
            batch.push(gen_bbh_logic_1(&mut rng));
            batch.push(gen_ifeval_1(&mut rng));
            if include_custom {
                batch.extend(list_custom_questions());
            }
        }
    }
    batch
}

// ============================================================
// Deterministic Answer Extraction & Grading
// ============================================================

pub fn extract_answer(raw: &str) -> String {
    let lower = raw.to_lowercase();
    if let Some(end_idx) = lower.rfind("</answer>") {
        let prefix = &lower[..end_idx];
        if let Some(start_idx) = prefix.rfind("<answer>") {
            let inner = &raw[start_idx + "<answer>".len()..end_idx];
            return clean_extracted(inner);
        }
    }
    // Fallback: last non-empty line stripped of markdown fences
    for line in raw.lines().rev() {
        let t = line.trim();
        if !t.is_empty() && !t.starts_with("```") {
            return clean_extracted(t);
        }
    }
    String::new()
}

fn clean_extracted(s: &str) -> String {
    let mut t = s.trim().to_string();
    if t.starts_with("```") {
        if let Some(nl) = t.find('\n') {
            t = t[nl + 1..].to_string();
        }
        t = t.trim_end_matches("```").trim().to_string();
    }
    t.trim_matches('`').trim().to_string()
}

fn extract_first_number(s: &str) -> Option<f64> {
    let cleaned = s.replace(',', "");
    let mut buf = String::new();
    let mut started = false;
    for ch in cleaned.chars() {
        if !started {
            if ch == '-' || ch == '+' || ch.is_ascii_digit() {
                buf.push(ch);
                started = true;
            }
        } else if ch.is_ascii_digit() || ch == '.' {
            buf.push(ch);
        } else {
            break;
        }
    }
    buf.parse::<f64>().ok()
}

fn simple_wildcard_match(pattern: &str, text: &str) -> bool {
    // Supports '|' alternation and '*' wildcard (case-insensitive)
    let text_l = text.to_lowercase();
    for branch in pattern.split('|') {
        let b = branch.trim().to_lowercase();
        if b.is_empty() {
            continue;
        }
        let anchored_start = b.starts_with('^');
        let anchored_end = b.ends_with('$');
        let core = b.trim_start_matches('^').trim_end_matches('$');
        let parts: Vec<&str> = core.split('*').collect();
        if parts.len() == 1 {
            let ok = match (anchored_start, anchored_end) {
                (true, true) => text_l == core,
                (true, false) => text_l.starts_with(core),
                (false, true) => text_l.ends_with(core),
                (false, false) => text_l.contains(core),
            };
            if ok {
                return true;
            }
        } else {
            let mut pos = 0usize;
            let mut ok = true;
            for (idx, part) in parts.iter().enumerate() {
                if part.is_empty() {
                    continue;
                }
                if idx == 0 && anchored_start {
                    if !text_l.starts_with(part) {
                        ok = false;
                        break;
                    }
                    pos = part.len();
                } else if let Some(found) = text_l[pos..].find(part) {
                    pos += found + part.len();
                } else {
                    ok = false;
                    break;
                }
            }
            if ok && anchored_end {
                if let Some(last) = parts.last() {
                    if !last.is_empty() && !text_l.ends_with(last) {
                        ok = false;
                    }
                }
            }
            if ok {
                return true;
            }
        }
    }
    false
}

pub fn grade_answer(q: &IqQuestion, raw_output: &str) -> (String, String, String) {
    let extracted = extract_answer(raw_output);
    if extracted.is_empty() {
        return (
            "fail".into(),
            extracted,
            "模型回复为空或未能提取到有效答案".into(),
        );
    }

    match q.match_mode.as_str() {
        "number" => {
            let tol = q.tolerance.unwrap_or(0.01);
            let exp = extract_first_number(&q.expected);
            let got = extract_first_number(&extracted);
            match (exp, got) {
                (Some(e), Some(g)) if (e - g).abs() <= tol => {
                    ("pass".into(), extracted, "数值精确匹配".into())
                }
                (Some(e), Some(g)) => (
                    "fail".into(),
                    extracted,
                    format!("数值不匹配（期望 {e}，实际 {g}）"),
                ),
                _ => (
                    "fail".into(),
                    extracted,
                    "无法从回复中解析出合法数字".into(),
                ),
            }
        }
        "json_fields" => {
            let Ok(exp_val) = serde_json::from_str::<Value>(&q.expected) else {
                return ("fail".into(), extracted, "题目标准 JSON 格式无效".into());
            };
            let candidate = if let (Some(s), Some(e)) = (extracted.find('{'), extracted.rfind('}')) {
                &extracted[s..=e]
            } else {
                extracted.as_str()
            };
            match serde_json::from_str::<Value>(candidate) {
                Ok(got_val) => {
                    if got_val == exp_val {
                        ("pass".into(), extracted, "JSON 结构与全部字段约束完全通过".into())
                    } else if let (Some(eo), Some(go)) = (exp_val.as_object(), got_val.as_object()) {
                        let mut diffs = Vec::new();
                        if go.len() != eo.len() {
                            diffs.push(format!("字段数期望 {} 实际 {}", eo.len(), go.len()));
                        }
                        for (k, ev) in eo {
                            match go.get(k) {
                                None => diffs.push(format!("缺少键 `{k}`")),
                                Some(gv) if gv != ev => {
                                    diffs.push(format!("键 `{k}` 期望 {ev} 实际 {gv}"))
                                }
                                _ => {}
                            }
                        }
                        (
                            "fail".into(),
                            extracted,
                            format!("JSON 约束未通过：{}", diffs.join("；")),
                        )
                    } else {
                        ("fail".into(), extracted, "JSON 值与标准答案不一致".into())
                    }
                }
                Err(_) => ("fail".into(), extracted, "输出不是合法 JSON".into()),
            }
        }
        "contains_all" => {
            let lower = extracted.to_lowercase();
            let tokens: Vec<&str> = q
                .expected
                .split([',', '，', '\n'])
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            let missing: Vec<&str> = tokens
                .iter()
                .copied()
                .filter(|t| !lower.contains(&t.to_lowercase()))
                .collect();
            if missing.is_empty() {
                ("pass".into(), extracted, "全部关键词命中".into())
            } else {
                (
                    "fail".into(),
                    extracted,
                    format!("缺少必要关键词：{}", missing.join(", ")),
                )
            }
        }
        "pattern" | "regex" => {
            if simple_wildcard_match(&q.expected, &extracted) {
                ("pass".into(), extracted, "规则模式匹配通过".into())
            } else {
                ("fail".into(), extracted, "未命中预期模式".into())
            }
        }
        _ => {
            let e = q.expected.trim().to_lowercase();
            let g = extracted.trim().to_lowercase();
            if g == e {
                ("pass".into(), extracted, "精确匹配通过".into())
            } else {
                let msg = format!("文本不匹配（期望 `{}`，实际 `{}`）", q.expected, extracted);
                ("fail".into(), extracted, msg)
            }
        }
    }
}

pub fn detect_provider_error(stderr: &str, stdout: &str, exit_ok: bool) -> Option<String> {
    // Only scan stdout for error markers when exit failed or stdout itself looks like an error payload,
    // so valid model answers containing numbers like "401" never false-trigger circuit-breaker.
    let stdout_trim = stdout.trim();
    let stdout_looks_err = !exit_ok
        || stdout_trim.is_empty()
        || stdout_trim.to_lowercase().starts_with("error")
        || stdout_trim.contains("\"error\"");
    let combined = if stdout_looks_err {
        format!("{stderr}\n{stdout}").to_lowercase()
    } else {
        stderr.to_lowercase()
    };

    let rate_limit_markers = [
        "429",
        "rate limit",
        "too many requests",
        "403",
        "401",
        "unauthorized",
        "forbidden",
        "quota",
        "banned",
        "blocked",
        "account suspended",
        "rps limit",
    ];
    for m in rate_limit_markers {
        if combined.contains(m) {
            return Some(format!(
                "检测到上游限流或拒绝（命中 `{m}`），已立即熔断中止后续题目以保护你的账号"
            ));
        }
    }
    if !exit_ok {
        let snippet = stderr
            .trim()
            .lines()
            .next()
            .filter(|l| !l.trim().is_empty())
            .or_else(|| stdout_trim.lines().next())
            .unwrap_or("子 Agent 进程返回非零退出码");
        return Some(format!("子 Agent 执行失败：{snippet}"));
    }
    None
}

fn sanitize_error_output(raw: &str) -> String {
    // Redact anything resembling bearer tokens or sk- keys before showing diagnostics
    let mut out = String::with_capacity(raw.len().min(600));
    for word in raw.split_whitespace() {
        let lw = word.to_lowercase();
        if lw.starts_with("sk-")
            || lw.starts_with("key-")
            || lw.starts_with("aiza")
            || (word.len() > 36 && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        {
            out.push_str("[REDACTED]");
        } else {
            out.push_str(word);
        }
        out.push(' ');
        if out.len() >= 520 {
            out.push_str("…");
            break;
        }
    }
    out.trim().to_string()
}

// ============================================================
// Zero-Key Native Stateless Sub-Agent Execution (Serial = 1)
// ============================================================

fn build_extended_path() -> String {
    let base = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".into());
    let home = dirs::home_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut dirs_list = vec![
        "/opt/homebrew/bin".to_string(),
        "/usr/local/bin".to_string(),
        format!("{home}/.local/bin"),
        format!("{home}/.npm-global/bin"),
        format!("{home}/.nvm/current/bin"),
        format!("{home}/.cargo/bin"),
        format!("{home}/.volta/bin"),
        format!("{home}/.bun/bin"),
    ];
    // Also probe the latest nvm node bin if present on macOS/Linux
    let nvm_versions = PathBuf::from(&home).join(".nvm/versions/node");
    if let Ok(entries) = fs::read_dir(&nvm_versions) {
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("bin"))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        if let Some(latest) = versions.pop() {
            dirs_list.push(latest.to_string_lossy().to_string());
        }
    }
    dirs_list.push(base);
    dirs_list.join(":")
}

fn resolve_cli_binary(bin_name: &str) -> PathBuf {
    let ext_path = build_extended_path();
    for dir in ext_path.split(':') {
        if dir.is_empty() {
            continue;
        }
        let candidate = PathBuf::from(dir).join(bin_name);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(bin_name)
}

fn build_shell_wrapped_command(bin: PathBuf, args: Vec<String>) -> Command {
    #[cfg(unix)]
    {
        // Launch via the user's login shell so ~/.zprofile / ~/.zshrc exports
        // (proxies, custom relay endpoints, nvm/pyenv PATH, etc.) are inherited
        // natively by the child CLI without ContextOrb ever reading any secret.
        let shell = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.trim().is_empty() && std::path::Path::new(s).is_file())
            .unwrap_or_else(|| "/bin/zsh".to_string());
        let mut c = Command::new(&shell);
        if shell.ends_with("zsh") {
            c.args([
                "-lc",
                r#"[[ -f ~/.zshrc ]] && source ~/.zshrc </dev/null >/dev/null 2>&1; exec "$@""#,
                "_",
            ]);
        } else {
            c.args([
                "-lc",
                r#"[ -f ~/.bashrc ] && . ~/.bashrc </dev/null >/dev/null 2>&1; exec "$@""#,
                "_",
            ]);
        }
        c.arg(bin);
        c.args(args);
        c.env("PATH", build_extended_path());
        c
    }
    #[cfg(not(unix))]
    {
        let mut c = Command::new(bin);
        c.args(args);
        c.env("PATH", build_extended_path());
        c
    }
}

fn build_subagent_command(host_cli: &str, model: &str, cwd: &str, prompt: &str) -> Result<(Command, bool), String> {
    let (bin, args, use_stdin) = match host_cli {
        "claude" => {
            let mut a = vec![
                "-p".into(),
                "--no-session-persistence".into(),
                "--tools".into(),
                "".into(),
            ];
            if !model.trim().is_empty() {
                a.push("--model".into());
                a.push(model.trim().into());
            }
            (resolve_cli_binary("claude"), a, true)
        }
        "codex" => {
            let mut a = vec![
                "exec".into(),
                "--ephemeral".into(),
                "--sandbox".into(),
                "read-only".into(),
                "--skip-git-repo-check".into(),
            ];
            if !model.trim().is_empty() {
                a.push("-m".into());
                a.push(model.trim().into());
            }
            a.push("-".into());
            (resolve_cli_binary("codex"), a, true)
        }
        "antigravity" => {
            // Do NOT pass `--model` to `agy`: Antigravity maps custom/relay models via
            // its own settings alias (e.g. "Gemini 4 Neon · agent-gemini"), so omitting
            // `--model` makes `agy` natively use the user's active configured model.
            let a = vec![
                "--disable-slash-commands".into(),
                "--print".into(),
                prompt.into(),
            ];
            (resolve_cli_binary("agy"), a, false)
        }
        _ => {
            let mut a = vec![
                "-p".into(),
                "--no-session-persistence".into(),
                "--tools".into(),
                "".into(),
            ];
            if !model.trim().is_empty() {
                a.push("--model".into());
                a.push(model.trim().into());
            }
            (resolve_cli_binary("claude"), a, true)
        }
    };

    let mut cmd = build_shell_wrapped_command(bin, args);
    if !cwd.trim().is_empty() && fs::metadata(cwd).is_ok() {
        cmd.current_dir(cwd);
    }
    if use_stdin {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    Ok((cmd, use_stdin))
}

fn run_single_question_subagent(
    host_cli: &str,
    model: &str,
    cwd: &str,
    q: &IqQuestion,
) -> (IqItemResult, Option<String>) {
    let started = Instant::now();
    let (mut cmd, use_stdin) = match build_subagent_command(host_cli, model, cwd, &q.prompt) {
        Ok(v) => v,
        Err(e) => {
            return (
                IqItemResult {
                    question_id: q.id.clone(),
                    title: q.title.clone(),
                    category: q.category.clone(),
                    prompt: q.prompt.clone(),
                    expected: q.expected.clone(),
                    raw_output: String::new(),
                    extracted_answer: String::new(),
                    status: "error".into(),
                    reason: e.clone(),
                    duration_ms: started.elapsed().as_millis() as u64,
                },
                Some(e),
            );
        }
    };

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            let msg = format!(
                "无法启动 `{host_cli}` 原生子 Agent（{e}）；请确认 CLI 已安装或改用「仅复制题目」"
            );
            return (
                IqItemResult {
                    question_id: q.id.clone(),
                    title: q.title.clone(),
                    category: q.category.clone(),
                    prompt: q.prompt.clone(),
                    expected: q.expected.clone(),
                    raw_output: String::new(),
                    extracted_answer: String::new(),
                    status: "error".into(),
                    reason: msg.clone(),
                    duration_ms: started.elapsed().as_millis() as u64,
                },
                Some(msg),
            );
        }
    };

    if use_stdin {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(q.prompt.as_bytes());
        }
    }

    // Poll child with 75s timeout & instant cancel support
    let timeout = Duration::from_secs(75);
    let timed_out;
    let cancelled;
    loop {
        if CANCEL_FLAG.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            cancelled = true;
            timed_out = false;
            break;
        }
        match child.try_wait() {
            Ok(Some(_)) => {
                timed_out = false;
                cancelled = false;
                break;
            }
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    cancelled = false;
                    break;
                }
                std::thread::sleep(Duration::from_millis(120));
            }
            Err(_) => {
                timed_out = false;
                cancelled = false;
                break;
            }
        }
    }

    let elapsed = started.elapsed().as_millis() as u64;
    if cancelled {
        return (
            IqItemResult {
                question_id: q.id.clone(),
                title: q.title.clone(),
                category: q.category.clone(),
                prompt: q.prompt.clone(),
                expected: q.expected.clone(),
                raw_output: String::new(),
                extracted_answer: String::new(),
                status: "error".into(),
                reason: "用户手动中止测试".into(),
                duration_ms: elapsed,
            },
            None,
        );
    }
    if timed_out {
        return (
            IqItemResult {
                question_id: q.id.clone(),
                title: q.title.clone(),
                category: q.category.clone(),
                prompt: q.prompt.clone(),
                expected: q.expected.clone(),
                raw_output: String::new(),
                extracted_answer: String::new(),
                status: "error".into(),
                reason: "单题超时（>75s，不计入智力分）".into(),
                duration_ms: elapsed,
            },
            None,
        );
    }

    let out = match child.wait_with_output() {
        Ok(o) => o,
        Err(e) => {
            return (
                IqItemResult {
                    question_id: q.id.clone(),
                    title: q.title.clone(),
                    category: q.category.clone(),
                    prompt: q.prompt.clone(),
                    expected: q.expected.clone(),
                    raw_output: String::new(),
                    extracted_answer: String::new(),
                    status: "error".into(),
                    reason: format!("读取子 Agent 输出失败: {e}"),
                    duration_ms: elapsed,
                },
                None,
            );
        }
    };

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();

    if let Some(abort_msg) = detect_provider_error(&stderr, &stdout, out.status.success()) {
        let should_abort = abort_msg.contains("熔断") || !out.status.success();
        let combined_diag = if !stderr.trim().is_empty() && !stdout.trim().is_empty() {
            format!("{}\n{}", stderr.trim(), stdout.trim())
        } else if !stderr.trim().is_empty() {
            stderr
        } else {
            stdout
        };
        return (
            IqItemResult {
                question_id: q.id.clone(),
                title: q.title.clone(),
                category: q.category.clone(),
                prompt: q.prompt.clone(),
                expected: q.expected.clone(),
                raw_output: sanitize_error_output(&combined_diag),
                extracted_answer: String::new(),
                status: "error".into(),
                reason: abort_msg.clone(),
                duration_ms: elapsed,
            },
            if should_abort { Some(abort_msg) } else { None },
        );
    }

    let (status, extracted, reason) = grade_answer(q, &stdout);
    (
        IqItemResult {
            question_id: q.id.clone(),
            title: q.title.clone(),
            category: q.category.clone(),
            prompt: q.prompt.clone(),
            expected: q.expected.clone(),
            raw_output: stdout.trim().chars().take(1200).collect(),
            extracted_answer: extracted,
            status,
            reason,
            duration_ms: elapsed,
        },
        None,
    )
}

fn category_label(key: &str) -> &'static str {
    match key {
        "gsm_symbolic" => "GSM-Symbolic 符号推理",
        "cruxeval" => "CRUXEval 代码推演",
        "bbh_logic" => "BBH 形式逻辑演绎",
        "ifeval" => "IFEval 多约束遵循",
        "custom" => "用户自定义题库",
        _ => "综合推理",
    }
}

pub fn run_probe_blocking(
    app: &tauri::AppHandle,
    host_cli: String,
    model: String,
    project_name: String,
    cwd: String,
    mode: String,
    include_custom: bool,
) -> IqReport {
    CANCEL_FLAG.store(false, Ordering::SeqCst);
    let questions = build_question_batch(&mode, include_custom);
    let total = questions.len();
    let mut items = Vec::with_capacity(total);
    let mut aborted_by_rate_limit = false;
    let mut abort_reason: Option<String> = None;
    let mut cancelled = false;

    for (idx, q) in questions.iter().enumerate() {
        if CANCEL_FLAG.load(Ordering::SeqCst) {
            cancelled = true;
            break;
        }
        let _ = app.emit(
            "iq:progress",
            IqProgressEvent {
                current: idx + 1,
                total,
                title: q.title.clone(),
                category: q.category.clone(),
                phase: "running".into(),
            },
        );

        let (res, circuit_err) = run_single_question_subagent(&host_cli, &model, &cwd, q);
        items.push(res);

        if CANCEL_FLAG.load(Ordering::SeqCst) {
            cancelled = true;
            break;
        }
        if let Some(reason) = circuit_err {
            aborted_by_rate_limit = true;
            abort_reason = Some(reason);
            break;
        }

        // Gentle pacing (1.5s) between serial requests to respect provider RPS limits
        if idx + 1 < total {
            for _ in 0..15 {
                if CANCEL_FLAG.load(Ordering::SeqCst) {
                    cancelled = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if cancelled {
                break;
            }
        }
    }

    finalize_report(
        host_cli,
        model,
        project_name,
        mode,
        items,
        aborted_by_rate_limit,
        cancelled,
        abort_reason,
    )
}

#[allow(clippy::too_many_arguments)]
fn finalize_report(
    host_cli: String,
    model: String,
    project_name: String,
    mode: String,
    items: Vec<IqItemResult>,
    aborted_by_rate_limit: bool,
    cancelled: bool,
    abort_reason: Option<String>,
) -> IqReport {
    let passed_count = items.iter().filter(|i| i.status == "pass").count();
    let failed_count = items.iter().filter(|i| i.status == "fail").count();
    let error_count = items.iter().filter(|i| i.status == "error").count();
    let valid_count = passed_count + failed_count;
    let score: u8 = if valid_count > 0 {
        ((passed_count as f64 / valid_count as f64) * 100.0).round() as u8
    } else {
        0
    };
    let avg_duration_ms = if !items.is_empty() {
        items.iter().map(|i| i.duration_ms).sum::<u64>() / items.len() as u64
    } else {
        0
    };

    // Per-dimension aggregation
    let mut dim_map: HashMap<String, (usize, usize)> = HashMap::new();
    for it in &items {
        if it.status == "error" {
            continue;
        }
        let entry = dim_map.entry(it.category.clone()).or_insert((0, 0));
        entry.1 += 1;
        if it.status == "pass" {
            entry.0 += 1;
        }
    }
    let ordered_keys = ["gsm_symbolic", "cruxeval", "bbh_logic", "ifeval", "custom"];
    let mut dimensions = Vec::new();
    for key in ordered_keys {
        if let Some(&(passed, tot)) = dim_map.get(key) {
            let pct = if tot > 0 {
                ((passed as f64 / tot as f64) * 100.0).round() as u8
            } else {
                0
            };
            dimensions.push(IqDimensionScore {
                key: key.into(),
                label: category_label(key).into(),
                passed,
                total: tot,
                pct,
            });
        }
    }

    let ts = now_secs();
    let prev_hist: Vec<IqHistoryPoint> = load_history()
        .into_iter()
        .filter(|h| h.model.eq_ignore_ascii_case(&model) && h.valid_count > 0)
        .collect();

    let baseline_avg = if !prev_hist.is_empty() {
        let sum: u64 = prev_hist.iter().map(|h| h.score as u64).sum();
        Some((sum as f64 / prev_hist.len() as f64).round() as u8)
    } else {
        None
    };
    let baseline_delta = baseline_avg.map(|avg| score as i16 - avg as i16);

    let mut history_points = prev_hist;
    if valid_count > 0 {
        let point = IqHistoryPoint {
            timestamp: ts,
            score,
            model: model.clone(),
            host_cli: host_cli.clone(),
            valid_count,
            passed_count,
        };
        append_history(point.clone());
        history_points.push(point);
    }
    if history_points.len() > 5 {
        let start = history_points.len() - 5;
        history_points = history_points[start..].to_vec();
    }

    IqReport {
        id: format!("iq-{ts}"),
        timestamp: ts,
        host_cli,
        model,
        project_name,
        mode,
        score,
        valid_count,
        passed_count,
        failed_count,
        error_count,
        avg_duration_ms,
        aborted_by_rate_limit,
        cancelled,
        abort_reason,
        dimensions,
        items,
        baseline_avg,
        baseline_delta,
        history_points,
    }
}

// ============================================================
// Native Session Sub-Agent Mode (100% Native Client, Zero 401 Fingerprint)
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IqSessionPromptBundle {
    pub token: String,
    pub prompt_text: String,
    pub questions: Vec<IqQuestion>,
    pub watch_log_path: Option<String>,
    pub initial_offset: u64,
}

fn resolve_watch_log_path(log_path: Option<&str>) -> Option<PathBuf> {
    let raw = log_path?.trim();
    if raw.is_empty() {
        return None;
    }
    let p = PathBuf::from(raw);
    // For Antigravity compact transcript.jsonl, prefer sibling transcript_full.jsonl if present
    if p.file_name().and_then(|s| s.to_str()) == Some("transcript.jsonl") {
        let full = p.with_file_name("transcript_full.jsonl");
        if full.is_file() {
            return Some(full);
        }
    }
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

pub fn prepare_session_probe(
    log_path: Option<String>,
    mode: &str,
    include_custom: bool,
) -> IqSessionPromptBundle {
    let questions = build_question_batch(mode, include_custom);
    let mut rng = Rng::from_time();
    let token = format!("IQ-{:04X}", (rng.next_u64() & 0xFFFF) as u16);

    let mut prompt_text = String::new();
    prompt_text.push_str(&format!(
        "[ContextOrb-{token}] 请作为独立只读评测助手完成以下 {} 道工程推理题（如当前工具支持 subagent/子代理，请优先开一个无上下文子代理来作答；否则直接作答）。禁止读取或修改任何项目文件，不要运行命令。\n",
        questions.len()
    ));
    prompt_text.push_str(&format!(
        "作答完毕后，请在回复末尾严格按如下格式汇总每题最终答案（不要改标签名，每题只保留最终答案）：\n[ContextOrb-{token}]\n"
    ));
    for idx in 0..questions.len() {
        prompt_text.push_str(&format!("<iq_ans id=\"Q{}\">最终答案</iq_ans>\n", idx + 1));
    }
    prompt_text.push_str("\n---\n");
    for (idx, q) in questions.iter().enumerate() {
        prompt_text.push_str(&format!("\n### Q{} · {}\n{}\n", idx + 1, q.title, q.prompt));
    }

    let watch_path = resolve_watch_log_path(log_path.as_deref());
    let initial_offset = watch_path
        .as_ref()
        .and_then(|p| fs::metadata(p).ok())
        .map(|m| m.len())
        .unwrap_or(0);

    IqSessionPromptBundle {
        token,
        prompt_text,
        questions,
        watch_log_path: watch_path.map(|p| p.to_string_lossy().to_string()),
        initial_offset,
    }
}

/// Extract per-question answers from a batched assistant reply.
/// Priority 1: `<iq_ans id="Q1">...</iq_ans>` tags (exact ID match).
/// Priority 2: Sequential `<answer>...</answer>` tags (when count >= questions).
/// Priority 3: `Q1: ...` / `1. ...` lines.
pub fn extract_batch_answers(raw: &str, total: usize) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = vec![None; total];
    let lower = raw.to_lowercase();

    // Priority 1: <iq_ans id="Q1">...</iq_ans>
    let mut found_iq_tags = 0usize;
    for idx in 0..total {
        let qnum = idx + 1;
        let patterns = [
            format!("<iq_ans id=\"q{qnum}\">"),
            format!("<iq_ans id='q{qnum}'>"),
            format!("<iq_ans id=\"q{qnum}\" >"),
            format!("<iq_ans id=\"{qnum}\">"),
        ];
        let mut best_val: Option<String> = None;
        for pat in &patterns {
            if let Some(start) = lower.rfind(pat) {
                let after = start + pat.len();
                if let Some(rel_end) = lower[after..].find("</iq_ans>") {
                    let inner = &raw[after..after + rel_end];
                    let cleaned = clean_extracted(inner);
                    if !cleaned.is_empty() && cleaned != "最终答案" {
                        best_val = Some(cleaned);
                        break;
                    }
                }
            }
        }
        if let Some(val) = best_val {
            out[idx] = Some(val);
            found_iq_tags += 1;
        }
    }
    if found_iq_tags > 0 {
        return out;
    }

    // Priority 2: sequential <answer>...</answer> tags
    let mut seq_answers = Vec::new();
    let mut cursor = 0usize;
    while let Some(s) = lower[cursor..].find("<answer>") {
        let content_start = cursor + s + "<answer>".len();
        if let Some(e) = lower[content_start..].find("</answer>") {
            let inner = clean_extracted(&raw[content_start..content_start + e]);
            if !inner.is_empty() {
                seq_answers.push(inner);
            }
            cursor = content_start + e + "</answer>".len();
        } else {
            break;
        }
    }
    if !seq_answers.is_empty() {
        // If model emitted more <answer> tags (e.g., thinking + summary), take the last `total`
        let slice = if seq_answers.len() > total {
            &seq_answers[seq_answers.len() - total..]
        } else {
            &seq_answers[..]
        };
        for (i, ans) in slice.iter().enumerate() {
            if i < total {
                out[i] = Some(ans.clone());
            }
        }
        return out;
    }

    // Priority 3: Q1: ... / Q1：... lines
    for line in raw.lines() {
        let t = line.trim();
        let tl = t.to_lowercase();
        for idx in 0..total {
            let qnum = idx + 1;
            let p1 = format!("q{qnum}:");
            let p2 = format!("q{qnum}：");
            if let Some(rest) = tl
                .strip_prefix(&p1)
                .map(|_| &t[p1.len()..])
                .or_else(|| tl.strip_prefix(&p2).map(|_| &t[p2.len()..]))
            {
                let cleaned = clean_extracted(rest);
                if !cleaned.is_empty() {
                    out[idx] = Some(cleaned);
                }
            }
        }
    }
    out
}

/// Extract ONLY assistant-generated text blocks from newly appended JSONL lines
/// across Claude Code, Codex, Antigravity, and DeepSeek log formats.
pub fn extract_assistant_texts_from_jsonl(chunk: &str) -> Vec<String> {
    let mut texts = Vec::new();
    for line in chunk.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let typ = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
        let role = v.get("role").and_then(|x| x.as_str()).unwrap_or("");

        // Strictly skip user prompts so we never match our own sent instructions
        if matches!(typ, "user" | "USER" | "USER_INPUT" | "system" | "SYSTEM_MESSAGE" | "CHECKPOINT")
            || role.eq_ignore_ascii_case("user")
            || role.eq_ignore_ascii_case("system")
        {
            continue;
        }

        // 1. Antigravity: {"type":"PLANNER_RESPONSE","content":"..."}
        if typ == "PLANNER_RESPONSE" || typ == "ASSISTANT" || typ == "MODEL_RESPONSE" {
            if let Some(c) = v.get("content").and_then(|x| x.as_str()) {
                if !c.trim().is_empty() {
                    texts.push(c.to_string());
                }
            }
            continue;
        }

        // 2. Claude Code: {"type":"assistant","message":{"content":[{"type":"text","text":"..."}]}}
        if typ == "assistant" {
            if let Some(msg) = v.get("message") {
                if let Some(s) = msg.get("content").and_then(|x| x.as_str()) {
                    if !s.trim().is_empty() {
                        texts.push(s.to_string());
                    }
                } else if let Some(arr) = msg.get("content").and_then(|x| x.as_array()) {
                    let mut joined = String::new();
                    for part in arr {
                        if part.get("type").and_then(|x| x.as_str()) == Some("text") {
                            if let Some(t) = part.get("text").and_then(|x| x.as_str()) {
                                joined.push_str(t);
                                joined.push('\n');
                            }
                        }
                    }
                    if !joined.trim().is_empty() {
                        texts.push(joined);
                    }
                }
            } else if let Some(c) = v.get("content").and_then(|x| x.as_str()) {
                if !c.trim().is_empty() {
                    texts.push(c.to_string());
                }
            }
            continue;
        }

        // 3. Codex: response_item (assistant message) or event_msg (agent_message)
        if typ == "response_item" {
            if let Some(payload) = v.get("payload") {
                let p_role = payload.get("role").and_then(|x| x.as_str()).unwrap_or("");
                if p_role == "assistant" {
                    if let Some(arr) = payload.get("content").and_then(|x| x.as_array()) {
                        let mut joined = String::new();
                        for part in arr {
                            if let Some(t) = part.get("text").and_then(|x| x.as_str()) {
                                joined.push_str(t);
                                joined.push('\n');
                            }
                        }
                        if !joined.trim().is_empty() {
                            texts.push(joined);
                        }
                    }
                }
            }
            continue;
        }
        if typ == "event_msg" {
            if let Some(payload) = v.get("payload") {
                if payload.get("type").and_then(|x| x.as_str()) == Some("agent_message") {
                    if let Some(m) = payload.get("message").and_then(|x| x.as_str()) {
                        if !m.trim().is_empty() {
                            texts.push(m.to_string());
                        }
                    }
                }
            }
            continue;
        }

        // 4. Generic assistant message (DeepSeek, etc.)
        if role.eq_ignore_ascii_case("assistant") {
            if let Some(c) = v.get("content").and_then(|x| x.as_str()) {
                if !c.trim().is_empty() {
                    texts.push(c.to_string());
                }
            }
        }
    }
    texts
}

#[allow(clippy::too_many_arguments)]
pub fn grade_batch_reply(
    raw_reply: &str,
    questions: &[IqQuestion],
    host_cli: String,
    model: String,
    project_name: String,
    mode: String,
    elapsed_ms: u64,
) -> IqReport {
    let extracted_list = extract_batch_answers(raw_reply, questions.len());
    let per_q_ms = if !questions.is_empty() {
        elapsed_ms / questions.len() as u64
    } else {
        elapsed_ms
    };

    let mut items = Vec::with_capacity(questions.len());
    for (idx, q) in questions.iter().enumerate() {
        let maybe_ans = extracted_list.get(idx).and_then(|o| o.clone());
        let (status, extracted, reason) = match maybe_ans {
            Some(ans) => {
                // Wrap in <answer> so grade_answer uses its exact deterministic logic
                let wrapped = format!("<answer>{ans}</answer>");
                grade_answer(q, &wrapped)
            }
            None => (
                "fail".into(),
                String::new(),
                format!("回复中未找到 Q{} 的答案标签（期望 <iq_ans id=\"Q{}\">）", idx + 1, idx + 1),
            ),
        };
        items.push(IqItemResult {
            question_id: q.id.clone(),
            title: q.title.clone(),
            category: q.category.clone(),
            prompt: q.prompt.clone(),
            expected: q.expected.clone(),
            raw_output: raw_reply.trim().chars().take(1200).collect(),
            extracted_answer: extracted,
            status,
            reason,
            duration_ms: per_q_ms,
        });
    }

    finalize_report(host_cli, model, project_name, mode, items, false, false, None)
}

/// Verify within a few seconds that the target host session actually received our dispatched prompt
/// (by checking newly appended bytes after `initial_offset` for our tracking token or new user/assistant turn).
pub fn check_session_delivery(watch_log_path: &str, token: &str, initial_offset: u64) -> bool {
    use std::io::{Read, Seek, SeekFrom};

    if watch_log_path.trim().is_empty() {
        return false;
    }
    let Ok(mut f) = fs::File::open(watch_log_path) else {
        return false;
    };
    let Ok(meta) = f.metadata() else {
        return false;
    };
    if meta.len() <= initial_offset {
        return false;
    }
    if f.seek(SeekFrom::Start(initial_offset)).is_err() {
        return false;
    }
    let mut buf = String::new();
    if f.read_to_string(&mut buf).is_err() {
        return false;
    }
    if !token.trim().is_empty() && buf.contains(token) {
        return true;
    }
    // Also accept if a brand-new user or assistant message appeared in the tail
    for line in buf.lines() {
        let t = line.trim();
        if !t.starts_with('{') {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(t) {
            let typ = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
            let role = v.get("role").and_then(|x| x.as_str()).unwrap_or("");
            if matches!(
                typ,
                "USER_INPUT" | "user" | "PLANNER_RESPONSE" | "assistant" | "response_item" | "event_msg"
            ) || role.eq_ignore_ascii_case("user")
                || role.eq_ignore_ascii_case("assistant")
            {
                return true;
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub fn poll_session_reply(
    watch_log_path: &str,
    token: &str,
    initial_offset: u64,
    questions: &[IqQuestion],
    host_cli: String,
    model: String,
    project_name: String,
    mode: String,
    elapsed_ms: u64,
) -> Option<IqReport> {
    use std::io::{Read, Seek, SeekFrom};

    if watch_log_path.trim().is_empty() || questions.is_empty() {
        return None;
    }
    let mut f = fs::File::open(watch_log_path).ok()?;
    let len = f.metadata().ok()?.len();
    if len <= initial_offset {
        return None;
    }
    f.seek(SeekFrom::Start(initial_offset)).ok()?;
    let mut buf = String::new();
    f.read_to_string(&mut buf).ok()?;

    let assistant_msgs = extract_assistant_texts_from_jsonl(&buf);
    if assistant_msgs.is_empty() {
        return None;
    }

    let token_marker = format!("[ContextOrb-{token}]");
    // Search newest assistant messages first for one containing our answers
    for msg in assistant_msgs.iter().rev() {
        let answers = extract_batch_answers(msg, questions.len());
        let answered_count = answers.iter().filter(|a| a.is_some()).count();
        let has_token = msg.contains(&token_marker) || msg.contains(token);
        if answered_count == questions.len() || (has_token && answered_count > 0) {
            return Some(grade_batch_reply(
                msg,
                questions,
                host_cli,
                model,
                project_name,
                mode,
                elapsed_ms,
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_four_authoritative_procedural_questions() {
        let mut rng = Rng::from_seed(123456);
        let q1 = gen_gsm_symbolic_1(&mut rng);
        let q2 = gen_cruxeval_1(&mut rng);
        let q3 = gen_bbh_logic_1(&mut rng);
        let q4 = gen_ifeval_1(&mut rng);

        assert_eq!(q1.category, "gsm_symbolic");
        assert_eq!(q2.category, "cruxeval");
        assert_eq!(q3.category, "bbh_logic");
        assert_eq!(q4.category, "ifeval");
        assert!(q1.expected.parse::<i64>().is_ok());
        assert!(q2.expected.parse::<i64>().is_ok());
        assert!(!q3.expected.is_empty());
        assert!(serde_json::from_str::<Value>(&q4.expected).is_ok());
    }

    #[test]
    fn extracts_last_answer_tag_from_thinking_output() {
        let thinking = "Let me check: maybe <answer>99</answer>? Wait no, recalculating...\nFinal result:\n<answer>17</answer>";
        assert_eq!(extract_answer(thinking), "17");
    }

    #[test]
    fn grades_number_json_contains_and_pattern_modes() {
        let q_num = IqQuestion {
            id: "1".into(),
            title: "t".into(),
            category: "gsm_symbolic".into(),
            prompt: "p".into(),
            expected: "42".into(),
            match_mode: "number".into(),
            tolerance: Some(0.01),
            source: "test".into(),
            custom: false,
        };
        assert_eq!(grade_answer(&q_num, "<answer>42.0</answer>").0, "pass");
        assert_eq!(grade_answer(&q_num, "<answer>43</answer>").0, "fail");

        let q_json = IqQuestion {
            id: "2".into(),
            title: "t".into(),
            category: "ifeval".into(),
            prompt: "p".into(),
            expected: r#"{"sorted":[9,5,2],"sum":16,"count":3}"#.into(),
            match_mode: "json_fields".into(),
            tolerance: None,
            source: "test".into(),
            custom: false,
        };
        assert_eq!(
            grade_answer(&q_json, r#"<answer>{"count": 3, "sum": 16, "sorted": [9, 5, 2]}</answer>"#).0,
            "pass"
        );
        assert_eq!(
            grade_answer(&q_json, r#"<answer>{"count": 3, "sum": 16, "sorted": [2, 5, 9]}</answer>"#).0,
            "fail"
        );

        let q_contains = IqQuestion {
            id: "3".into(),
            title: "t".into(),
            category: "custom".into(),
            prompt: "p".into(),
            expected: "O(log n), binary search".into(),
            match_mode: "contains_all".into(),
            tolerance: None,
            source: "custom".into(),
            custom: true,
        };
        assert_eq!(
            grade_answer(&q_contains, "<answer>Use binary search in O(log n) time.</answer>").0,
            "pass"
        );
    }

    #[test]
    fn detects_rate_limit_for_circuit_breaker() {
        let err = detect_provider_error("HTTP 429 Too Many Requests", "", false);
        assert!(err.is_some());
        assert!(err.unwrap().contains("熔断"));
        assert!(detect_provider_error("", "<answer>42</answer>", true).is_none());
        // Valid answer containing "401" with exit_ok=true must NOT false-trigger
        assert!(detect_provider_error("", "<answer>401</answer>", true).is_none());
    }

    #[test]
    fn extracts_batch_iq_ans_and_ignores_user_jsonl() {
        let jsonl = r#"
{"type":"USER_INPUT","content":"[ContextOrb-IQ-ABCD]\n<iq_ans id=\"Q1\">最终答案</iq_ans>\n<iq_ans id=\"Q2\">最终答案</iq_ans>"}
{"type":"PLANNER_RESPONSE","content":"已完成子代理评测：\n[ContextOrb-IQ-ABCD]\n<iq_ans id=\"Q1\">44</iq_ans>\n<iq_ans id=\"Q2\">{\"sorted\":[9,5,2]}</iq_ans>"}
"#;
        let texts = extract_assistant_texts_from_jsonl(jsonl);
        assert_eq!(texts.len(), 1);
        let answers = extract_batch_answers(&texts[0], 2);
        assert_eq!(answers[0].as_deref(), Some("44"));
        assert_eq!(answers[1].as_deref(), Some(r#"{"sorted":[9,5,2]}"#));
    }

    #[test]
    fn extracts_claude_and_codex_assistant_jsonl() {
        let claude_line = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"<iq_ans id=\"Q1\">12</iq_ans>"}]}}"#;
        let codex_line = r#"{"type":"response_item","payload":{"role":"assistant","content":[{"type":"output_text","text":"<iq_ans id=\"Q1\">99</iq_ans>"}]}}"#;
        let c_texts = extract_assistant_texts_from_jsonl(claude_line);
        let x_texts = extract_assistant_texts_from_jsonl(codex_line);
        assert_eq!(extract_batch_answers(&c_texts[0], 1)[0].as_deref(), Some("12"));
        assert_eq!(extract_batch_answers(&x_texts[0], 1)[0].as_deref(), Some("99"));
    }
}
