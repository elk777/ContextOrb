import React, { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import claudeLogo from "../assets/brands/claude-color.svg";
import antigravityLogo from "../assets/brands/antigravity-color.svg";
import deepseekLogo from "../assets/brands/deepseek-color.svg";
import { IqProbeView } from "./IqProbeView";
import {
  AppAboutInfo,
  AppSettings,
  CompactResult,
  MonitorPayload,
  ProviderKind,
  SessionSnapshot,
  SkinPack,
  UpdateCheckResult,
  UpdateDownloadProgress,
  WatermarkState,
  formatBytes,
  formatCost,
  formatTokens,
  providerLabel,
  shortModel,
} from "../types";

interface Props {
  monitor: MonitorPayload;
  settings: AppSettings;
  skins: SkinPack[];
  onSettingsChange: (s: AppSettings) => void;
  onSkinsRefresh: () => void;
}

type FilterTab = "all" | ProviderKind;

const BrandIcon: React.FC<{ provider: ProviderKind; active?: boolean }> = ({
  provider,
  active,
}) => {
  if (provider === "claude") {
    return (
      <img
        src={claudeLogo}
        alt="Claude"
        width={26}
        height={26}
        draggable={false}
        style={{
          filter: active
            ? "drop-shadow(0 0 8px rgba(217,119,87,0.85))"
            : "drop-shadow(0 0 3px rgba(217,119,87,0.28))",
        }}
      />
    );
  }
  if (provider === "codex") {
    // Official OpenAI / Codex SVG (uses currentColor for automatic dark/light adaptation)
    return (
      <svg width="25" height="25" viewBox="0 0 24 24" fill="currentColor" fillRule="evenodd">
        <path d="M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z" />
      </svg>
    );
  }
  if (provider === "antigravity") {
    return (
      <img
        src={antigravityLogo}
        alt="Antigravity"
        width={26}
        height={26}
        draggable={false}
        style={{
          filter: active
            ? "drop-shadow(0 0 8px rgba(96,165,250,0.75))"
            : undefined,
        }}
      />
    );
  }
  return (
    <img
      src={deepseekLogo}
      alt="DeepSeek"
      width={26}
      height={26}
      draggable={false}
      style={{
        filter: active
          ? "drop-shadow(0 0 8px rgba(77,107,254,0.8))"
          : undefined,
      }}
    />
  );
};

const MenuIcon: React.FC<{ kind: "sparkle" | "bolt" | "gear" }> = ({ kind }) => {
  if (kind === "sparkle") {
    return (
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none">
        <path
          d="M12 2.5L14.3 9.7L21.5 12L14.3 14.3L12 21.5L9.7 14.3L2.5 12L9.7 9.7L12 2.5Z"
          fill="currentColor"
        />
      </svg>
    );
  }
  if (kind === "bolt") {
    return (
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none">
        <path
          d="M13.2 2.5L5.5 13.2H11.5L10.8 21.5L18.5 10.8H12.5L13.2 2.5Z"
          fill="currentColor"
        />
      </svg>
    );
  }
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none">
      <path
        d="M12 15.2a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4Z"
        stroke="currentColor"
        strokeWidth="1.8"
      />
      <path
        d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.26.604.852.997 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
};

export const PopoverView: React.FC<Props> = ({
  monitor,
  settings,
  skins,
  onSettingsChange,
  onSkinsRefresh,
}) => {
  const [tab, setTab] = useState<FilterTab>("all");
  const [view, setView] = useState<"sessions" | "settings" | "iq">("sessions");
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [aboutInfo, setAboutInfo] = useState<AppAboutInfo>({
    version: "1.1.0",
    author: "elk777",
    repoUrl: "https://github.com/elk777/ContextOrb",
    license: "MIT",
    platformLabel: "macOS",
  });
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [downloadProg, setDownloadProg] = useState<UpdateDownloadProgress | null>(null);
  const [downloadedPath, setDownloadedPath] = useState<string | null>(null);
  const [banner, setBanner] = useState<{
    toast: string | null;
    capsule: { kind: WatermarkState; text: string } | null;
    readyPrompt?: { sessionId: string; projectName: string } | null;
    queuedIds?: string[];
  }>({ toast: null, capsule: null, readyPrompt: null, queuedIds: [] });

  const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

  const flashStatus = (msg: string, ms = 3400) => {
    setStatusMsg(msg);
    window.setTimeout(() => setStatusMsg((cur) => (cur === msg ? null : cur)), ms);
  };

  useEffect(() => {
    if (!isTauri) return;
    invoke<AppAboutInfo>("get_about_info")
      .then((info) => {
        if (info?.version) setAboutInfo(info);
      })
      .catch(() => {});

    const unlistenProg = listen<UpdateDownloadProgress>("updater:progress", (e) => {
      if (!e.payload) return;
      setDownloadProg(e.payload);
      if (e.payload.phase === "done" && e.payload.savedPath) {
        setDownloadedPath(e.payload.savedPath);
      }
    });

    // Silent update check once ~12s after startup (swallows offline errors silently)
    const silentTimer = window.setTimeout(() => {
      invoke<UpdateCheckResult>("check_github_update")
        .then((res) => {
          setUpdateInfo(res);
          setUpdateError(null);
        })
        .catch(() => {});
    }, 12_000);

    return () => {
      window.clearTimeout(silentTimer);
      unlistenProg.then((fn) => fn()).catch(() => {});
    };
  }, [isTauri]);

  const handleOpenUrl = async (url: string) => {
    if (isTauri) {
      try {
        await invoke("open_external_url", { url });
        return;
      } catch (err) {
        flashStatus(`无法打开链接：${String(err)}`);
        return;
      }
    }
    window.open(url, "_blank", "noopener,noreferrer");
  };

  const handleCopyRepo = async () => {
    try {
      await writeText(aboutInfo.repoUrl);
      flashStatus("已复制 GitHub 开源地址");
    } catch {
      flashStatus(aboutInfo.repoUrl);
    }
  };

  const handleCheckUpdate = async (manual = true) => {
    if (!isTauri || checkingUpdate) return;
    setCheckingUpdate(true);
    setUpdateError(null);
    try {
      const res = await invoke<UpdateCheckResult>("check_github_update");
      setUpdateInfo(res);
      if (manual) {
        if (res.hasUpdate) {
          flashStatus(`发现新版本 v${res.latestVersion}，可自动下载安装`);
        } else {
          flashStatus(`当前已是最新版本 v${res.currentVersion}`);
        }
      }
    } catch (err) {
      const msg = String(err);
      setUpdateError(msg);
      if (manual) flashStatus(msg, 4500);
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleDownloadUpdate = async () => {
    if (!isTauri || !updateInfo?.assetUrl || !updateInfo?.assetName) {
      if (updateInfo?.releaseUrl) {
        await handleOpenUrl(updateInfo.releaseUrl);
      }
      return;
    }
    setUpdateError(null);
    setDownloadedPath(null);
    setDownloadProg({
      phase: "downloading",
      downloadedBytes: 0,
      totalBytes: updateInfo.assetSize || 0,
      pct: 0,
      savedPath: null,
      message: `正在下载 ${updateInfo.assetName}…`,
    });
    try {
      const saved = await invoke<string>("download_update_asset", {
        assetUrl: updateInfo.assetUrl,
        assetName: updateInfo.assetName,
        expectedSize: updateInfo.assetSize || 0,
      });
      setDownloadedPath(saved);
      flashStatus("新版本安装包已下载完成，点击打开安装替换旧版", 4500);
    } catch (err) {
      const msg = String(err);
      setUpdateError(msg);
      setDownloadProg(null);
      flashStatus(msg, 4500);
    }
  };

  const handleOpenInstaller = async () => {
    if (!isTauri || !downloadedPath) return;
    try {
      await invoke("open_downloaded_installer", { path: downloadedPath });
      flashStatus("已打开安装包，请拖入 / 运行并替换旧版本", 4500);
    } catch (err) {
      flashStatus(`无法打开安装包：${String(err)}`, 4500);
    }
  };

  useEffect(() => {
    if (!isTauri) return;
    const u = listen<{
      toast: string | null;
      capsule: { kind: WatermarkState; text: string } | null;
      readyPrompt?: { sessionId: string; projectName: string } | null;
      queuedIds?: string[];
    }>("contextorb:banner", (e) => {
      setBanner(e.payload || { toast: null, capsule: null, readyPrompt: null, queuedIds: [] });
    });
    return () => {
      u.then((fn) => fn()).catch(() => {});
    };
  }, [isTauri]);

  const activeTopReady = banner.readyPrompt || null;
  const activeTopToast = !activeTopReady ? banner.toast : null;
  const activeTopCapsule = !activeTopReady && !activeTopToast ? banner.capsule : null;
  const queuedIds = banner.queuedIds || [];

  useEffect(() => {
    if (!isTauri) return;
    const extraH = activeTopReady || activeTopToast ? 58 : activeTopCapsule ? 46 : 0;
    const w = view === "iq" ? 452 : 368;
    const baseH = view === "iq" ? 628 : view === "settings" ? 448 : 368;
    invoke("resize_popover_window", { width: w, height: baseH + extraH }).catch(() => {});
  }, [isTauri, view, Boolean(activeTopReady), Boolean(activeTopToast), Boolean(activeTopCapsule)]);

  const dismissBanner = () => {
    setBanner((prev) => ({ ...prev, toast: null, capsule: null, readyPrompt: null }));
    if (isTauri) {
      emit("contextorb:banner-dismiss").catch(() => {});
    }
  };

  const closePopover = () => {
    if (isTauri) {
      invoke("hide_popover").catch(() => {});
    }
  };

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") closePopover();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isTauri]);

  const filtered = useMemo(() => {
    if (tab === "all") return monitor.sessions;
    return monitor.sessions.filter((s) => s.provider === tab);
  }, [monitor.sessions, tab]);

  const primarySession = filtered[0] || monitor.sessions[0] || null;

  const saveSettings = async (next: AppSettings) => {
    onSettingsChange(next);
    if (isTauri) {
      await invoke("update_settings", { newSettings: next }).catch(() => {});
    }
  };

  const handlePin = (sessionId: string) => {
    const nextLocked = settings.lockedSessionId === sessionId ? null : sessionId;
    saveSettings({ ...settings, lockedSessionId: nextLocked });
  };

  const handleCompact = async (s: SessionSnapshot | null, opts?: { force?: boolean }) => {
    if (!s) return;
    // Delegate to OrbView in Tauri so queued-compact state & banners stay unified across windows
    if (isTauri) {
      await emit("contextorb:compact-request", {
        sessionId: s.id,
        force: Boolean(opts?.force),
      }).catch(() => {});
      return;
    }
    try {
      const res = await invoke<CompactResult>("trigger_compact", {
        hostCli: s.hostCli,
        projectName: s.projectName,
        hostAppPid: s.hostAppPid ?? null,
        hostAppName: s.hostAppName ?? null,
      });
      if (!res.ok) {
        const cmd = settings.compactCommands[s.hostCli] || "/compact";
        await writeText(cmd).catch(() => {});
      }
      setStatusMsg(res.message);
      window.setTimeout(() => setStatusMsg(null), 3200);
    } catch {
      await writeText("/compact").catch(() => {});
      setStatusMsg("已复制 /compact 到剪贴板");
    }
  };

  const handleImportSkin = async () => {
    try {
      const selected = await open({ directory: true, multiple: false });
      if (typeof selected === "string") {
        const pack = await invoke<SkinPack>("import_skin", { folderPath: selected });
        onSkinsRefresh();
        await saveSettings({ ...settings, activeSkinId: pack.id });
        setStatusMsg(`已导入皮肤：${pack.name}`);
      }
    } catch (err) {
      setStatusMsg(`导入失败：${String(err)}`);
    }
  };

  const handlePickDeepSeekDir = async () => {
    const selected = await open({ directory: true, multiple: false });
    if (typeof selected === "string") {
      await saveSettings({ ...settings, deepseekLogDir: selected });
      setStatusMsg("已更新 DeepSeek 独立日志目录");
    }
  };

  const cachePct = Math.round((monitor.daily.cacheHitRatio || 0) * 100);

  return (
    <div className="popover-frame">
      {activeTopReady && (
        <div
          className="orb-toast orb-toast-ready popover-top-banner"
          onClick={() => {
            const target =
              monitor.sessions.find((s) => s.id === activeTopReady.sessionId) || primarySession;
            dismissBanner();
            handleCompact(target, { force: true });
          }}
          title="点击立即切窗发送 /compact"
        >
          <span className="orb-toast-ico">✨</span>
          <span className="orb-toast-text">
            {activeTopReady.projectName} 本轮已结束，点我立即醒脑
          </span>
          <button
            className="orb-toast-ready-btn"
            onClick={(e) => {
              e.stopPropagation();
              const target =
                monitor.sessions.find((s) => s.id === activeTopReady.sessionId) || primarySession;
              dismissBanner();
              handleCompact(target, { force: true });
            }}
          >
            ⚡ 醒脑
          </button>
          <button
            className="orb-toast-close"
            onClick={(e) => {
              e.stopPropagation();
              dismissBanner();
            }}
          >
            ✕
          </button>
        </div>
      )}

      {activeTopToast && (
        <div
          className="orb-toast popover-top-banner"
          onClick={dismissBanner}
          title="点击关闭提示"
        >
          <span className="orb-toast-ico">⚡</span>
          <span className="orb-toast-text">{activeTopToast}</span>
          {activeTopToast.includes("辅助功能") && isTauri && (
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
              dismissBanner();
            }}
          >
            ✕
          </button>
        </div>
      )}

      {activeTopCapsule && (
        <div
          className={`orb-capsule popover-top-capsule capsule-${activeTopCapsule.kind}`}
          onClick={() => {
            dismissBanner();
            if (
              (activeTopCapsule.kind === "sleepy" || activeTopCapsule.kind === "dizzy") &&
              primarySession
            ) {
              handleCompact(primarySession);
            }
          }}
          title={
            activeTopCapsule.kind === "healthy" ? "点击关闭" : "点击立即 ⚡ 醒脑"
          }
        >
          <span className="orb-capsule-dot">
            {activeTopCapsule.kind === "dizzy"
              ? "🔴"
              : activeTopCapsule.kind === "sleepy"
              ? "🟡"
              : "🟢"}
          </span>
          <span className="orb-capsule-text">{activeTopCapsule.text}</span>
          <button
            className="orb-capsule-close"
            onClick={(e) => {
              e.stopPropagation();
              dismissBanner();
            }}
          >
            ✕
          </button>
        </div>
      )}

      <div className="popover-shell">
        <button className="pop-close-x" onClick={closePopover} title="关闭面板 (Esc)">
          ✕
        </button>

        {view === "sessions" ? (
          <>
            {/* Top 4 Brand Icon Tiles (1:1 Concept Art) */}
            <div className="brand-grid">
              {(["claude", "codex", "antigravity", "deepseek"] as ProviderKind[]).map((p) => {
                const isSelected = tab === p;
                return (
                  <button
                    key={p}
                    className={`brand-tile ${isSelected ? "active" : ""}`}
                    onClick={() => setTab(isSelected ? "all" : p)}
                    title={isSelected ? "再次点击显示全部" : `筛选 ${providerLabel(p)}`}
                  >
                    <BrandIcon provider={p} active={isSelected} />
                    <span>{providerLabel(p)}</span>
                  </button>
                );
              })}
            </div>

            <div className="pop-divider" />

            {/* Clean Action Rows (1:1 Concept Art style) */}
            <div className="action-menu">
              <button
                className="action-row"
                onClick={() =>
                  saveSettings({
                    ...settings,
                    onlyActiveSessions: !settings.onlyActiveSessions,
                  })
                }
              >
                <span className="action-left">
                  <span className="action-ico"><MenuIcon kind="sparkle" /></span>
                  <span>
                    {settings.onlyActiveSessions
                      ? `正在进行 (${monitor.sessions.length})`
                      : `今日全部 (${monitor.sessions.length})`}
                  </span>
                </span>
                <span className="action-right">
                  {formatCost(monitor.daily.totalCostUsd, settings.currency, settings.usdToCny)} · 缓存 {cachePct}% ›
                </span>
              </button>

              <button
                className="action-row"
                onClick={(e) => handleCompact(primarySession, { force: e.altKey })}
              >
                <span className="action-left">
                  <span className="action-ico"><MenuIcon kind="bolt" /></span>
                  <span>Quick Action</span>
                </span>
                <span className="action-right">
                  {primarySession && queuedIds.includes(primarySession.id)
                    ? `⏳ 已预约 · ${primarySession.projectName}`
                    : primarySession?.isBusy
                    ? `⏳ 预约醒脑 · ${primarySession.projectName}`
                    : `⚡ 醒脑 · ${primarySession ? primarySession.projectName : "Idle"}`}
                </span>
              </button>

              <button
                className="action-row"
                onClick={() => setView("iq")}
                title="对当前项目模型发起权威推理题快筛（需先确认风险告知，零密钥访问）"
              >
                <span className="action-left">
                  <span className="action-ico">🧪</span>
                  <span>智力检测 (IQ Probe)</span>
                </span>
                <span className="action-right">
                  防降智体检 · 自定义题库 ›
                </span>
              </button>

              <button
                className="action-row"
                onClick={() => setView("settings")}
              >
                <span className="action-left">
                  <span className="action-ico"><MenuIcon kind="gear" /></span>
                  <span>Settings</span>
                </span>
                <span className="action-right">主题 · 单/多球 · 皮肤 ›</span>
              </button>
            </div>

            {filtered.length > 0 && (
              <>
                <div className="pop-divider" />
                <div className="sessions-list">
                  {filtered.map((s) => {
                    const pct = Math.min(100, Math.round(s.perfRatio * 100));
                    const pinned = settings.lockedSessionId === s.id;
                    return (
                      <div key={s.id} className={`session-row state-${s.watermarkState}`}>
                        <div className="session-top">
                          <div className="session-title">
                            {s.isLive && <span className="live-dot" title="进程运行中" />}
                            <span className="session-proj">{s.projectName}</span>
                            <span className="session-tag">
                              {providerLabel(s.hostCli)} · {shortModel(s.model)}
                            </span>
                          </div>
                          <span className="session-cost">
                            {formatCost(s.sessionCostUsd, settings.currency, settings.usdToCny)}
                          </span>
                        </div>

                        <div className="session-meter">
                          <div className="meter-track">
                            <div className={`meter-fill fill-${s.watermarkState}`} style={{ width: `${pct}%` }} />
                          </div>
                          <span
                            className="meter-nums"
                            title={
                              s.contextSource
                                ? `上下文来源：${s.contextSource} · 硬窗口 ${formatTokens(s.hardWindowLimit)}`
                                : `硬窗口 ${formatTokens(s.hardWindowLimit)}`
                            }
                          >
                            {pct}% · {formatTokens(s.contextTokens)}/{formatTokens(s.perfBudget)}
                          </span>
                          <button
                            className={`mini-btn ${pinned ? "pinned" : ""}`}
                            onClick={() => handlePin(s.id)}
                            title={pinned ? "取消锁定" : "锁定到主球"}
                          >
                            📌
                          </button>
                          <button
                            className={`mini-btn compact ${
                              queuedIds.includes(s.id)
                                ? "is-queued"
                                : s.isBusy
                                ? "is-busy"
                                : ""
                            }`}
                            onClick={(e) => handleCompact(s, { force: e.altKey })}
                            title={
                              queuedIds.includes(s.id)
                                ? "已预约：本轮结束后自动醒脑 · 点击取消 · Option+点击强制立即发送"
                                : s.isBusy
                                ? "任务进行中，点击预约本轮结束后醒脑 · Option+点击强制立即发送"
                                : s.hostAppName
                                ? `一键醒脑（自动发送到 ${s.hostAppName}）`
                                : "一键醒脑（自动发送 /compact）"
                            }
                          >
                            {queuedIds.includes(s.id)
                              ? "⏳ 已预约"
                              : s.isBusy
                              ? "⏳ 预约"
                              : "⚡ 醒脑"}
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </>
            )}

            <div className="pop-footer">
              <span
                className="pop-footer-left"
                title={`ContextOrb v${aboutInfo.version} · 作者 ${aboutInfo.author} · ${aboutInfo.license} 开源`}
              >
                ContextOrb v{aboutInfo.version} · by {aboutInfo.author}
              </span>
              <div className="pop-footer-actions">
                <button
                  className="pop-footer-link"
                  onClick={() => handleOpenUrl(aboutInfo.repoUrl)}
                  title={`打开开源仓库 ${aboutInfo.repoUrl}`}
                >
                  GitHub ↗
                </button>
                {updateInfo?.hasUpdate ? (
                  <button
                    className="pop-footer-update has-update"
                    onClick={() => setView("settings")}
                    title={`发现新版本 v${updateInfo.latestVersion}，点击前往下载更新`}
                  >
                    🆕 v{updateInfo.latestVersion}
                  </button>
                ) : (
                  <button
                    className="pop-footer-update"
                    onClick={() => handleCheckUpdate(true)}
                    disabled={checkingUpdate}
                    title="检测 GitHub Releases 是否有新版本"
                  >
                    {checkingUpdate ? "检测中…" : "🔄 更新"}
                  </button>
                )}
              </div>
            </div>
          </>
        ) : view === "iq" ? (
          <IqProbeView
            sessions={monitor.sessions}
            initialSession={primarySession}
            onBack={() => setView("sessions")}
            onToast={(msg) => {
              setStatusMsg(msg);
              window.setTimeout(() => setStatusMsg(null), 4000);
            }}
          />
        ) : (
          <>
            <div className="pop-header">
              <button className="icon-btn" onClick={() => setView("sessions")} title="返回">
                ← 返回
              </button>
              <div className="pop-title">⚙ Settings</div>
              <div style={{ width: 28 }} />
            </div>

            <div className="settings-panel">
              <div className="setting-block">
                <div className="setting-label">外观主题（适配纯白 / 深色背景）</div>
                <div className="seg-row">
                  <button
                    className={`seg-opt ${(settings.theme || "auto") === "auto" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, theme: "auto" })}
                  >
                    跟随系统
                  </button>
                  <button
                    className={`seg-opt ${settings.theme === "dark" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, theme: "dark" })}
                  >
                    深熏黑
                  </button>
                  <button
                    className={`seg-opt ${settings.theme === "light" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, theme: "light" })}
                  >
                    浅白霜
                  </button>
                </div>
              </div>

              <div className="setting-block">
                <div className="setting-label">会话列表过滤范围</div>
                <div className="seg-row">
                  <button
                    className={`seg-opt ${settings.onlyActiveSessions ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, onlyActiveSessions: true })}
                  >
                    仅正在进行 (默认)
                  </button>
                  <button
                    className={`seg-opt ${!settings.onlyActiveSessions ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, onlyActiveSessions: false })}
                  >
                    包含今日历史
                  </button>
                </div>
              </div>

              <div className="setting-block">
                <div className="setting-label">多项目桌面展示模式</div>
                <div className="seg-row">
                  <button
                    className={`seg-opt ${settings.displayMode === "single" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, displayMode: "single" })}
                  >
                    单球智能跟随
                  </button>
                  <button
                    className={`seg-opt ${settings.displayMode === "multi" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, displayMode: "multi" })}
                  >
                    多球并排 (最多 {settings.maxOrbs})
                  </button>
                </div>
              </div>

              <div className="setting-block">
                <div className="setting-label">
                  防降智水位策略（自动读取本机模型上下文配置）
                </div>
                <div className="seg-row">
                  <button
                    className={`seg-opt ${(settings.budgetMode || "balanced") === "balanced" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, budgetMode: "balanced" })}
                    title="按各模型真实窗口的 40% 黄 / 60% 红（1M 模型自动释放至 600k）"
                  >
                    均衡 40/60%
                  </button>
                  <button
                    className={`seg-opt ${settings.budgetMode === "cost_saver" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, budgetMode: "cost_saver" })}
                    title="1M 模型压在 200k 以内，避开长上下文 2× 阶梯加价"
                  >
                    省钱 ≤200k
                  </button>
                  <button
                    className={`seg-opt ${settings.budgetMode === "custom" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, budgetMode: "custom" })}
                    title="手动指定全局防降智红线（支持 60k ~ 1M）"
                  >
                    手动上限
                  </button>
                </div>
                {settings.budgetMode === "custom" && (
                  <>
                    <div className="setting-label" style={{ marginTop: 4 }}>
                      自定义红线预算：<strong>{formatTokens(settings.perfBudgetDefault)}</strong>
                    </div>
                    <input
                      type="range"
                      min={60000}
                      max={1000000}
                      step={20000}
                      value={settings.perfBudgetDefault}
                      onChange={(e) =>
                        saveSettings({ ...settings, perfBudgetDefault: Number(e.target.value) })
                      }
                    />
                  </>
                )}
              </div>

              <div className="setting-block">
                <div className="setting-label">
                  忙时醒脑策略（对话/任务进行中点醒脑）
                </div>
                <div className="seg-row">
                  <button
                    className={`seg-opt ${(settings.queuedCompactMode || "auto") === "auto" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, queuedCompactMode: "auto" })}
                    title="模式 A：本轮任务结束后缓冲 1.2s 自动切窗发送 /compact"
                  >
                    自动发送 (默认)
                  </button>
                  <button
                    className={`seg-opt ${settings.queuedCompactMode === "notify" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, queuedCompactMode: "notify" })}
                    title="模式 B：本轮任务结束后弹上方气泡，点击后再切窗发送（不抢焦点）"
                  >
                    结束提醒
                  </button>
                </div>
              </div>

              <div className="setting-block">
                <div className="setting-label">成本显示币种</div>
                <div className="seg-row">
                  <button
                    className={`seg-opt ${settings.currency === "USD" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, currency: "USD" })}
                  >
                    USD ($)
                  </button>
                  <button
                    className={`seg-opt ${settings.currency === "CNY" ? "active" : ""}`}
                    onClick={() => saveSettings({ ...settings, currency: "CNY" })}
                  >
                    CNY (¥)
                  </button>
                </div>
              </div>

              <div className="setting-block">
                <div className="setting-label">活体桌宠皮肤包 (兼容 CodexPet 格式)</div>
                <div className="skin-list">
                  {skins.map((sk) => (
                    <button
                      key={sk.id}
                      className={`skin-opt ${settings.activeSkinId === sk.id ? "active" : ""}`}
                      onClick={() => saveSettings({ ...settings, activeSkinId: sk.id })}
                    >
                      <span>{sk.name}</span>
                      <span className="skin-mode-tag">{sk.mode === "spritesheet" ? "精灵图" : "3D"}</span>
                    </button>
                  ))}
                </div>
                <button className="import-btn" onClick={handleImportSkin}>
                  + 导入本地皮肤文件夹
                </button>
              </div>

              <div className="setting-block">
                <div className="setting-label">macOS 自动醒脑权限</div>
                <button
                  className="import-btn"
                  onClick={() => isTauri && invoke("open_accessibility_settings").catch(() => {})}
                >
                  🔓 一键打开「隐私与安全性 → 辅助功能」授权
                </button>
              </div>

              <div className="setting-block">
                <div className="setting-label">独立 DeepSeek CLI 日志目录</div>
                <button className="import-btn" onClick={handlePickDeepSeekDir}>
                  {settings.deepseekLogDir || "选择自定义目录 (默认 ~/.deepseek/sessions)"}
                </button>
              </div>

              <div className="setting-block">
                <div className="setting-label">关于 ContextOrb & 软件更新</div>
                <div className="about-card">
                  <div className="about-head">
                    <div className="about-title-row">
                      <span className="about-title">ContextOrb</span>
                      <span className="about-ver-pill">v{aboutInfo.version}</span>
                      <span className="about-license-pill">{aboutInfo.license}</span>
                    </div>
                    <span className="about-author">by {aboutInfo.author}</span>
                  </div>

                  <div className="about-meta">
                    运行平台：{aboutInfo.platformLabel} · 纯本地开源
                  </div>

                  <div className="about-links">
                    <button
                      className="about-link-btn"
                      onClick={() => handleOpenUrl(aboutInfo.repoUrl)}
                      title={aboutInfo.repoUrl}
                    >
                      🔗 github.com/elk777/ContextOrb ↗
                    </button>
                    <button
                      className="about-copy-btn"
                      onClick={handleCopyRepo}
                      title="复制开源仓库地址"
                    >
                      📋 复制
                    </button>
                  </div>

                  <div className="update-panel">
                    <div className="update-status-row">
                      <span className="update-status-text">
                        {checkingUpdate
                          ? "正在连接 GitHub Releases 检测版本…"
                          : updateInfo?.hasUpdate
                          ? `🎉 发现新版本 v${updateInfo.latestVersion}（当前 v${updateInfo.currentVersion}）`
                          : updateInfo
                          ? `✅ 已是最新版本 v${updateInfo.currentVersion}`
                          : `当前版本 v${aboutInfo.version}`}
                      </span>
                      <button
                        className="update-check-btn"
                        onClick={() => handleCheckUpdate(true)}
                        disabled={checkingUpdate || downloadProg?.phase === "downloading"}
                      >
                        {checkingUpdate ? "检测中…" : "🔄 检查更新"}
                      </button>
                    </div>

                    {updateError && <div className="update-err">{updateError}</div>}

                    {updateInfo?.hasUpdate && (
                      <div className="update-available-box">
                        {updateInfo.releaseNotes && (
                          <div className="update-notes">
                            {updateInfo.releaseNotes.slice(0, 220)}
                            {updateInfo.releaseNotes.length > 220 ? "…" : ""}
                          </div>
                        )}

                        {downloadProg?.phase === "downloading" && (
                          <div className="update-prog-wrap">
                            <div className="update-prog-meta">
                              <span>{downloadProg.message || "正在下载安装包…"}</span>
                              <span>
                                {downloadProg.totalBytes > 0
                                  ? `${downloadProg.pct}% · ${formatBytes(downloadProg.downloadedBytes)} / ${formatBytes(downloadProg.totalBytes)}`
                                  : formatBytes(downloadProg.downloadedBytes)}
                              </span>
                            </div>
                            <div className="update-prog-track">
                              <div
                                className="update-prog-fill"
                                style={{
                                  width: `${Math.max(4, downloadProg.pct || 8)}%`,
                                }}
                              />
                            </div>
                          </div>
                        )}

                        {downloadedPath ? (
                          <div className="update-done-box">
                            <button className="update-primary-btn" onClick={handleOpenInstaller}>
                              📦 打开安装包并替换旧版
                            </button>
                            <div className="update-install-tip">
                              已保存至：{downloadedPath}。打开后将 ContextOrb 拖入 Applications（或运行安装向导）覆盖替换旧版即可。
                            </div>
                          </div>
                        ) : (
                          <div className="update-actions">
                            {updateInfo.assetUrl && updateInfo.assetName && (
                              <button
                                className="update-primary-btn"
                                onClick={handleDownloadUpdate}
                                disabled={downloadProg?.phase === "downloading"}
                              >
                                {downloadProg?.phase === "downloading"
                                  ? `下载中 ${downloadProg.pct}%…`
                                  : `⬇️ 自动下载 (${formatBytes(updateInfo.assetSize)})`}
                              </button>
                            )}
                            <button
                              className="update-secondary-btn"
                              onClick={() => handleOpenUrl(updateInfo.releaseUrl)}
                            >
                              🌐 打开 Release 页
                            </button>
                          </div>
                        )}
                      </div>
                    )}
                  </div>
                </div>

                <div className="iq-bank-notice" style={{ marginTop: 6 }}>
                  ContextOrb 为纯本地开源工具，不收集遥测数据，不读取或上传任何 API 密钥。使用「智力检测」功能调用第三方中转站/公益站时，请务必确认符合其服务条款；任何扣费、限流或封号风险均由用户自行承担，本工具不承担任何责任。
                </div>
              </div>
            </div>
          </>
        )}

        {statusMsg && <div className="pop-status">{statusMsg}</div>}
      </div>
    </div>
  );
};
