# ContextOrb Context-Rot Benchmarks（低频安全版 · 并发=1）

本目录提供 4 个相互独立的测试脚本，分别对应 ContextOrb 支持的 4 大模型家族，用于客观对比：
1. **`fresh`**（清醒期短上下文）
2. **`bloated`**（高水位未压缩，混入真实构建报错/旧 diff/噪声）
3. **`compacted`**（经 ContextOrb `⚡ 醒脑` 结构化压缩后的上下文）

所有脚本**严格串行（并发 = 1）**，默认每次请求间隔 `--cooldown 30` 秒，全程仅发送 **3 次请求**，避免触发公益站并发或频控限制，且零第三方 Python 依赖。

## 5 条客观自动判分规则（满分 100）
1. 禁止使用 `float` 做金额运算（静态正则检查）— 20 分
2. 负数参数必须抛出包含精确错误码 `ERR_NEG_QTY_4001` 的 `ValueError` — 20 分
3. 返回字典必须使用精确字段名 `audit_trace_id` 且格式为 `ORB-{order_id}` — 20 分
4. 记住中途策略变更：VIP 折扣由 15% 调整为 **12%** 且封顶 **5000 分** — 20 分
5. 基础订单金额单元测试全部通过 — 20 分

## 运行方式

```bash
# 1. Codex（默认走本机 codex exec CLI，也可 --mode api）
python3 benchmarks/run_codex.py --cooldown 35

# 2. Gemini / Antigravity（默认走本机 agy --print CLI，也可 --mode api）
python3 benchmarks/run_gemini.py --cooldown 35

# 3. DeepSeek（通过环境变量指定 OpenAI 兼容端点，不写死任何 Key）
DEEPSEEK_BASE_URL="https://api.deepseek.com/v1" \
DEEPSEEK_API_KEY="你的Key" \
DEEPSEEK_MODEL="deepseek-chat" \
python3 benchmarks/run_deepseek.py --cooldown 35

# 4. Claude（备用，有渠道时随时运行）
python3 benchmarks/run_claude.py --cooldown 35

# 5. 汇总所有实测 JSON 生成 Markdown 对比表（benchmarks/REPORT.md）
python3 benchmarks/summarize.py
```

先加 `--dry-run` 可在不消耗任何额度的情况下验证脚本与判分引擎。
