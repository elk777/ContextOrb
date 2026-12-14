# ContextOrb Context-Rot v2 实测报告

测试模式：串行并发 = 1，v1→v4.2 多轮冲突演进 + 10 条客观单测自动判分（满分 100）。

| 家族 | 模型 | 清醒期 (`fresh`) | 高水位 (`bloated`) | 醒脑后 (`compacted`) | Token 节省 | 日期 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| gemini | `gemini-4-carbon` | 100/100 (50.56s) | 100/100 (~262k, 33.82s) | 100/100 (46.14s) | 99.8% | 2026-12-14 |
| gemini | `gemini-4-neon` | 100/100 (32.79s) | 100/100 (~262k, 32.28s) | 100/100 (47.58s) | 99.8% | 2026-12-14 |

![ContextOrb Benchmark Report](./report.png)
