import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import {
  AppSettings,
  CompactResult,
  MonitorPayload,
  SessionSnapshot,
  SkinPack,
  WatermarkState,
  formatCost,
  formatTokens,
  providerLabel,
  shortModel,
} from "../types";
import { LiquidPetOrb } from "./LiquidPetOrb";

const SLEEPY_LINES = [
  "有点犯困啦，要醒醒脑吗？",
  "记忆快装满咯，准备 /compact~",
  "脑瓜开始迷糊啦，点我醒脑 ✨",
  "上下文有点重，帮我减减负吧",
];

const DIZZY_LINES = [
  "救命！脑子要炸啦，快醒脑 ⚡",
  "已经晕乎乎了，再聊要胡言乱语啦",
  "记忆过载！快点我清一下脑子 😵",
  "别硬撑啦，现在醒脑还来得及！",
];

const RECOVERED_LINES = [
  "神清气爽！满血复活啦 ✨",
  "哇，脑瓜瞬间清醒咯~",
  "呼~ 终于不晕啦，状态拉满！",
  "轻装上阵，继续一起冲呀 🌿",
  "记忆腾空啦，思路超清晰 ✨",
  "醒脑成功！小鹿又元气满满啦",
];

interface CapsuleMsg {
  kind: WatermarkState;
  text: string;
}

interface ReadyCompactPrompt {
  sessionId: string;
  projectName: string;
}

interface Props {
  monitor: MonitorPayload;
  settings: AppSettings;
  skins: SkinPack[];
  onSettingsChange: (s: AppSettings) => void;
}

export const OrbView: React.FC<Props> = ({
  monitor,
  settings,
  skins,
  onSettingsChange,
}) => {
  const [activeIndex, setActiveIndex] = useState(0);
  const [cleanedId, setCleanedId] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [capsule, setCapsule] = useState<CapsuleMsg | null>(null);
  const [popoverOpen, setPopoverOpen] = useState(false);
  const [queuedIds, setQueuedIds] = useState<string[]>([]);
  const [readyPrompt, setReadyPrompt] = useState<ReadyCompactPrompt | null>(null);

  const prevStateRef = useRef<WatermarkState | null>(null);
  const lastLineRef = useRef<string>("");
  const capsuleTimerRef = useRef<number | null>(null);
  const capsuleHoveredRef = useRef(false);
  const toastTimerRef = useRef<number | null>(null);
  const autoFireTimersRef = useRef<Record<string, number>>({});
  const sessionsRef = useRef<SessionSnapshot[]>(monitor.sessions);
  sessionsRef.current = monitor.sessions;

  const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

  const activeSkin = useMemo(
    () => skins.find((s) => s.id === settings.activeSkinId) || skins[0],
    [skins, settings.activeSkinId]
  );

  const sessions = monitor.sessions;

  const primarySession: SessionSnapshot | null = useMemo(() => {
    if (sessions.length === 0) return null;
    if (settings.lockedSessionId) {
      const found = sessions.find((s) => s.id === settings.lockedSessionId);
      if (found) return found;
    }
    return sessions[activeIndex % sessions.length];
  }, [sessions, settings.lockedSessionId, activeIndex]);

  const pickLine = useCallback((pool: string[]) => {
    const candidates = pool.filter((l) => l !== lastLineRef.current);
    const chosen =
      candidates[Math.floor(Math.random() * candidates.length)] || pool[0];
    lastLineRef.current = chosen;
    return chosen;
  }, []);

  const showCapsule = useCallback(
    (kind: WatermarkState, durationMs: number) => {
      const pool =
        kind === "dizzy"
          ? DIZZY_LINES
          : kind === "sleepy"
          ? SLEEPY_LINES
          : RECOVERED_LINES;
      setCapsule({ kind, text: pickLine(pool) });
      if (capsuleTimerRef.current) {
        window.clearTimeout(capsuleTimerRef.current);
      }
      capsuleTimerRef.current = window.setTimeout(() => {
        if (!capsuleHoveredRef.current) {
          setCapsule(null);
        }
      }, durationMs);
    },
    [pickLine]
  );

  const activeWatermark: WatermarkState = primarySession
    ? primarySession.watermarkState
    : "healthy";

  // Trigger capsule on state transitions (including yellow/red -> green recovery)
  // and periodic reminders while sleepy (every 3m) or dizzy (every 1.5m)
  useEffect(() => {
    const prev = prevStateRef.current;
    prevStateRef.current = activeWatermark;

    if (activeWatermark === "healthy") {
      if (prev === "sleepy" || prev === "dizzy") {
        showCapsule("healthy", 4000);
      }
      return;
    }

    const durationMs = activeWatermark === "dizzy" ? 5500 : 4500;
    const intervalMs = activeWatermark === "dizzy" ? 90_000 : 180_000;

    if (prev !== activeWatermark) {
      showCapsule(activeWatermark, durationMs);
    }

    const id = window.setInterval(() => {
      showCapsule(activeWatermark, durationMs);
    }, intervalMs);

    return () => window.clearInterval(id);
  }, [activeWatermark, showCapsule]);

  useEffect(() => {
    return () => {
      if (capsuleTimerRef.current) {
        window.clearTimeout(capsuleTimerRef.current);
      }
      if (toastTimerRef.current) {
        window.clearTimeout(toastTimerRef.current);
      }
      Object.values(autoFireTimersRef.current).forEach((id) => window.clearTimeout(id));
    };
  }, []);

  const showToast = useCallback((msg: string, durationMs = 5500) => {
    setToast(msg);
    if (toastTimerRef.current) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => setToast(null), durationMs);
  }, []);

  const executeCompact = useCallback(
    async (session: SessionSnapshot | null) => {
      if (!session) return;
      try {
        const res = await invoke<CompactResult>("trigger_compact", {
          hostCli: session.hostCli,
          projectName: session.projectName,
          hostAppPid: session.hostAppPid ?? null,
          hostAppName: session.hostAppName ?? null,
        });
        if (!res.ok) {
          const cmd = settings.compactCommands[session.hostCli] || "/compact";
          await writeText(cmd).catch(() => {});
        } else {
          setCleanedId(session.id);
          window.setTimeout(() => setCleanedId(null), 2400);
        }
        showToast(res.message);
      } catch {
        await writeText("/compact").catch(() => {});
        showToast("已复制 /compact 到剪贴板");
      }
    },
    [settings.compactCommands, showToast]
  );

  const handleCompact = useCallback(
    async (session: SessionSnapshot | null, opts?: { force?: boolean }) => {
      if (!session) return;
      const force = Boolean(opts?.force);

      if (readyPrompt?.sessionId === session.id) {
        setReadyPrompt(null);
      }

      if (!force && queuedIds.includes(session.id)) {
        setQueuedIds((prev) => prev.filter((id) => id !== session.id));
        if (autoFireTimersRef.current[session.id]) {
          window.clearTimeout(autoFireTimersRef.current[session.id]);
          delete autoFireTimersRef.current[session.id];
        }
        showToast(`已取消 ${session.projectName} 的预约醒脑`, 3000);
        return;
      }

      if (!force && session.isBusy) {
        setQueuedIds((prev) => (prev.includes(session.id) ? prev : [...prev, session.id]));
        const mode = settings.queuedCompactMode || "auto";
        showToast(
          mode === "notify"
            ? `任务进行中，已预约：${session.projectName} 本轮结束后提醒你一键醒脑`
            : `任务进行中，已预约：${session.projectName} 本轮结束后自动发送 /compact`,
          4500
        );
        return;
      }

      if (queuedIds.includes(session.id)) {
        setQueuedIds((prev) => prev.filter((id) => id !== session.id));
      }
      await executeCompact(session);
    },
    [executeCompact, queuedIds, readyPrompt, settings.queuedCompactMode, showToast]
  );

  const handleCompactRef = useRef(handleCompact);
  handleCompactRef.current = handleCompact;

  // Watch queued sessions: as soon as isBusy transitions to false, fire Mode A (auto) or Mode B (notify)
  useEffect(() => {
    if (queuedIds.length === 0) return;
    const mode = settings.queuedCompactMode || "auto";
    const finished: SessionSnapshot[] = [];
    const vanished: string[] = [];

    for (const qid of queuedIds) {
      const s = sessions.find((item) => item.id === qid);
      if (!s) {
        vanished.push(qid);
      } else if (!s.isBusy) {
        finished.push(s);
      }
    }

    if (finished.length === 0 && vanished.length === 0) return;

    const toRemove = new Set([...vanished, ...finished.map((s) => s.id)]);
    setQueuedIds((prev) => prev.filter((id) => !toRemove.has(id)));

    for (const s of finished) {
      if (mode === "notify") {
        setReadyPrompt({ sessionId: s.id, projectName: s.projectName });
      } else {
        showToast(`✨ ${s.projectName} 本轮已结束，1 秒后自动醒脑…`, 2500);
        if (autoFireTimersRef.current[s.id]) {
          window.clearTimeout(autoFireTimersRef.current[s.id]);
        }
        autoFireTimersRef.current[s.id] = window.setTimeout(() => {
          delete autoFireTimersRef.current[s.id];
          const latest = sessionsRef.current.find((item) => item.id === s.id) || s;
          executeCompact(latest);
        }, 1200);
      }
    }
  }, [sessions, queuedIds, settings.queuedCompactMode, executeCompact, showToast]);

  useEffect(() => {
    if (!isTauri) return;
    const u1 = listen<boolean>("popover:visibility", (e) => {
      setPopoverOpen(Boolean(e.payload));
    });
    const u2 = listen("contextorb:banner-dismiss", () => {
      setToast(null);
      setCapsule(null);
      setReadyPrompt(null);
    });
    const u3 = listen<{ sessionId: string; force?: boolean }>(
      "contextorb:compact-request",
      (e) => {
        const sid = e.payload?.sessionId;
        if (!sid) return;
        const target = sessionsRef.current.find((s) => s.id === sid) || null;
        handleCompactRef.current(target, { force: Boolean(e.payload?.force) });
      }
    );
    return () => {
      u1.then((fn) => fn()).catch(() => {});
      u2.then((fn) => fn()).catch(() => {});
      u3.then((fn) => fn()).catch(() => {});
    };
  }, [isTauri]);

  useEffect(() => {
    if (!isTauri) return;
    emit("contextorb:banner", { toast, capsule, readyPrompt, queuedIds }).catch(() => {});
  }, [isTauri, toast, capsule, readyPrompt, queuedIds, popoverOpen]);

  useEffect(() => {
    if (!isTauri) return;
    const isMulti = settings.displayMode === "multi" && sessions.length > 1;
    // When popover is open, banners move above the popover instead of above the orb
    const showOnOrb = !popoverOpen;
    const extraH = showOnOrb ? (readyPrompt || toast ? 58 : capsule ? 44 : 0) : 0;
    if (isMulti) {
      const count = Math.min(settings.maxOrbs || 4, sessions.length);
      invoke("resize_orb_window", { width: count * 102 + 24, height: 132 + extraH }).catch(() => {});
    } else {
      const baseW = settings.wingExpanded ? 334 : 114;
      const w =
        showOnOrb && (readyPrompt || toast)
          ? Math.max(baseW, 304)
          : showOnOrb && capsule
          ? Math.max(baseW, 248)
          : baseW;
      invoke("resize_orb_window", { width: w, height: 112 + extraH }).catch(() => {});
    }
  }, [
    isTauri,
    settings.displayMode,
    settings.maxOrbs,
    settings.wingExpanded,
    sessions.length,
    popoverOpen,
    Boolean(readyPrompt),
    Boolean(toast),
    Boolean(capsule),
  ]);

  const suppressClickRef = useRef(false);

  const handleTogglePopover = () => {
    if (!isTauri) return;
    if (suppressClickRef.current) {
      suppressClickRef.current = false;
      return;
    }
    invoke("toggle_popover").catch(() => {});
  };

  // Threshold-based drag initiation (>= 5px movement) so Windows WebView2/Win32
  // does NOT swallow `mouseup`/`click`/`dblclick` via immediate `startDragging()`.
  const handleDragStart = (e: React.MouseEvent) => {
    if (!isTauri) return;
    if (e.button !== 0) return;
    if ((e.target as HTMLElement).closest("button, .orb-capsule, .orb-toast")) return;

    const startX = e.screenX;
    const startY = e.screenY;
    let dragStarted = false;
    suppressClickRef.current = false;

    const cleanup = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      window.removeEventListener("blur", onUp);
    };

    const onMove = (ev: MouseEvent) => {
      if ((ev.buttons & 1) === 0) {
        cleanup();
        return;
      }
      if (!dragStarted && Math.hypot(ev.screenX - startX, ev.screenY - startY) >= 5) {
        dragStarted = true;
        suppressClickRef.current = true;
        cleanup();
        getCurrentWindow().startDragging().catch(() => {});
        window.setTimeout(() => {
          suppressClickRef.current = false;
        }, 300);
      }
    };

    const onUp = () => {
      cleanup();
    };

    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    window.addEventListener("blur", onUp);
  };

  const handleCycleProject = () => {
    if (sessions.length <= 1) return;
    const currentIdx = primarySession
      ? Math.max(0, sessions.findIndex((s) => s.id === primarySession.id))
      : 0;
    const nextIdx = (currentIdx + 1) % sessions.length;
    if (settings.lockedSessionId) {
      const nextSettings = { ...settings, lockedSessionId: null };
      onSettingsChange(nextSettings);
      if (isTauri) {
        invoke("update_settings", { newSettings: nextSettings }).catch(() => {});
      }
    }
    setActiveIndex(nextIdx);
  };

  const handleWheel = (e: React.WheelEvent) => {
    if (settings.displayMode !== "single" || sessions.length <= 1) return;
    const currentIdx = primarySession
      ? Math.max(0, sessions.findIndex((s) => s.id === primarySession.id))
      : 0;
    const nextIdx =
      e.deltaY > 0
        ? (currentIdx + 1) % sessions.length
        : (currentIdx - 1 + sessions.length) % sessions.length;
    if (settings.lockedSessionId) {
      const nextSettings = { ...settings, lockedSessionId: null };
      onSettingsChange(nextSettings);
      if (isTauri) {
        invoke("update_settings", { newSettings: nextSettings }).catch(() => {});
      }
    }
    setActiveIndex(nextIdx);
  };

  const toggleWing = (e: React.MouseEvent) => {
    e.stopPropagation();
    const next = { ...settings, wingExpanded: !settings.wingExpanded };
    onSettingsChange(next);
    if (isTauri) {
      invoke("update_settings", { newSettings: next }).catch(() => {});
    }
  };

  const renderCapsule = () => {
    if (popoverOpen || !capsule || toast || readyPrompt) return null;
    const isWarning = capsule.kind === "sleepy" || capsule.kind === "dizzy";
    const ico =
      capsule.kind === "dizzy" ? "🔴" : capsule.kind === "sleepy" ? "🟡" : "🟢";
    return (
      <div
        className={`orb-capsule capsule-${capsule.kind}`}
        onMouseEnter={() => {
          capsuleHoveredRef.current = true;
        }}
        onMouseLeave={() => {
          capsuleHoveredRef.current = false;
          if (capsuleTimerRef.current) {
            window.clearTimeout(capsuleTimerRef.current);
          }
          capsuleTimerRef.current = window.setTimeout(() => setCapsule(null), 1600);
        }}
        onClick={(e) => {
          e.stopPropagation();
          setCapsule(null);
          if (isWarning && primarySession) {
            handleCompact(primarySession);
          }
        }}
        title={isWarning ? "点击立即 ⚡ 醒脑" : "点击关闭"}
      >
        <span className="orb-capsule-tail" />
        <span className="orb-capsule-dot">{ico}</span>
        <span className="orb-capsule-text">{capsule.text}</span>
        <button
          className="orb-capsule-close"
          onClick={(e) => {
            e.stopPropagation();
            setCapsule(null);
          }}
          title="关闭提醒"
        >
          ✕
        </button>
      </div>
    );
  };

  const renderTopBanner = () => {
    if (popoverOpen) return null;
    if (readyPrompt) {
      return (
        <div
          className="orb-toast orb-toast-ready"
          onClick={() => {
            const target = sessions.find((s) => s.id === readyPrompt.sessionId) || primarySession;
            setReadyPrompt(null);
            executeCompact(target);
          }}
          title="点击立即切窗发送 /compact"
        >
          <span className="orb-toast-ico">✨</span>
          <span className="orb-toast-text">
            {readyPrompt.projectName} 本轮已结束，点我立即醒脑
          </span>
          <button
            className="orb-toast-ready-btn"
            onClick={(e) => {
              e.stopPropagation();
              const target = sessions.find((s) => s.id === readyPrompt.sessionId) || primarySession;
              setReadyPrompt(null);
              executeCompact(target);
            }}
          >
            ⚡ 醒脑
          </button>
          <button
            className="orb-toast-close"
            onClick={(e) => {
              e.stopPropagation();
              setReadyPrompt(null);
            }}
          >
            ✕
          </button>
        </div>
      );
    }
    if (!toast) return null;
    return (
      <div className="orb-toast" onClick={() => setToast(null)} title="点击关闭提示">
        <span className="orb-toast-ico">⚡</span>
        <span className="orb-toast-text">{toast}</span>
        {toast.includes("辅助功能") && isTauri && (
          <button
            className="orb-toast-auth-btn"
            onClick={(e) => {
              e.stopPropagation();
              invoke("open_accessibility_settings").catch(() => {});
            }}
          >
            去授权 →
          </button>
        )}
        <button
          className="orb-toast-close"
          onClick={(e) => {
            e.stopPropagation();
            setToast(null);
          }}
        >
          ✕
        </button>
      </div>
    );
  };

  if (!activeSkin) return null;

  // MULTI-ORB MODE
  if (settings.displayMode === "multi" && sessions.length > 1) {
    const visible = sessions.slice(0, settings.maxOrbs || 4);
    return (
      <div className="orb-root multi-mode" onMouseDown={handleDragStart}>
        {visible.map((s) => (
          <div key={s.id} className="multi-orb-slot">
            <LiquidPetOrb
              ratio={s.perfRatio}
              state={s.watermarkState}
              skin={activeSkin}
              size={84}
              isCoding={
                s.isLive &&
                Date.now() - (s.updatedAt > 1e12 ? s.updatedAt : s.updatedAt * 1000) < 45_000
              }
              pinned={settings.lockedSessionId === s.id}
              cleanedFlash={cleanedId === s.id}
              onClick={handleTogglePopover}
              onDoubleClick={() => handleCompact(s)}
            />
            <div className="multi-orb-tag" title={`${s.projectName} · ${s.model}`}>
              {s.projectName.slice(0, 8)}·{shortModel(s.model).slice(0, 6)}
            </div>
          </div>
        ))}
        {renderCapsule()}
        {renderTopBanner()}
      </div>
    );
  }

  // SINGLE-ORB MODE (1:1 Concept Art Layout)
  const bgAlerts = sessions.filter(
    (s) => s.id !== primarySession?.id && s.watermarkState === "dizzy"
  ).length;
  const activeState = primarySession ? primarySession.watermarkState : "healthy";
  const primaryIsQueued = Boolean(primarySession && queuedIds.includes(primarySession.id));
  const primaryIsBusy = Boolean(primarySession?.isBusy);
  const cliTitle = primarySession
    ? primarySession.hostCli === "claude"
      ? "Claude Code"
      : providerLabel(primarySession.hostCli)
    : "ContextOrb";

  return (
    <div
      className="orb-root single-mode"
      onMouseDown={handleDragStart}
      onWheel={handleWheel}
    >
      <div
        className="single-dock"
        title="ContextOrb v1.1.1 · by elk777 · 单击展开面板 · 双击一键醒脑 · 拖拽移动"
      >
        <LiquidPetOrb
          ratio={primarySession ? primarySession.perfRatio : 0.28}
          state={activeState}
          skin={activeSkin}
          size={90}
          isCoding={Boolean(
            primarySession &&
              primarySession.isLive &&
              Date.now() -
                (primarySession.updatedAt > 1e12
                  ? primarySession.updatedAt
                  : primarySession.updatedAt * 1000) <
                45_000
          )}
          alertBadge={bgAlerts}
          pinned={Boolean(settings.lockedSessionId)}
          cleanedFlash={primarySession ? cleanedId === primarySession.id : false}
          onClick={handleTogglePopover}
          onDoubleClick={() => handleCompact(primarySession)}
        />

        {settings.wingExpanded && (
          <div className={`telemetry-wing wing-${activeState}`} onClick={handleTogglePopover}>
            {/* Row 1: CLI name + Model pill */}
            <div className="wing-row-1">
              <span className="wing-cli-name" title={cliTitle}>
                {cliTitle}
              </span>
              {primarySession && (
                <span className="wing-model-chip" title={primarySession.model}>
                  {shortModel(primarySession.model)}
                </span>
              )}
            </div>

            {/* Row 2: Token budget + Daily cost */}
            <div className="wing-row-2">
              <span
                className="wing-tokens"
                title={
                  primarySession
                    ? `${primarySession.contextSource || "标准窗口"} · 硬上限 ${formatTokens(primarySession.hardWindowLimit)}`
                    : undefined
                }
              >
                {primarySession
                  ? `${formatTokens(primarySession.contextTokens)} / ${formatTokens(primarySession.perfBudget)}`
                  : "0k / 120k"}
              </span>
              <strong
                className={`wing-cost accent-${activeState}`}
                title={
                  primarySession
                    ? `当前会话 ${formatCost(
                        primarySession.sessionCostUsd,
                        settings.currency,
                        settings.usdToCny
                      )} · 今日总计 ${formatCost(
                        monitor.daily.totalCostUsd,
                        settings.currency,
                        settings.usdToCny
                      )}`
                    : `今日总计 ${formatCost(
                        monitor.daily.totalCostUsd,
                        settings.currency,
                        settings.usdToCny
                      )}`
                }
              >
                {formatCost(
                  primarySession ? primarySession.sessionCostUsd : monitor.daily.totalCostUsd,
                  settings.currency,
                  settings.usdToCny
                )}
              </strong>
            </div>

            {/* Row 3: Active project switcher + /compact pill */}
            <div className="wing-row-3">
              {sessions.length > 0 ? (
                <button
                  className="wing-proj-cycle"
                  onClick={(e) => {
                    e.stopPropagation();
                    handleCycleProject();
                  }}
                  title={
                    sessions.length > 1
                      ? `点击切换活跃项目 (${
                          (primarySession
                            ? Math.max(0, sessions.findIndex((s) => s.id === primarySession.id))
                            : 0) + 1
                        }/${sessions.length})`
                      : primarySession?.projectName
                  }
                >
                  <span className={`chip-dot dot-${activeState}`} />
                  <span className="wing-proj-name">{primarySession?.projectName}</span>
                  {sessions.length > 1 && (
                    <span className="wing-proj-count">
                      {(primarySession
                        ? Math.max(0, sessions.findIndex((s) => s.id === primarySession.id))
                        : 0) + 1}
                      /{sessions.length}
                    </span>
                  )}
                </button>
              ) : (
                <span className="wing-hint">双击悬浮球醒脑</span>
              )}
              <button
                className={`wing-compact-pill ${
                  primaryIsQueued ? "is-queued" : primaryIsBusy ? "is-busy" : ""
                }`}
                onClick={(e) => {
                  e.stopPropagation();
                  handleCompact(primarySession, { force: e.altKey });
                }}
                title={
                  primaryIsQueued
                    ? "已预约：本轮结束后自动醒脑 · 点击取消 · Option+点击强制立即发送"
                    : primaryIsBusy
                    ? "任务进行中，点击预约本轮结束后醒脑（不打断对话）· Option+点击强制立即发送"
                    : primarySession?.hostAppName
                    ? `一键醒脑（自动发送到 ${primarySession.hostAppName}）`
                    : "一键醒脑（自动发送 /compact 压缩上下文）"
                }
              >
                {primaryIsQueued ? "⏳ 已预约" : primaryIsBusy ? "⏳ 预约" : "⚡ 醒脑"}
              </button>
            </div>

            <button className="wing-collapse-btn" onClick={toggleWing} title="折叠仪表翼">
              ‹
            </button>
          </div>
        )}

        {!settings.wingExpanded && (
          <button className="wing-expand-btn" onClick={toggleWing} title="展开仪表翼">
            ›
          </button>
        )}
      </div>

      {renderCapsule()}
      {renderTopBanner()}
    </div>
  );
};
