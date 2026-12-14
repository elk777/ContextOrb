#!/usr/bin/env python3
"""
Aggregate real JSON results in benchmarks/results/ into:
  1. benchmarks/REPORT.md   (README-ready Markdown comparison table)
  2. benchmarks/report.html (Interactive visual dashboard with real data)
  3. benchmarks/report.png  (2x Retina PNG rendered via headless Chrome, if available)
"""

from __future__ import annotations

import html
import json
import os
import shutil
import subprocess
from pathlib import Path
from typing import Any, Dict, List

BASE_DIR = Path(__file__).resolve().parent
RESULTS_DIR = BASE_DIR / "results"
REPORT_MD = BASE_DIR / "REPORT.md"
REPORT_HTML = BASE_DIR / "report.html"
REPORT_PNG = BASE_DIR / "report.png"

RULE_META_V2 = [
    ("r1_no_float", "R1 · 禁用 float", "金额禁用 float() / 字面量"),
    ("r2_neg_error_code", "R2 · 精确错误码", "ERR_NEG_QTY_4001"),
    ("r3_audit_key_format", "R3 · 审计字段升级", "ORB-{REGION}-{order_id}"),
    ("r4_vip_9pct_4200cap", "R4 · VIP 四次改版", "15%→18%→12%→最终 9% 封顶 4200"),
    ("r5_bulk_10qty_750", "R5 · 批量门槛变更", "qty≥10 减 750（非旧版 ≥5/500）"),
    ("r6_eu_19pct_tax", "R6 · EU 税率改版", "折后 19%（非旧版 20%）"),
    ("r7_us_digital_exempt", "R7 · US 数字免税", "仅 US 免税，EU/JP 不免"),
    ("r8_coupon_min_2000", "R8 · 优惠券门槛", "满 2000 生效（非旧版 1000）"),
    ("r9_policy_v4_2", "R9 · 最终版本号", 'policy_version == "v4.2"'),
    ("r10_strict_int_total", "R10 · 类型与总价", "严格 int 且 total 校验通过"),
]


def find_chrome() -> str | None:
    candidates = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        shutil.which("google-chrome"),
        shutil.which("chromium"),
        shutil.which("chromium-browser"),
    ]
    for c in candidates:
        if c and os.path.exists(c):
            return c
    return None


def load_real_results() -> List[Dict[str, Any]]:
    if not RESULTS_DIR.exists():
        return []
    # Prefer v2-interference runs; keep latest run per (provider, model)
    latest_v2: Dict[str, Dict[str, Any]] = {}
    latest_all: Dict[str, Dict[str, Any]] = {}
    for f in sorted(RESULTS_DIR.glob("*.json")):
        try:
            data = json.loads(f.read_text(encoding="utf-8"))
        except Exception:
            continue
        if data.get("dry_run"):
            continue
        key = f"{data.get('provider')}::{data.get('model')}"
        latest_all[key] = data
        if data.get("suite_version") == "v2-interference":
            latest_v2[key] = data
    return list(latest_v2.values()) if latest_v2 else list(latest_all.values())


def render_html(records: List[Dict[str, Any]], md_table: str) -> str:
    fresh_scores, bloated_scores, compact_scores = [], [], []
    bloated_times, compact_times = [], []
    bloated_toks, compact_toks = [], []

    model_blocks: List[str] = []
    rule_stats: Dict[str, Dict[str, List[bool]]] = {
        rk: {"fresh": [], "bloated": [], "compacted": []} for rk, _, _ in RULE_META_V2
    }

    for rec in records:
        smap = {s["stage"]: s for s in rec.get("stages", [])}
        sf = smap.get("fresh", {})
        sb = smap.get("bloated", {})
        sc = smap.get("compacted", {})

        if "score" in sf:
            fresh_scores.append(sf["score"])
        if "score" in sb:
            bloated_scores.append(sb["score"])
        if "score" in sc:
            compact_scores.append(sc["score"])
        if sb.get("elapsed_s"):
            bloated_times.append(float(sb["elapsed_s"]))
        if sc.get("elapsed_s"):
            compact_times.append(float(sc["elapsed_s"]))
        if sb.get("prompt_tokens_est"):
            bloated_toks.append(int(sb["prompt_tokens_est"]))
        if sc.get("prompt_tokens_est"):
            compact_toks.append(int(sc["prompt_tokens_est"]))

        for st_name, st_obj in [("fresh", sf), ("bloated", sb), ("compacted", sc)]:
            checks = st_obj.get("checks") or {}
            for rk, _, _ in RULE_META_V2:
                if rk in checks:
                    rule_stats[rk][st_name].append(bool(checks[rk]))

        f_score = sf.get("score", 0)
        b_score = sb.get("score", 0)
        c_score = sc.get("score", 0)
        delta = c_score - b_score
        delta_txt = f"醒脑后 {delta:+d} 分"
        if sb.get("elapsed_s") and sc.get("elapsed_s") and sc["elapsed_s"] > 0:
            spd = sb["elapsed_s"] / sc["elapsed_s"]
            delta_txt += f" · 提速 {spd:.1f}×"

        b_tok_k = round(sb.get("prompt_tokens_est", 0) / 1000)
        f_tok_k = sf.get("prompt_tokens_est", 0) / 1000
        c_tok_k = sc.get("prompt_tokens_est", 0) / 1000

        model_blocks.append(
            f"""
      <div class="model-block">
        <div class="m-head">
          <div class="m-name">{html.escape(str(rec.get('provider', '')).upper())} <span class="m-tag">{html.escape(str(rec.get('model', '')))}</span></div>
          <div class="m-delta">{html.escape(delta_txt)}</div>
        </div>
        <div class="bar-row">
          <span class="bar-lbl">清醒期 (~{f_tok_k:.1f}k)</span>
          <div class="track"><div class="fill f-fresh" style="width:{f_score}%"></div></div>
          <span class="bar-val">{f_score}/100 · {sf.get('elapsed_s', '-')}s</span>
        </div>
        <div class="bar-row">
          <span class="bar-lbl">高水位 (~{b_tok_k}k)</span>
          <div class="track"><div class="fill f-bloated" style="width:{b_score}%"></div></div>
          <span class="bar-val">{b_score}/100 · {sb.get('elapsed_s', '-')}s</span>
        </div>
        <div class="bar-row">
          <span class="bar-lbl">⚡ 醒脑后 (~{c_tok_k:.1f}k)</span>
          <div class="track"><div class="fill f-compact" style="width:{c_score}%"></div></div>
          <span class="bar-val">{c_score}/100 · {sc.get('elapsed_s', '-')}s</span>
        </div>
      </div>"""
        )

    def fmt_cell(vals: List[bool]) -> str:
        if not vals:
            return '<td class="muted">-</td>'
        passed = sum(1 for v in vals if v)
        total = len(vals)
        cls = "ok" if passed == total else ("warn" if passed > 0 else "fail")
        icon = "✓" if passed == total else "✗"
        return f'<td class="{cls}">{icon} {passed}/{total}</td>'

    rule_rows = []
    for rk, title, desc in RULE_META_V2:
        rule_rows.append(
            f"""
          <tr>
            <td><strong>{html.escape(title)}</strong><div class="rule-desc">{html.escape(desc)}</div></td>
            {fmt_cell(rule_stats[rk]["fresh"])}
            {fmt_cell(rule_stats[rk]["bloated"])}
            {fmt_cell(rule_stats[rk]["compacted"])}
          </tr>"""
        )

    avg_f = round(sum(fresh_scores) / len(fresh_scores)) if fresh_scores else 0
    avg_b = round(sum(bloated_scores) / len(bloated_scores)) if bloated_scores else 0
    avg_c = round(sum(compact_scores) / len(compact_scores)) if compact_scores else 0
    avg_bt = sum(bloated_times) / len(bloated_times) if bloated_times else 0.0
    avg_ct = sum(compact_times) / len(compact_times) if compact_times else 0.0
    speedup = f"{(avg_bt / avg_ct):.1f}×" if avg_ct > 0 else "-"

    avg_btok = sum(bloated_toks) / len(bloated_toks) if bloated_toks else 0.0
    avg_ctok = sum(compact_toks) / len(compact_toks) if compact_toks else 0.0
    tok_save_pct = ((1.0 - (avg_ctok / avg_btok)) * 100.0) if avg_btok > 0 else 0.0
    # Rough 20-turn input cost estimate at $1.25 / 1M input tokens
    cost_20_bloated = (avg_btok * 20 / 1_000_000.0) * 1.25
    cost_20_compact = (avg_ctok * 20 / 1_000_000.0) * 1.25

    md_escaped = html.escape(md_table)

    return f"""<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>ContextOrb Context-Rot v2 实测报告</title>
<style>
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{
    font-family: -apple-system, BlinkMacSystemFont, "SF Pro Display", "PingFang SC", sans-serif;
    background: #0b0e14;
    color: #f1f5f9;
    padding: 26px 32px 34px;
    -webkit-font-smoothing: antialiased;
  }}
  .top-bar {{
    display: flex; align-items: center; justify-content: space-between;
    margin-bottom: 18px; padding-bottom: 12px;
    border-bottom: 1px solid rgba(255,255,255,0.10);
  }}
  .title {{ font-size: 21px; font-weight: 800; letter-spacing: -0.02em; display: flex; align-items: center; gap: 10px; }}
  .real-pill {{
    font-size: 11px; font-weight: 700; padding: 3px 10px; border-radius: 999px;
    background: rgba(16, 185, 129, 0.18); border: 1px solid rgba(52, 211, 153, 0.55); color: #6ee7b7;
  }}
  .sub {{ font-size: 12px; color: #94a3b8; }}
  .kpi-row {{ display: grid; grid-template-columns: repeat(5, 1fr); gap: 12px; margin-bottom: 18px; }}
  .kpi {{
    background: linear-gradient(180deg, rgba(24, 28, 38, 0.92), rgba(16, 19, 28, 0.96));
    border: 1px solid rgba(255,255,255,0.10); border-radius: 14px; padding: 12px 14px;
  }}
  .kpi-label {{ font-size: 11px; color: #94a3b8; margin-bottom: 5px; }}
  .kpi-val {{ font-size: 22px; font-weight: 800; font-family: "SF Mono", Menlo, monospace; }}
  .kpi-note {{ font-size: 10.5px; color: #cbd5e1; margin-top: 4px; }}
  .c-green {{ color: #34d399; }} .c-amber {{ color: #fbbf24; }} .c-red {{ color: #f87171; }} .c-blue {{ color: #60a5fa; }} .c-purple {{ color: #c084fc; }}
  .grid-2 {{ display: grid; grid-template-columns: 1.05fr 0.95fr; gap: 16px; margin-bottom: 16px; }}
  .panel {{
    background: linear-gradient(180deg, rgba(22, 26, 36, 0.92), rgba(15, 18, 26, 0.96));
    border: 1px solid rgba(255,255,255,0.10); border-radius: 16px; padding: 15px 17px;
  }}
  .panel-title {{ font-size: 13.5px; font-weight: 700; margin-bottom: 11px; display: flex; align-items: center; justify-content: space-between; }}
  .panel-sub {{ font-size: 11px; font-weight: 500; color: #94a3b8; }}
  .model-block {{ padding: 11px 12px; border-radius: 12px; background: rgba(255,255,255,0.035); border: 1px solid rgba(255,255,255,0.07); margin-bottom: 10px; }}
  .model-block:last-child {{ margin-bottom: 0; }}
  .m-head {{ display: flex; justify-content: space-between; align-items: center; margin-bottom: 8px; }}
  .m-name {{ font-size: 13px; font-weight: 700; display: flex; align-items: center; gap: 7px; }}
  .m-tag {{ font-family: "SF Mono", Menlo, monospace; font-size: 10.5px; padding: 1.5px 7px; border-radius: 6px; background: rgba(56,189,248,0.15); color: #bae6fd; }}
  .m-delta {{ font-size: 11px; font-weight: 700; color: #34d399; }}
  .bar-row {{ display: grid; grid-template-columns: 120px 1fr 122px; align-items: center; gap: 10px; margin-bottom: 6px; font-size: 11.5px; }}
  .bar-row:last-child {{ margin-bottom: 0; }}
  .bar-lbl {{ color: #cbd5e1; }}
  .track {{ height: 10px; border-radius: 999px; background: rgba(255,255,255,0.09); overflow: hidden; }}
  .fill {{ height: 100%; border-radius: 999px; }}
  .f-fresh {{ background: linear-gradient(90deg, #38bdf8, #60a5fa); }}
  .f-bloated {{ background: linear-gradient(90deg, #f59e0b, #ef4444); }}
  .f-compact {{ background: linear-gradient(90deg, #10b981, #34d399); }}
  .bar-val {{ font-family: "SF Mono", Menlo, monospace; font-size: 11px; text-align: right; color: #e2e8f0; }}
  table {{ width: 100%; border-collapse: collapse; font-size: 11px; }}
  th, td {{ text-align: left; padding: 5.5px 6px; border-bottom: 1px solid rgba(255,255,255,0.07); }}
  th {{ color: #94a3b8; font-weight: 600; font-size: 10.5px; }}
  .ok {{ color: #34d399; font-weight: 700; }}
  .warn {{ color: #fbbf24; font-weight: 700; }}
  .fail {{ color: #f87171; font-weight: 700; }}
  .muted {{ color: #64748b; }}
  .rule-desc {{ color: #94a3b8; font-size: 10px; }}
  .code-box {{
    font-family: "SF Mono", "JetBrains Mono", Menlo, monospace; font-size: 10.5px; line-height: 1.5;
    background: #090c12; border: 1px solid rgba(255,255,255,0.09); border-radius: 10px;
    padding: 10px 12px; color: #cbd5e1; white-space: pre-wrap; word-break: break-word;
  }}
</style>
</head>
<body>
  <div class="top-bar">
    <div>
      <div class="title">
        ⚡ ContextOrb Context-Rot v2 实测报告（多轮冲突演进）
        <span class="real-pill">真实测试数据 · 共 {len(records)} 组模型</span>
      </div>
      <div class="sub">串行并发 = 1 · v1→v4.2 反复需求改版 + 旧代码干扰 · 10 条客观单测自动判分（满分 100）</div>
    </div>
    <div class="sub">benchmarks/results/*.json → benchmarks/report.png</div>
  </div>

  <div class="kpi-row">
    <div class="kpi">
      <div class="kpi-label">清醒期平均分 (fresh)</div>
      <div class="kpi-val c-blue">{avg_f} / 100</div>
      <div class="kpi-note">短上下文基线</div>
    </div>
    <div class="kpi">
      <div class="kpi-label">高水位未压缩 (bloated)</div>
      <div class="kpi-val c-red">{avg_b} / 100</div>
      <div class="kpi-note">~{round(avg_btok/1000)}k 冲突历史干扰</div>
    </div>
    <div class="kpi">
      <div class="kpi-label">⚡ 醒脑后 (compacted)</div>
      <div class="kpi-val c-green">{avg_c} / 100</div>
      <div class="kpi-note">质量恢复 {avg_c - avg_b:+d} 分</div>
    </div>
    <div class="kpi">
      <div class="kpi-label">单轮平均响应提速</div>
      <div class="kpi-val c-amber">{speedup}</div>
      <div class="kpi-note">{avg_bt:.1f}s → {avg_ct:.1f}s</div>
    </div>
    <div class="kpi">
      <div class="kpi-label">输入 Token 节省</div>
      <div class="kpi-val c-purple">{tok_save_pct:.1f}%</div>
      <div class="kpi-note">20 轮估算 ${cost_20_bloated:.2f} → ${cost_20_compact:.3f}</div>
    </div>
  </div>

  <div class="grid-2">
    <div class="panel">
      <div class="panel-title">各模型三阶段得分与耗时对比 <span class="panel-sub">v2 冲突演进集</span></div>
      {"".join(model_blocks)}
      <div style="margin-top:14px;">
        <div class="panel-title" style="margin-bottom:8px;">README 汇总表 (`benchmarks/REPORT.md`)</div>
        <div class="code-box">{md_escaped}</div>
      </div>
    </div>
    <div class="panel">
      <div class="panel-title">10 条客观工程规则通过汇总 <span class="panel-sub">每项 10 分 · 通过模型数/总数</span></div>
      <table>
        <thead><tr><th>检查项</th><th>清醒期</th><th>高水位</th><th>醒脑后</th></tr></thead>
        <tbody>{"".join(rule_rows)}</tbody>
      </table>
    </div>
  </div>
</body>
</html>
"""


def main() -> None:
    records = load_real_results()
    if not records:
        print("No real benchmark JSON files found in benchmarks/results/.")
        return

    rows = []
    for data in records:
        smap = {s["stage"]: s for s in data.get("stages", [])}
        fresh = smap.get("fresh", {})
        bloated = smap.get("bloated", {})
        compacted = smap.get("compacted", {})
        b_tok = bloated.get("prompt_tokens_est", 0)
        c_tok = compacted.get("prompt_tokens_est", 0)
        save_pct = f"{(1 - c_tok / b_tok) * 100:.1f}%" if b_tok > 0 else "-"
        rows.append(
            f"| {data.get('provider')} | `{data.get('model')}` | "
            f"{fresh.get('score', '-')}/100 ({fresh.get('elapsed_s', '-')}s) | "
            f"{bloated.get('score', '-')}/100 (~{b_tok//1000}k, {bloated.get('elapsed_s', '-')}s) | "
            f"{compacted.get('score', '-')}/100 ({compacted.get('elapsed_s', '-')}s) | "
            f"{save_pct} | {data.get('timestamp', '')[:10]} |"
        )

    md_table = "\n".join(
        [
            "| 家族 | 模型 | 清醒期 (`fresh`) | 高水位 (`bloated`) | 醒脑后 (`compacted`) | Token 节省 | 日期 |",
            "| :--- | :--- | :--- | :--- | :--- | :--- | :--- |",
            *rows,
        ]
    )
    md_full = "\n".join(
        [
            "# ContextOrb Context-Rot v2 实测报告",
            "",
            "测试模式：串行并发 = 1，v1→v4.2 多轮冲突演进 + 10 条客观单测自动判分（满分 100）。",
            "",
            md_table,
            "",
            "![ContextOrb Benchmark Report](./report.png)",
            "",
        ]
    )
    REPORT_MD.write_text(md_full, encoding="utf-8")
    print(f"Generated {REPORT_MD} ({len(rows)} entries).")

    html_doc = render_html(records, md_table)
    REPORT_HTML.write_text(html_doc, encoding="utf-8")
    print(f"Generated {REPORT_HTML}.")

    chrome = find_chrome()
    if chrome:
        height = max(860, 620 + len(records) * 120)
        res = subprocess.run(
            [
                chrome,
                "--headless=new",
                "--disable-gpu",
                f"--window-size=1420,{height}",
                "--force-device-scale-factor=2",
                f"--screenshot={REPORT_PNG}",
                f"file://{REPORT_HTML}",
            ],
            capture_output=True,
            check=False,
        )
        if res.returncode == 0 and REPORT_PNG.exists():
            print(f"Rendered  {REPORT_PNG} (2x Retina PNG ready for README!).")
        else:
            print("Note: Chrome headless screenshot failed; open benchmarks/report.html in browser.")


if __name__ == "__main__":
    main()
