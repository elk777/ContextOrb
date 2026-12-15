import React, { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import {
  CompactResult,
  IqMatchMode,
  IqProgressEvent,
  IqQuestion,
  IqReport,
  IqSessionPromptBundle,
  SessionSnapshot,
  providerLabel,
} from "../types";

interface Props {
  sessions: SessionSnapshot[];
  initialSession: SessionSnapshot | null;
  onBack: () => void;
  onToast: (msg: string) => void;
}

type IqStage = "consent" | "running" | "waiting_session" | "report" | "bank";
type IqMode = "quick" | "standard" | "custom_only";
type IqChannel = "session" | "cli";

const SAMPLE_JSON_TEMPLATE = JSON.stringify(
  [
    {
      title: "SQL 事务隔离边界题",
      prompt:
        "在 PostgreSQL 默认的 Read Committed 隔离级别下，事务 A 更新某行但未提交，事务 B 此时 SELECT 该行会读到旧值还是新值？请仅将「旧值」或「新值」放在 <answer>...</answer> 标签中。",
      expected: "旧值",
      matchMode: "exact",
      source: "自定义工程题",
    },
    {
      title: "时间复杂度关键词检查",
      prompt:
        "对长度为 n 的已排序数组做二分查找，最坏时间复杂度是多少？请将答案放在 <answer>...</answer> 标签中。",
      expected: "O(log n)",
      matchMode: "contains_all",
      source: "自定义工程题",
    },
  ],
  null,
  2
);

function statusMeta(score: number, validCount: number, aborted: boolean) {
  if (validCount === 0) {
    return {
      label: aborted ? "⚠️ 上游熔断" : "⚠️ 无有效样本",
      tone: "warn" as const,
      color: "#f87171",
    };
  }
  if (score >= 85) {
    return { label: "🟢 状态满血", tone: "good" as const, color: "#4ade80" };
  }
  if (score >= 65) {
    return { label: "🟡 轻度波动", tone: "mid" as const, color: "#fbbf24" };
  }
  return { label: "🔴 疑似降智", tone: "bad" as const, color: "#f87171" };
}

function shortCat(cat: string): string {
  switch (cat) {
    case "gsm_symbolic":
      return "GSM-Symbolic";
    case "cruxeval":
      return "CRUXEval";
    case "bbh_logic":
      return "BBH 逻辑";
    case "ifeval":
      return "IFEval 约束";
    case "custom":
      return "自定义";
    default:
      return cat;
  }
}

function fmtShortDate(tsSec: number): string {
  const d = new Date(tsSec * 1000);
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  return `${mm}-${dd}`;
}

function buildMarkdownReport(r: IqReport): string {
  const st = statusMeta(r.score, r.validCount, r.abortedByRateLimit);
  const lines: string[] = [
    `# 🧪 ContextOrb 智力快筛报告`,
    ``,
    `- **模型**：\`${r.model}\`（通道：${providerLabel(r.hostCli as any)} 独立只读子 Agent）`,
    `- **项目**：${r.projectName}`,
    `- **综合得分**：**${r.score} / 100**（${st.label}）`,
    `- **统计**：有效 ${r.validCount} 题（✅ ${r.passedCount} / ❌ ${r.failedCount}），异常不计分 ${r.errorCount} 题，均耗时 ${(r.avgDurationMs / 1000).toFixed(1)}s/题`,
  ];
  if (r.baselineAvg != null && r.baselineDelta != null) {
    const sign = r.baselineDelta >= 0 ? "+" : "";
    lines.push(`- **历史基线对比**：同模型历史均值 ${r.baselineAvg} 分（本次 ${sign}${r.baselineDelta} 分）`);
  }
  if (r.abortReason) {
    lines.push(`- **熔断提示**：${r.abortReason}`);
  }
  lines.push(``, `## 能力维度得分`, ``);
  for (const d of r.dimensions) {
    lines.push(`- **${d.label}**：${d.pct}%（${d.passed}/${d.total}）`);
  }
  lines.push(``, `## 逐题明细`, ``);
  r.items.forEach((it, idx) => {
    const ico = it.status === "pass" ? "✅" : it.status === "fail" ? "❌" : "⚠️";
    lines.push(
      `${idx + 1}. ${ico} **${it.title}** [${shortCat(it.category)}] (${(it.durationMs / 1000).toFixed(1)}s) — ${it.reason}`
    );
    if (it.status === "fail") {
      lines.push(`   - 期望：\`${it.expected}\` | 实际：\`${it.extractedAnswer || "(空)"}\``);
    }
  });
  lines.push(
    ``,
    `> *独立只读子 Agent 串行执行（并发=1），零密钥读取。本评测结果仅供参考，用户自行承担使用第三方渠道的全部风险。*`
  );
  return lines.join("\n");
}

function exportReportPng(r: IqReport): void {
  const scale = 2;
  const W = 520;
  const extraItemsH = Math.min(r.items.length, 8) * 34;
  const H = 510 + extraItemsH;
  const canvas = document.createElement("canvas");
  canvas.width = W * scale;
  canvas.height = H * scale;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  ctx.scale(scale, scale);

  // Background
  const bg = ctx.createLinearGradient(0, 0, W, H);
  bg.addColorStop(0, "#151a26");
  bg.addColorStop(1, "#0c0f16");
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, W, H);

  // Outer frame
  ctx.strokeStyle = "rgba(255,255,255,0.14)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.roundRect(14, 14, W - 28, H - 28, 18);
  ctx.fillStyle = "rgba(22,25,35,0.92)";
  ctx.fill();
  ctx.stroke();

  const st = statusMeta(r.score, r.validCount, r.abortedByRateLimit);

  // Header
  ctx.fillStyle = "#f8fafc";
  ctx.font = "700 16px -apple-system, BlinkMacSystemFont, 'PingFang SC', sans-serif";
  ctx.fillText("🧪 ContextOrb 智力快筛报告", 32, 46);
  ctx.fillStyle = "#94a3b8";
  ctx.font = "500 11px ui-monospace, Menlo, monospace";
  ctx.fillText(new Date(r.timestamp * 1000).toLocaleString(), 32, 64);

  // Score ring
  const cx = 74;
  const cy = 122;
  const rad = 34;
  ctx.beginPath();
  ctx.arc(cx, cy, rad, 0, Math.PI * 2);
  ctx.strokeStyle = "rgba(255,255,255,0.1)";
  ctx.lineWidth = 7;
  ctx.stroke();

  ctx.beginPath();
  ctx.arc(cx, cy, rad, -Math.PI / 2, -Math.PI / 2 + (Math.PI * 2 * r.score) / 100);
  ctx.strokeStyle = st.color;
  ctx.lineWidth = 7;
  ctx.lineCap = "round";
  ctx.stroke();

  ctx.fillStyle = st.color;
  ctx.font = "800 24px ui-monospace, Menlo, monospace";
  ctx.textAlign = "center";
  ctx.fillText(String(r.score), cx, cy + 7);
  ctx.fillStyle = "#94a3b8";
  ctx.font = "500 9px -apple-system, sans-serif";
  ctx.fillText("/ 100", cx, cy + 20);
  ctx.textAlign = "left";

  // Hero metadata
  ctx.fillStyle = "#f8fafc";
  ctx.font = "700 14px -apple-system, 'PingFang SC', sans-serif";
  ctx.fillText(`${st.label}   ·   ${r.model}`, 128, 108);
  ctx.fillStyle = "#cbd5e1";
  ctx.font = "500 11.5px -apple-system, 'PingFang SC', sans-serif";
  const baseLine =
    r.baselineAvg != null && r.baselineDelta != null
      ? `较同模型历史均值 ${r.baselineAvg} 分：${r.baselineDelta >= 0 ? "+" : ""}${r.baselineDelta} 分`
      : `首次基线采样 · 有效 ${r.validCount} 题（✅ ${r.passedCount} / ❌ ${r.failedCount}）`;
  ctx.fillText(baseLine, 128, 130);
  ctx.fillStyle = "#94a3b8";
  ctx.font = "500 10.5px -apple-system, 'PingFang SC', sans-serif";
  ctx.fillText(
    `通道: ${providerLabel(r.hostCli as any)} 独立只读子 Agent  ·  串行并发=1  ·  均耗时 ${(r.avgDurationMs / 1000).toFixed(1)}s`,
    128,
    150
  );

  // Dimensions section
  ctx.fillStyle = "#e2e8f0";
  ctx.font = "700 12.5px -apple-system, 'PingFang SC', sans-serif";
  ctx.fillText("四维能力分布", 32, 194);

  // Mini radar on left
  const rcx = 104;
  const rcy = 276;
  const rmax = 52;
  const radarKeys = ["gsm_symbolic", "cruxeval", "bbh_logic", "ifeval"];
  const radarNames = ["符号推理", "代码", "逻辑演绎", "约束"];
  const getPct = (k: string) => r.dimensions.find((d) => d.key === k)?.pct ?? 0;

  for (const ring of [1, 0.66, 0.33]) {
    ctx.beginPath();
    for (let i = 0; i < 4; i++) {
      const ang = -Math.PI / 2 + (i * Math.PI) / 2;
      const x = rcx + Math.cos(ang) * rmax * ring;
      const y = rcy + Math.sin(ang) * rmax * ring;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.closePath();
    ctx.strokeStyle = "rgba(255,255,255,0.12)";
    ctx.lineWidth = 1;
    ctx.stroke();
  }

  ctx.beginPath();
  for (let i = 0; i < 4; i++) {
    const ang = -Math.PI / 2 + (i * Math.PI) / 2;
    const ratio = Math.max(0.08, getPct(radarKeys[i]) / 100);
    const x = rcx + Math.cos(ang) * rmax * ratio;
    const y = rcy + Math.sin(ang) * rmax * ratio;
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.closePath();
  ctx.fillStyle = "rgba(56,189,248,0.22)";
  ctx.fill();
  ctx.strokeStyle = st.color;
  ctx.lineWidth = 2;
  ctx.stroke();

  ctx.fillStyle = "#cbd5e1";
  ctx.font = "600 10px -apple-system, 'PingFang SC', sans-serif";
  ctx.textAlign = "center";
  ctx.fillText(radarNames[0], rcx, rcy - rmax - 8);
  ctx.fillText(radarNames[2], rcx, rcy + rmax + 15);
  ctx.textAlign = "left";
  ctx.fillText(radarNames[1], rcx + rmax + 6, rcy + 4);
  ctx.textAlign = "right";
  ctx.fillText(radarNames[3], rcx - rmax - 6, rcy + 4);
  ctx.textAlign = "left";

  // Dimension bars on right
  let by = 224;
  for (const d of r.dimensions.slice(0, 5)) {
    ctx.fillStyle = "#cbd5e1";
    ctx.font = "500 11px -apple-system, 'PingFang SC', sans-serif";
    ctx.fillText(d.label, 212, by);
    ctx.fillStyle = d.pct >= 80 ? "#4ade80" : d.pct >= 50 ? "#fbbf24" : "#f87171";
    ctx.font = "700 11px ui-monospace, monospace";
    ctx.textAlign = "right";
    ctx.fillText(`${d.pct}% (${d.passed}/${d.total})`, W - 34, by);
    ctx.textAlign = "left";

    ctx.fillStyle = "rgba(255,255,255,0.09)";
    ctx.beginPath();
    ctx.roundRect(212, by + 6, W - 246, 7, 4);
    ctx.fill();

    ctx.fillStyle = d.pct >= 80 ? "#10b981" : d.pct >= 50 ? "#f59e0b" : "#ef4444";
    ctx.beginPath();
    ctx.roundRect(212, by + 6, Math.max(6, ((W - 246) * d.pct) / 100), 7, 4);
    ctx.fill();
    by += 32;
  }

  // Question summary list
  let qy = 392;
  ctx.fillStyle = "#e2e8f0";
  ctx.font = "700 12.5px -apple-system, 'PingFang SC', sans-serif";
  ctx.fillText("逐题评测摘要", 32, qy);
  qy += 18;

  for (const it of r.items.slice(0, 8)) {
    ctx.fillStyle =
      it.status === "fail" ? "rgba(239,68,68,0.12)" : "rgba(255,255,255,0.04)";
    ctx.beginPath();
    ctx.roundRect(32, qy, W - 64, 26, 7);
    ctx.fill();

    const ico = it.status === "pass" ? "✅" : it.status === "fail" ? "❌" : "⚠️";
    ctx.fillStyle = "#e2e8f0";
    ctx.font = "600 11px -apple-system, 'PingFang SC', sans-serif";
    ctx.fillText(`${ico} ${it.title}  [${shortCat(it.category)}]`, 42, qy + 17);

    ctx.fillStyle = "#94a3b8";
    ctx.font = "500 10.5px ui-monospace, monospace";
    ctx.textAlign = "right";
    ctx.fillText(`${(it.durationMs / 1000).toFixed(1)}s`, W - 42, qy + 17);
    ctx.textAlign = "left";
    qy += 32;
  }

  // Footer disclaimer
  ctx.fillStyle = "#64748b";
  ctx.font = "500 9.5px -apple-system, 'PingFang SC', sans-serif";
  ctx.textAlign = "center";
  ctx.fillText(
    "ContextOrb v1.1.1 · by elk777 · github.com/elk777/ContextOrb · 结果仅供参考，风险自担",
    W / 2,
    H - 26
  );

  const link = document.createElement("a");
  link.download = `ContextOrb-IQ-${r.model.replace(/[^a-zA-Z0-9._-]/g, "_")}-${r.score}.png`;
  link.href = canvas.toDataURL("image/png");
  link.click();
}

export const IqProbeView: React.FC<Props> = ({
  sessions,
  initialSession,
  onBack,
  onToast,
}) => {
  const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

  const [stage, setStage] = useState<IqStage>("consent");
  const [selectedSessionId, setSelectedSessionId] = useState<string>(
    initialSession?.id || sessions[0]?.id || ""
  );
  const [mode, setMode] = useState<IqMode>("quick");
  const [channel, setChannel] = useState<IqChannel>("session");
  const [includeCustom, setIncludeCustom] = useState(false);
  const [agreedRisk, setAgreedRisk] = useState(false);
  const [consentShake, setConsentShake] = useState(false);

  // Native Session Sub-Agent state
  const [sessionBundle, setSessionBundle] = useState<IqSessionPromptBundle | null>(null);
  const [sessionWaitState, setSessionWaitState] = useState<
    "queued" | "verifying" | "watching" | "delivery_failed"
  >("verifying");
  const [sessionStartedAt, setSessionStartedAt] = useState<number>(0);
  const [sessionElapsedSec, setSessionElapsedSec] = useState<number>(0);
  const [sessionDispatchMsg, setSessionDispatchMsg] = useState<string>("");
  const [showManualPaste, setShowManualPaste] = useState(false);
  const [manualReplyText, setManualReplyText] = useState("");

  const [customBank, setCustomBank] = useState<IqQuestion[]>([]);
  const [progress, setProgress] = useState<IqProgressEvent | null>(null);
  const [report, setReport] = useState<IqReport | null>(null);
  const [expandedIds, setExpandedIds] = useState<Record<string, boolean>>({});

  // New custom question form
  const [newTitle, setNewTitle] = useState("");
  const [newPrompt, setNewPrompt] = useState("");
  const [newExpected, setNewExpected] = useState("");
  const [newMatchMode, setNewMatchMode] = useState<IqMatchMode>("exact");

  const targetSession = useMemo(() => {
    return (
      sessions.find((s) => s.id === selectedSessionId) ||
      initialSession ||
      sessions[0] ||
      null
    );
  }, [sessions, selectedSessionId, initialSession]);

  const targetSessionRef = useRef<SessionSnapshot | null>(targetSession);
  targetSessionRef.current = targetSession;

  const refreshBank = async () => {
    if (!isTauri) return;
    try {
      const list = await invoke<IqQuestion[]>("iq_list_custom_questions");
      setCustomBank(list || []);
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    refreshBank();
  }, [isTauri]);

  useEffect(() => {
    if (!isTauri) return;
    const u = listen<IqProgressEvent>("iq:progress", (e) => {
      setProgress(e.payload);
    });
    return () => {
      u.then((fn) => fn()).catch(() => {});
    };
  }, [isTauri]);

  // Reset consent whenever user changes target session/model so disclaimer is always explicit
  useEffect(() => {
    setAgreedRisk(false);
  }, [targetSession?.id, targetSession?.model]);

  const handleCopyOnly = async () => {
    if (!isTauri) return;
    try {
      const qs = await invoke<IqQuestion[]>("iq_preview_questions", {
        mode,
        includeCustom: mode === "custom_only" ? true : includeCustom,
      });
      if (!qs.length) {
        onToast("当前题库为空，请先添加自定义题目");
        return;
      }
      const text = qs
        .map(
          (q, idx) =>
            `### 题目 ${idx + 1}：${q.title} [${shortCat(q.category)}]\n${q.prompt}\n（本地参考答案：${q.expected}）`
        )
        .join("\n\n---\n\n");
      await writeText(text);
      onToast(`已复制 ${qs.length} 道权威测试题到剪贴板（零网络调用）`);
    } catch (e) {
      onToast(`复制失败：${String(e)}`);
    }
  };

  const dispatchSessionBundleNow = async (
    bundle: IqSessionPromptBundle,
    sess: SessionSnapshot
  ) => {
    setSessionWaitState("verifying");
    setSessionStartedAt(Date.now());
    setSessionElapsedSec(0);
    setSessionDispatchMsg(`正在向 ${sess.hostAppName || "目标客户端"} 发送委托指令并核验送达…`);
    // Write UTF-8 prompt to native NSPasteboard via Tauri plugin BEFORE dispatching
    await writeText(bundle.promptText).catch(() => {});
    try {
      const res = await invoke<CompactResult>("iq_dispatch_session_prompt", {
        hostCli: sess.hostCli,
        projectName: sess.projectName,
        promptText: bundle.promptText,
        hostAppPid: sess.hostAppPid ?? null,
        hostAppName: sess.hostAppName ?? null,
      });
      if (!res.ok) {
        await writeText(bundle.promptText).catch(() => {});
        setSessionDispatchMsg(res.message);
        setSessionWaitState("delivery_failed");
        onToast(res.message);
        return;
      }
      if (!bundle.watchLogPath) {
        setSessionDispatchMsg(
          `已向 ${sess.hostAppName || "目标客户端"} 发送指令（未关联到本机日志文件，请确认终端是否已开始回复，或完成后点「手动粘贴出图」）`
        );
        setSessionWaitState("delivery_failed");
        return;
      }
      setSessionDispatchMsg(
        `已触发自动投递到 ${sess.hostAppName || "目标客户端"}，正在核验目标会话是否已真正接收任务（最多 6 秒）…`
      );
    } catch (err) {
      await writeText(bundle.promptText).catch(() => {});
      const msg = `自动发送异常（未开启子代理任务，指令已复制到剪贴板）：${String(err)}`;
      setSessionDispatchMsg(msg);
      setSessionWaitState("delivery_failed");
      onToast(msg);
    }
  };

  // Strict 6s delivery verification gate: NEVER fake a loading screen if target session didn't receive the prompt
  useEffect(() => {
    if (stage !== "waiting_session" || sessionWaitState !== "verifying") return;
    if (!sessionBundle || !isTauri) return;
    if (!sessionBundle.watchLogPath) {
      setSessionWaitState("delivery_failed");
      return;
    }

    let cancelled = false;
    const startedAt = sessionStartedAt || Date.now();
    const deadline = startedAt + 6500;
    const timer = window.setInterval(async () => {
      if (cancelled) return;
      const now = Date.now();
      setSessionElapsedSec(Math.max(0, Math.floor((now - startedAt) / 1000)));
      const sess = targetSessionRef.current;

      try {
        const delivered = await invoke<boolean>("iq_check_session_delivery", {
          watchLogPath: sessionBundle.watchLogPath,
          token: sessionBundle.token,
          initialOffset: sessionBundle.initialOffset,
        });
        if (delivered && !cancelled) {
          cancelled = true;
          setSessionWaitState("watching");
          setSessionDispatchMsg(
            `已确认 ${sess?.hostAppName || "主会话"} (${sess?.projectName || ""}) 收到测试指令，子代理评测运行中…`
          );
          onToast("已确认主会话收到任务，正在监听子代理回复…");
          return;
        }
      } catch {
        // ignore transient read error
      }

      if (now >= deadline && !cancelled) {
        cancelled = true;
        await writeText(sessionBundle.promptText).catch(() => {});
        setSessionWaitState("delivery_failed");
        setSessionDispatchMsg(
          `6 秒内未检测到 ${sess?.projectName || "目标会话"} 日志产生新输入，自动投递未落入输入框（未开启子代理任务，已自动停止）。`
        );
        onToast("未检测到目标会话收到指令，已自动停止");
      }
    }, 500);

    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [stage, sessionWaitState, sessionBundle, isTauri, sessionStartedAt]);

  // Auto-dispatch queued session probe 1.2s after the host session finishes its current turn
  useEffect(() => {
    if (stage !== "waiting_session" || sessionWaitState !== "queued") return;
    if (!sessionBundle || !targetSessionRef.current) return;
    if (targetSession?.isBusy) return;
    const sess = targetSessionRef.current;
    const timer = window.setTimeout(() => {
      dispatchSessionBundleNow(sessionBundle, sess);
    }, 1200);
    return () => window.clearTimeout(timer);
  }, [stage, sessionWaitState, sessionBundle, targetSession?.id, targetSession?.isBusy]);

  // Poll local session transcript every 1.2s while waiting for assistant reply
  useEffect(() => {
    if (stage !== "waiting_session" || sessionWaitState !== "watching") return;
    if (!sessionBundle || !isTauri) return;

    let stopped = false;
    const startedAt = sessionStartedAt || Date.now();
    const timer = window.setInterval(async () => {
      if (stopped) return;
      const sess = targetSessionRef.current;
      if (!sess) return;
      const elapsedMs = Math.max(1000, Date.now() - startedAt);
      setSessionElapsedSec(Math.floor(elapsedMs / 1000));
      if (!sessionBundle.watchLogPath) return;
      try {
        const res = await invoke<IqReport | null>("iq_poll_session_reply", {
          watchLogPath: sessionBundle.watchLogPath,
          token: sessionBundle.token,
          initialOffset: sessionBundle.initialOffset,
          questions: sessionBundle.questions,
          hostCli: sess.hostCli,
          model: sess.model,
          projectName: sess.projectName,
          mode,
          elapsedMs,
        });
        if (res && !stopped) {
          stopped = true;
          setReport(res);
          const firstFail = res.items.find((i) => i.status === "fail" || i.status === "error");
          setExpandedIds(firstFail ? { [firstFail.questionId]: true } : {});
          setStage("report");
          onToast("已自动从本地会话日志收卷并生成图文报告！");
        }
      } catch {
        // continue polling
      }
    }, 1200);

    return () => {
      stopped = true;
      window.clearInterval(timer);
    };
  }, [stage, sessionWaitState, sessionBundle, mode, isTauri, sessionStartedAt]);

  const handleStartSessionProbe = async (dispatchMode: "immediate" | "queued") => {
    if (!agreedRisk) {
      setConsentShake(true);
      window.setTimeout(() => setConsentShake(false), 650);
      onToast("请先勾选上方免责声明复选框，确认知晓风险后再开始检测");
      return;
    }
    if (!targetSession) {
      onToast("暂未检测到活跃 AI 编程会话，请先打开项目或改用「仅复制题目」");
      return;
    }
    if (mode === "custom_only" && customBank.length === 0) {
      onToast("请先上传或添加至少 1 道自定义题目");
      return;
    }
    if (!isTauri) return;

    try {
      const bundle = await invoke<IqSessionPromptBundle>("iq_prepare_session_probe", {
        logPath: targetSession.logPath ?? null,
        mode,
        includeCustom: mode === "custom_only" ? true : includeCustom,
      });
      setSessionBundle(bundle);
      setShowManualPaste(false);
      setManualReplyText("");
      setStage("waiting_session");

      if (dispatchMode === "queued" && targetSession.isBusy) {
        setSessionWaitState("queued");
        setSessionDispatchMsg(
          `已预约：正在等待 ${targetSession.projectName} 当前任务结束，结束后将自动切窗发出委托指令…`
        );
        onToast("已预约：本轮任务结束后自动发送智力检测指令");
      } else {
        await dispatchSessionBundleNow(bundle, targetSession);
      }
    } catch (err) {
      onToast(`准备测试指令失败：${String(err)}`);
    }
  };

  const handleGradeManualPaste = async () => {
    if (!sessionBundle || !targetSession || !isTauri) return;
    if (!manualReplyText.trim()) {
      onToast("请先粘贴模型的完整回复内容");
      return;
    }
    try {
      const elapsedMs = Math.max(1000, Date.now() - (sessionStartedAt || Date.now()));
      const res = await invoke<IqReport>("iq_grade_manual_reply", {
        rawReply: manualReplyText,
        questions: sessionBundle.questions,
        hostCli: targetSession.hostCli,
        model: targetSession.model,
        projectName: targetSession.projectName,
        mode,
        elapsedMs,
      });
      setReport(res);
      const firstFail = res.items.find((i) => i.status === "fail" || i.status === "error");
      setExpandedIds(firstFail ? { [firstFail.questionId]: true } : {});
      setStage("report");
    } catch (err) {
      onToast(`判分失败：${String(err)}`);
    }
  };

  const handleStartProbe = async () => {
    if (channel === "session") {
      await handleStartSessionProbe(targetSession?.isBusy ? "queued" : "immediate");
      return;
    }
    if (!agreedRisk) {
      setConsentShake(true);
      window.setTimeout(() => setConsentShake(false), 650);
      onToast("请先勾选上方免责声明复选框，确认知晓风险后再开始检测");
      return;
    }
    if (!targetSession) {
      onToast("暂未检测到活跃 AI 编程会话，请先打开项目或改用「仅复制题目」");
      return;
    }
    if (mode === "custom_only" && customBank.length === 0) {
      onToast("请先上传或添加至少 1 道自定义题目");
      return;
    }
    if (!isTauri) return;
    setStage("running");
    setProgress({
      current: 1,
      total:
        mode === "custom_only"
          ? customBank.length
          : (mode === "standard" ? 8 : 4) + (includeCustom ? customBank.length : 0),
      title: "正在启动独立只读子 Agent…",
      category: "gsm_symbolic",
      phase: "starting",
    });

    try {
      const res = await invoke<IqReport>("iq_run_probe", {
        hostCli: targetSession.hostCli,
        model: targetSession.model,
        projectName: targetSession.projectName,
        cwd: targetSession.cwd || "",
        mode,
        includeCustom: mode === "custom_only" ? true : includeCustom,
      });
      setReport(res);
      // Auto-expand the first failed item (if any) for immediate transparency
      const firstFail = res.items.find((i) => i.status === "fail" || i.status === "error");
      setExpandedIds(firstFail ? { [firstFail.questionId]: true } : {});
      setStage("report");
    } catch (err) {
      onToast(`智力检测启动失败：${String(err)}`);
      setStage("consent");
    }
  };

  const handleCancel = () => {
    if (isTauri) {
      invoke("iq_cancel_probe").catch(() => {});
      onToast("正在中止当前子 Agent…");
    }
  };

  const handleImportJson = async () => {
    if (!isTauri) return;
    try {
      const selected = await open({
        multiple: false,
        filters: [{ name: "JSON Question Bank", extensions: ["json"] }],
      });
      if (typeof selected === "string") {
        const updated = await invoke<IqQuestion[]>("iq_import_custom_questions", {
          filePath: selected,
        });
        setCustomBank(updated);
        onToast(`已成功导入，当前共 ${updated.length} 道自定义题`);
      }
    } catch (err) {
      onToast(`导入失败：${String(err)}`);
    }
  };

  const handleAddCustom = async () => {
    if (!newPrompt.trim() || !newExpected.trim()) {
      onToast("请填写题目内容和标准答案");
      return;
    }
    const next: IqQuestion[] = [
      ...customBank,
      {
        id: `custom-${Date.now()}`,
        title: newTitle.trim() || `自定义题 #${customBank.length + 1}`,
        category: "custom",
        prompt: newPrompt.trim(),
        expected: newExpected.trim(),
        matchMode: newMatchMode,
        tolerance: newMatchMode === "number" ? 0.01 : null,
        source: "用户自定义",
        custom: true,
      },
    ];
    try {
      const saved = await invoke<IqQuestion[]>("iq_save_custom_questions", { questions: next });
      setCustomBank(saved);
      setNewTitle("");
      setNewPrompt("");
      setNewExpected("");
      onToast("已保存到本地自定义题库");
    } catch (err) {
      onToast(`保存失败：${String(err)}`);
    }
  };

  const handleDeleteCustom = async (id: string) => {
    const next = customBank.filter((q) => q.id !== id);
    try {
      const saved = await invoke<IqQuestion[]>("iq_save_custom_questions", { questions: next });
      setCustomBank(saved);
    } catch {
      // ignore
    }
  };

  // ============================================================
  // STAGE 1: RISK CONSENT GATE (MANDATORY BEFORE ANY EXECUTION)
  // ============================================================
  if (stage === "consent") {
    const plannedCount =
      mode === "custom_only"
        ? customBank.length
        : (mode === "standard" ? 8 : 4) + (includeCustom ? customBank.length : 0);

    return (
      <div className="iq-wrap">
        <div className="pop-header">
          <button className="icon-btn" onClick={onBack}>
            ← 返回
          </button>
          <div className="pop-title">🧪 权威模型智力检测</div>
          <button className="icon-btn" onClick={() => setStage("bank")} title="管理自定义题库">
            📂 题库({customBank.length})
          </button>
        </div>

        <div className="iq-scroll">
          {/* Mandatory Risk & Disclaimer Box */}
          <div className="iq-risk-box">
            <div className="iq-risk-title">⚠️ 上游风控与封号风险提示（必读）</div>
            <p className="iq-risk-body">
              部分第三方中转站、免费公益站或 API 供应商明确<strong>禁止模型智力测试或降智探测</strong>，违规调用可能导致{" "}
              <strong>Key 禁用、额度清空或封号</strong>。
            </p>
            <ul className="iq-risk-list">
              <li>
                采用<strong>权威工程推理题</strong>（GSM-Symbolic / CRUXEval / BBH / IFEval），绝不使用「你是谁 / 什么模型」等低级探针词。
              </li>
              <li>
                以当前项目原生 CLI 拉起<strong>独立只读子 Agent</strong>，<strong>绝不读取或访问你的任何 API 密钥</strong>，严格串行（并发=1 + 1.5s 间隔），遇 401/403/429 立即熔断。
              </li>
              <li>
                无论是内置题还是你自行上传的自定义题目，执行前均需你本人确认并自担全部风险。
              </li>
            </ul>
          </div>

          {/* Target Project / Model selector */}
          <div className="iq-card">
            <div className="setting-label">检测目标（自动继承该项目当前供应商配置）</div>
            {sessions.length > 0 ? (
              <select
                className="iq-select"
                value={targetSession?.id || ""}
                onChange={(e) => setSelectedSessionId(e.target.value)}
              >
                {sessions.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.projectName} · {providerLabel(s.hostCli)} · {s.model}
                  </option>
                ))}
              </select>
            ) : (
              <div className="iq-empty-hint">
                暂未检测到活跃 AI 编程会话，请先打开 Claude Code / Codex / Antigravity 项目。
              </div>
            )}

            <div className="setting-label" style={{ marginTop: 6 }}>
              执行通道
            </div>
            <div className="seg-row">
              <button
                className={`seg-opt ${channel === "session" ? "active" : ""}`}
                onClick={() => setChannel("session")}
                title="向当前活跃终端/客户端发送 1 条委托指令（优先由主 Agent 开启无上下文子代理作答），100% 原生客户端指纹，兼容公益站与中转站"
              >
                🟢 原会话子代理 (推荐)
              </button>
              <button
                className={`seg-opt ${channel === "cli" ? "active" : ""}`}
                onClick={() => setChannel("cli")}
                title="拉起独立无头 CLI 子进程（零聊天记录痕迹，但部分公益站会拦截无头客户端返回 401）"
              >
                ⚡ 独立无头 CLI
              </button>
            </div>
            <div className="iq-card-hint">
              {channel === "session"
                ? `通过 ${targetSession?.hostAppName || "当前客户端"} 原生会话委托子代理作答，后台自动监听本地日志收卷出图（会在当前对话留 1 条简短记录）`
                : "独立只读无头子进程串行评测（零对话痕迹；若公益站限制客户端指纹可能返回 401）"}
            </div>

            {channel === "session" && targetSession?.isBusy && (
              <div className="iq-busy-notice">
                ⏳ 检测到 <strong>{targetSession.projectName}</strong> 主会话正在执行任务：支持<strong>预约本轮结束后自动发</strong>，或<strong>立即排队发送</strong>（适用于 CLI-Manager / Codex / Claude Code 等支持对话排队的客户端）。
              </div>
            )}

            <div className="setting-label" style={{ marginTop: 6 }}>
              测试模式（预估共 {plannedCount} 题）
            </div>
            <div className="seg-row">
              <button
                className={`seg-opt ${mode === "quick" ? "active" : ""}`}
                onClick={() => setMode("quick")}
              >
                ⚡ 快筛 4 题
              </button>
              <button
                className={`seg-opt ${mode === "standard" ? "active" : ""}`}
                onClick={() => setMode("standard")}
              >
                🔬 标准 8 题
              </button>
              <button
                className={`seg-opt ${mode === "custom_only" ? "active" : ""}`}
                onClick={() => setMode("custom_only")}
              >
                📂 仅自定义 ({customBank.length})
              </button>
            </div>

            {mode !== "custom_only" && customBank.length > 0 && (
              <label className="iq-check-inline">
                <input
                  type="checkbox"
                  checked={includeCustom}
                  onChange={(e) => setIncludeCustom(e.target.checked)}
                />
                <span>同时附加我的自定义题库（+{customBank.length} 题）</span>
              </label>
            )}
          </div>

          {/* Mandatory Consent Checkbox */}
          <label
            className={`iq-consent-check ${agreedRisk ? "checked" : ""} ${
              consentShake ? "need-check" : ""
            }`}
          >
            <input
              type="checkbox"
              checked={agreedRisk}
              onChange={(e) => setAgreedRisk(e.target.checked)}
            />
            <span>
              我已核实当前供应商/中转站/公益站允许此类测试；我充分知晓并<strong>自愿承担</strong>
              因执行检测（含自定义题目）可能引发的扣费、限流或封号等全部后果。ContextOrb 仅提供本地辅助工具，<strong>不承担任何责任</strong>。
            </span>
          </label>

          {/* Actions */}
          <div className="iq-actions-col">
            {channel === "session" && targetSession?.isBusy ? (
              <div className="iq-actions-row">
                <button
                  className="iq-btn-secondary"
                  onClick={() => handleStartSessionProbe("queued")}
                >
                  ⏳ 预约结束后发
                </button>
                <button
                  className={`iq-btn-primary ${
                    !agreedRisk || !targetSession || plannedCount === 0 ? "is-locked" : ""
                  }`}
                  onClick={() => handleStartSessionProbe("immediate")}
                >
                  🚀 立即排队发送
                </button>
              </div>
            ) : (
              <div className="iq-actions-row">
                <button className="iq-btn-secondary" onClick={onBack}>
                  取消（安全退出）
                </button>
                <button
                  className={`iq-btn-primary ${
                    !agreedRisk || !targetSession || plannedCount === 0 ? "is-locked" : ""
                  }`}
                  onClick={handleStartProbe}
                >
                  确认风险并开始检测
                </button>
              </div>
            )}
            <button className="iq-btn-ghost" onClick={handleCopyOnly}>
              📋 仅复制题目到剪贴板（不自动发任何请求 · 零风险）
            </button>
          </div>
        </div>
      </div>
    );
  }

  // ============================================================
  // STAGE 2: LIVE SERIAL EXECUTION PROGRESS
  // ============================================================
  if (stage === "running") {
    const cur = progress?.current || 1;
    const tot = Math.max(1, progress?.total || 4);
    const pct = Math.min(100, Math.round((cur / tot) * 100));

    return (
      <div className="iq-wrap">
        <div className="pop-header">
          <span className="iq-badge-live">并发=1 · 串行安全执行中</span>
          <div className="pop-title">🧪 正在评测</div>
          <button className="icon-btn iq-stop-btn" onClick={handleCancel}>
            ⏹ 停止
          </button>
        </div>

        <div className="iq-running-card">
          <div className="iq-spinner" />
          <div className="iq-running-title">
            第 {cur} / {tot} 题 · {progress?.title || "准备独立只读子 Agent…"}
          </div>
          <div className="iq-running-sub">
            目标：{targetSession?.model}（{targetSession ? providerLabel(targetSession.hostCli) : ""} 子 Agent · 零密钥访问）
          </div>
          <div className="iq-prog-track">
            <div className="iq-prog-fill" style={{ width: `${pct}%` }} />
          </div>
          <div className="iq-running-hint">
            题间自动间隔 1.5s 防触发限流 · 若遇 401/403/429 将立即熔断中止
          </div>
        </div>
      </div>
    );
  }

  // ============================================================
  // STAGE 2B: NATIVE SESSION SUB-AGENT WAITING & AUTO-CAPTURE
  // ============================================================
  if (stage === "waiting_session") {
    const isFailed = sessionWaitState === "delivery_failed";
    const isVerifying = sessionWaitState === "verifying";
    const isQueued = sessionWaitState === "queued";

    return (
      <div className="iq-wrap">
        <div className="pop-header">
          <button className="icon-btn" onClick={() => setStage("consent")}>
            ← 返回
          </button>
          <div className="pop-title">
            {isQueued
              ? "⏳ 已预约发送"
              : isVerifying
              ? "🔎 核验任务启动中"
              : isFailed
              ? "⚠️ 未检测到任务启动"
              : "🟢 子代理评测进行中"}
          </div>
          <span className="iq-badge-live">
            {isQueued ? "等待空闲" : isFailed ? "已停止" : `${sessionElapsedSec}s`}
          </span>
        </div>

        <div className="iq-scroll">
          {isFailed ? (
            <div className="iq-risk-box" style={{ gap: 8 }}>
              <div className="iq-risk-title">⚠️ 未拿到子代理任务，已自动停止</div>
              <p className="iq-risk-body">{sessionDispatchMsg}</p>
              <ul className="iq-risk-list">
                <li>
                  <strong>常见原因</strong>：像 <code>CLI-Manager</code> 这类多标签客户端在切窗后，焦点可能未落入当前终端输入框（光标为空心 <code>▯</code>），导致系统 <code>Cmd+V</code> 被界面吞掉。
                </li>
                <li>
                  <strong>解决办法</strong>：先点一下终端输入框让光标实心聚焦后点「🔄 重试自动发送」；或直接点下方「📋 手动粘贴并开始收卷」（指令已在剪贴板，你按 Cmd+V 回车后后台会自动收卷出图）。
                </li>
              </ul>

              <div className="iq-actions-col" style={{ marginTop: 4 }}>
                <div className="iq-actions-row">
                  {sessionBundle && targetSession && (
                    <button
                      className="iq-btn-primary"
                      onClick={() => dispatchSessionBundleNow(sessionBundle, targetSession)}
                    >
                      🔄 重试自动发送
                    </button>
                  )}
                  <button
                    className="iq-btn-secondary"
                    onClick={async () => {
                      if (sessionBundle) {
                        await writeText(sessionBundle.promptText).catch(() => {});
                        setSessionWaitState("watching");
                        setSessionStartedAt(Date.now());
                        setSessionElapsedSec(0);
                        setSessionDispatchMsg(
                          "指令已复制到剪贴板：请在终端按 Cmd+V 回车，后台正在监听回复自动出图…"
                        );
                        onToast("指令已复制，请在终端 Cmd+V 回车");
                      }
                    }}
                  >
                    📋 手动粘贴并收卷
                  </button>
                </div>
                <button
                  className="iq-btn-ghost"
                  onClick={() => setShowManualPaste((v) => !v)}
                >
                  {showManualPaste ? "收起手动粘贴回复" : "📝 已有模型回复？直接粘贴出图"}
                </button>
              </div>
            </div>
          ) : (
            <div className="iq-running-card" style={{ padding: "16px 14px", flex: "none" }}>
              <div className="iq-spinner" />
              <div className="iq-running-title">
                {isQueued
                  ? `等待 ${targetSession?.projectName || "主会话"} 本轮任务结束…`
                  : isVerifying
                  ? `正在核验 ${targetSession?.hostAppName || "主会话"} 是否已启动子代理…`
                  : `已确认接收！正在监听 ${targetSession?.hostAppName || "主会话"} 回复…`}
              </div>
              <div className="iq-running-sub">
                {sessionDispatchMsg ||
                  `追踪标记：${sessionBundle?.token || ""} · 共 ${sessionBundle?.questions.length || 0} 题`}
              </div>
              <div className="iq-running-hint">
                {isQueued
                  ? "检测到主会话变为空闲后，将缓冲 1.2s 自动切窗发送并核验送达。"
                  : isVerifying
                  ? "最多等待 6 秒核验本地会话日志是否出现新输入；若未收到将立刻停止并提示，绝不空等。"
                  : "预计 20 ~ 90 秒完成。主 Agent（或其子代理）汇总回复后，将自动判分并弹出图文雷达报告。"}
              </div>

              <div className="iq-actions-row" style={{ width: "100%", marginTop: 4 }}>
                {isQueued && sessionBundle && targetSession ? (
                  <button
                    className="iq-btn-primary"
                    onClick={() => dispatchSessionBundleNow(sessionBundle, targetSession)}
                  >
                    🚀 不等了，立即排队发送
                  </button>
                ) : (
                  <button
                    className="iq-btn-secondary"
                    onClick={async () => {
                      if (sessionBundle) {
                        await writeText(sessionBundle.promptText).catch(() => {});
                        onToast("已重新复制委托指令到剪贴板");
                      }
                    }}
                  >
                    📋 重新复制指令
                  </button>
                )}
                <button
                  className="iq-btn-secondary"
                  onClick={() => setShowManualPaste((v) => !v)}
                >
                  {showManualPaste ? "收起手动粘贴" : "📝 手动粘贴出图"}
                </button>
              </div>
            </div>
          )}

          {showManualPaste && (
            <div className="iq-card">
              <div className="iq-card-hd">
                <span className="iq-card-title">手动粘贴回复（自动判分出图兜底）</span>
              </div>
              <textarea
                className="iq-textarea"
                rows={4}
                placeholder="如果客户端日志落盘较慢，可直接把模型的回复粘贴到这里，点击下方立即生成完整图文雷达报告…"
                value={manualReplyText}
                onChange={(e) => setManualReplyText(e.target.value)}
              />
              <button className="iq-btn-primary" onClick={handleGradeManualPaste}>
                ⚡ 立即判分并生成图文报告
              </button>
            </div>
          )}
        </div>
      </div>
    );
  }

  // ============================================================
  // STAGE 3: CUSTOM QUESTION BANK MANAGER
  // ============================================================
  if (stage === "bank") {
    return (
      <div className="iq-wrap">
        <div className="pop-header">
          <button className="icon-btn" onClick={() => setStage("consent")}>
            ← 返回
          </button>
          <div className="pop-title">📂 自定义题库 ({customBank.length})</div>
          <button className="icon-btn" onClick={handleImportJson}>
            📥 导入 JSON
          </button>
        </div>

        <div className="iq-scroll">
          <div className="iq-bank-notice">
            自定义题目同样通过本地只读子 Agent 串行评测；请确保题目与上游供应商规则合规，风险自担。
          </div>

          <div className="iq-card">
            <div className="iq-card-hd">
              <span className="iq-card-title">新增自定义测试题</span>
              <button
                className="iq-mini-link"
                onClick={async () => {
                  await writeText(SAMPLE_JSON_TEMPLATE).catch(() => {});
                  onToast("已复制 JSON 题库模板到剪贴板");
                }}
              >
                📋 复制 JSON 模板
              </button>
            </div>
            <input
              className="iq-input"
              placeholder="题目标题（如：SQL 隔离级别边界）"
              value={newTitle}
              onChange={(e) => setNewTitle(e.target.value)}
            />
            <textarea
              className="iq-textarea"
              rows={3}
              placeholder="题目内容（建议末尾附：请将最终答案放在 <answer>...</answer> 标签中）"
              value={newPrompt}
              onChange={(e) => setNewPrompt(e.target.value)}
            />
            <div className="iq-form-row">
              <input
                className="iq-input"
                placeholder="标准答案（如：42 / 旧值 / 关键词1,关键词2）"
                value={newExpected}
                onChange={(e) => setNewExpected(e.target.value)}
              />
              <select
                className="iq-select iq-select-sm"
                value={newMatchMode}
                onChange={(e) => setNewMatchMode(e.target.value as IqMatchMode)}
              >
                <option value="exact">精确匹配</option>
                <option value="number">数值匹配</option>
                <option value="contains_all">关键词命中</option>
                <option value="json_fields">JSON 字段</option>
                <option value="pattern">通配模式</option>
              </select>
            </div>
            <button className="iq-btn-primary" onClick={handleAddCustom} style={{ width: "100%", marginTop: 6 }}>
              + 添加到自定义题库
            </button>
          </div>

          <div className="iq-bank-list">
            {customBank.length === 0 ? (
              <div className="iq-empty-hint">暂无自定义题目，可在上方新增或点击右上角导入 JSON。</div>
            ) : (
              customBank.map((q) => (
                <div key={q.id} className="iq-bank-item">
                  <div className="iq-bank-item-top">
                    <strong>{q.title}</strong>
                    <span className="iq-q-cat">{q.matchMode}</span>
                    <button
                      className="iq-del-btn"
                      onClick={() => handleDeleteCustom(q.id)}
                      title="删除此题"
                    >
                      ✕
                    </button>
                  </div>
                  <div className="iq-bank-preview">{q.prompt.slice(0, 90)}</div>
                  <div className="iq-bank-exp">标准答案：{q.expected}</div>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    );
  }

  // ============================================================
  // STAGE 4: GRAPHIC REPORT VIEW (1:1 MATCH TO APPROVED PREVIEW)
  // ============================================================
  if (!report) return null;
  const st = statusMeta(report.score, report.validCount, report.abortedByRateLimit);
  const ringCircumference = 207.3;
  const ringOffset = ringCircumference * (1 - report.score / 100);

  const dimPct = (k: string) => report.dimensions.find((d) => d.key === k)?.pct ?? 0;
  const rcx = 80;
  const rcy = 67;
  const rmax = 46;
  const radarPoly = (ratios: number[]) =>
    ratios
      .map((ratio, i) => {
        const ang = -Math.PI / 2 + (i * Math.PI) / 2;
        const r = Math.max(0.08, Math.min(1, ratio)) * rmax;
        return `${(rcx + Math.cos(ang) * r).toFixed(1)},${(rcy + Math.sin(ang) * r).toFixed(1)}`;
      })
      .join(" ");

  const curRatios = [
    dimPct("gsm_symbolic") / 100,
    dimPct("cruxeval") / 100,
    dimPct("bbh_logic") / 100,
    dimPct("ifeval") / 100,
  ];
  const baseRatio = report.baselineAvg != null ? report.baselineAvg / 100 : null;

  return (
    <div className="iq-wrap">
      <div className="pop-header">
        <button className="icon-btn" onClick={() => setStage("consent")}>
          ← 返回
        </button>
        <div className="pop-title">🧪 智力快筛报告</div>
        <div className="iq-export-group">
          <button
            className="iq-pill-btn primary"
            onClick={() => {
              exportReportPng(report);
              onToast("已生成 PNG 体检长图");
            }}
          >
            📸 长图
          </button>
          <button
            className="iq-pill-btn"
            onClick={async () => {
              await writeText(buildMarkdownReport(report)).catch(() => {});
              onToast("已复制 Markdown 报告到剪贴板");
            }}
          >
            📋 MD
          </button>
        </div>
      </div>

      <div className="iq-scroll">
        {report.abortReason && (
          <div className="iq-abort-banner">⚠️ {report.abortReason}</div>
        )}

        {/* Hero Score Card */}
        <div className={`iq-hero tone-${st.tone}`}>
          <div className="iq-score-ring">
            <svg width="76" height="76" viewBox="0 0 78 78">
              <circle
                cx="39"
                cy="39"
                r="33"
                fill="none"
                stroke="rgba(255,255,255,0.1)"
                strokeWidth="6.5"
              />
              <circle
                cx="39"
                cy="39"
                r="33"
                fill="none"
                stroke={st.color}
                strokeWidth="6.5"
                strokeLinecap="round"
                strokeDasharray={ringCircumference}
                strokeDashoffset={ringOffset}
                transform="rotate(-90 39 39)"
              />
            </svg>
            <div className="iq-score-ring-text">
              <span className="iq-score-num" style={{ color: st.color }}>
                {report.score}
              </span>
              <span className="iq-score-sub">/ 100 分</span>
            </div>
          </div>

          <div className="iq-hero-meta">
            <div className="iq-hero-row">
              <span className={`iq-status-badge tone-${st.tone}`}>{st.label}</span>
              <span className="iq-model-tag">{report.model}</span>
            </div>
            {report.baselineAvg != null && report.baselineDelta != null ? (
              <div
                className={
                  report.baselineDelta <= -10 ? "iq-delta-warn" : "iq-delta-ok"
                }
              >
                {report.baselineDelta <= -10 ? "📉" : "📈"} 较同模型历史均值 {report.baselineAvg} 分{" "}
                {report.baselineDelta >= 0 ? `+${report.baselineDelta}` : report.baselineDelta} 分
              </div>
            ) : (
              <div className="iq-delta-ok">
                ✨ 首次记录该模型基线（下次将自动对比波动）
              </div>
            )}
            <div className="iq-hero-facts">
              <span>{providerLabel(report.hostCli as any)} 子 Agent</span>
              <span>
                ✅{report.passedCount} ❌{report.failedCount}
                {report.errorCount > 0 ? ` ⚠️${report.errorCount}` : ""} ·{" "}
                {(report.avgDurationMs / 1000).toFixed(1)}s/题
              </span>
            </div>
          </div>
        </div>

        {/* 4-Dimension Radar + Bars */}
        {report.dimensions.length > 0 && (
          <div className="iq-card">
            <div className="iq-card-hd">
              <span className="iq-card-title">能力维度分布（权威动态题库）</span>
              <span className="iq-card-hint">零密钥 · 并发=1</span>
            </div>
            <div className="iq-radar-grid">
              <svg width="156" height="136" viewBox="0 0 160 138">
                <polygon
                  points={radarPoly([1, 1, 1, 1])}
                  fill="none"
                  stroke="rgba(148,163,184,0.22)"
                  strokeWidth="1"
                />
                <polygon
                  points={radarPoly([0.66, 0.66, 0.66, 0.66])}
                  fill="none"
                  stroke="rgba(148,163,184,0.14)"
                  strokeWidth="1"
                />
                <polygon
                  points={radarPoly([0.33, 0.33, 0.33, 0.33])}
                  fill="none"
                  stroke="rgba(148,163,184,0.1)"
                  strokeWidth="1"
                />
                <line x1={rcx} y1={rcy - rmax} x2={rcx} y2={rcy + rmax} stroke="rgba(148,163,184,0.14)" />
                <line x1={rcx - rmax} y1={rcy} x2={rcx + rmax} y2={rcy} stroke="rgba(148,163,184,0.14)" />

                {baseRatio != null && (
                  <polygon
                    points={radarPoly([baseRatio, baseRatio, baseRatio, baseRatio])}
                    fill="rgba(56,189,248,0.08)"
                    stroke="rgba(56,189,248,0.5)"
                    strokeDasharray="3 2"
                    strokeWidth="1.2"
                  />
                )}
                <polygon
                  points={radarPoly(curRatios)}
                  fill={`${st.color}33`}
                  stroke={st.color}
                  strokeWidth="2"
                />
                <text x={rcx} y={13} textAnchor="middle" fill="currentColor" fontSize="9.5" opacity="0.85">
                  符号推理
                </text>
                <text x={rcx + rmax + 6} y={rcy + 3} textAnchor="start" fill="currentColor" fontSize="9.5" opacity="0.85">
                  代码
                </text>
                <text x={rcx} y={131} textAnchor="middle" fill="currentColor" fontSize="9.5" opacity="0.85">
                  逻辑演绎
                </text>
                <text x={rcx - rmax - 6} y={rcy + 3} textAnchor="end" fill="currentColor" fontSize="9.5" opacity="0.85">
                  约束
                </text>
              </svg>

              <div className="iq-dim-list">
                {report.dimensions.map((d) => {
                  const cls = d.pct >= 80 ? "good" : d.pct >= 50 ? "mid" : "bad";
                  return (
                    <div key={d.key} className="iq-dim-item">
                      <div className="iq-dim-top">
                        <span className="iq-dim-name">{d.label}</span>
                        <span className={`iq-dim-val val-${cls}`}>
                          {d.pct}% ({d.passed}/{d.total})
                        </span>
                      </div>
                      <div className="iq-bar-bg">
                        <div className={`iq-bar-fill fill-${cls}`} style={{ width: `${d.pct}%` }} />
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          </div>
        )}

        {/* Historical Baseline Sparkline */}
        {report.historyPoints.length >= 2 && (
          <div className="iq-card">
            <div className="iq-card-hd" style={{ marginBottom: 4 }}>
              <span className="iq-card-title">同模型近 {report.historyPoints.length} 次历史基线</span>
              {report.baselineAvg != null && (
                <span className="iq-card-hint">虚线 = 历史均值 {report.baselineAvg}</span>
              )}
            </div>
            <svg width="100%" height="44" viewBox="0 0 388 44">
              {report.baselineAvg != null && (
                <line
                  x1="10"
                  y1={38 - (report.baselineAvg / 100) * 30}
                  x2="378"
                  y2={38 - (report.baselineAvg / 100) * 30}
                  stroke="rgba(56,189,248,0.42)"
                  strokeDasharray="4 3"
                  strokeWidth="1"
                />
              )}
              <polyline
                fill="none"
                stroke={st.color}
                strokeWidth="2.2"
                strokeLinecap="round"
                strokeLinejoin="round"
                points={report.historyPoints
                  .map((p, i) => {
                    const x =
                      report.historyPoints.length === 1
                        ? 194
                        : 18 + (i * 352) / (report.historyPoints.length - 1);
                    const y = 38 - (p.score / 100) * 30;
                    return `${x.toFixed(1)},${y.toFixed(1)}`;
                  })
                  .join(" ")}
              />
              {report.historyPoints.map((p, i) => {
                const x =
                  report.historyPoints.length === 1
                    ? 194
                    : 18 + (i * 352) / (report.historyPoints.length - 1);
                const y = 38 - (p.score / 100) * 30;
                const isLast = i === report.historyPoints.length - 1;
                return (
                  <circle
                    key={`${p.timestamp}-${i}`}
                    cx={x}
                    cy={y}
                    r={isLast ? 4.2 : 3}
                    fill={p.score >= 85 ? "#4ade80" : p.score >= 65 ? "#fbbf24" : "#f87171"}
                  />
                );
              })}
            </svg>
            <div className="iq-trend-labels">
              {report.historyPoints.map((p, i) => (
                <span
                  key={`${p.timestamp}-${i}`}
                  className={i === report.historyPoints.length - 1 ? "latest" : ""}
                >
                  {i === report.historyPoints.length - 1 ? "本次" : fmtShortDate(p.timestamp)} ({p.score})
                </span>
              ))}
            </div>
          </div>
        )}

        {/* Question-by-Question Review List */}
        <div className="iq-card">
          <div className="iq-card-hd">
            <span className="iq-card-title">逐题复核明细（点击展开）</span>
            <span className="iq-card-hint">
              ✅ {report.passedCount} · ❌ {report.failedCount}
              {report.errorCount > 0 ? ` · ⚠️ ${report.errorCount}` : ""}
            </span>
          </div>
          <div className="iq-q-list">
            {report.items.map((it, idx) => {
              const open = Boolean(expandedIds[it.questionId]);
              const ico = it.status === "pass" ? "✅" : it.status === "fail" ? "❌" : "⚠️";
              return (
                <div
                  key={`${it.questionId}-${idx}`}
                  className={`iq-q-item status-${it.status}`}
                  onClick={() =>
                    setExpandedIds((prev) => ({
                      ...prev,
                      [it.questionId]: !prev[it.questionId],
                    }))
                  }
                >
                  <div className="iq-q-head">
                    <div className="iq-q-left">
                      <span>{ico}</span>
                      <span>
                        Q{idx + 1} · {it.title}
                      </span>
                      <span className="iq-q-cat">{shortCat(it.category)}</span>
                    </div>
                    <span className="iq-q-time">
                      {(it.durationMs / 1000).toFixed(1)}s {open ? "▾" : "▸"}
                    </span>
                  </div>
                  {open && (
                    <div className="iq-q-detail" onClick={(e) => e.stopPropagation()}>
                      <pre className="iq-q-code">{it.prompt}</pre>
                      <div className="iq-q-diff">
                        <div className="iq-diff-box exp">
                          <span className="iq-diff-lbl">标准答案</span>
                          <strong>{it.expected}</strong>
                        </div>
                        <div className={`iq-diff-box ${it.status === "pass" ? "exp" : "got"}`}>
                          <span className="iq-diff-lbl">提取回复</span>
                          <strong>{it.extractedAnswer || "(空/异常)"}</strong>
                        </div>
                      </div>
                      <div className="iq-q-reason">判分依据：{it.reason}</div>
                      {it.status === "error" && it.rawOutput && (
                        <pre className="iq-q-code" style={{ opacity: 0.85 }}>
                          CLI 原始反馈（已脱敏）：{it.rawOutput}
                        </pre>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>

        {/* Bottom Actions */}
        <div className="iq-actions-row">
          <button
            className="iq-btn-primary"
            onClick={() => {
              setAgreedRisk(false);
              setStage("consent");
            }}
          >
            🔄 重新检测
          </button>
          <button className="iq-btn-secondary" onClick={() => setStage("bank")}>
            📂 管理自定义题库
          </button>
        </div>

        <div className="iq-footer-disclaimer">
          独立只读子 Agent 串行执行（并发=1）· 零密钥访问 · 结果仅供参考，使用第三方渠道风险自担
        </div>
      </div>
    </div>
  );
};
