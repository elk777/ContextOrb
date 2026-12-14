import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AppSettings, MonitorPayload, SkinPack } from "./types";
import { OrbView } from "./components/OrbView";
import { PopoverView } from "./components/PopoverView";

const DEFAULT_MONITOR: MonitorPayload = {
  sessions: [],
  daily: { totalCostUsd: 0, byProviderUsd: {}, totalTokens: 0, cacheHitRatio: 0 },
  alertCount: 0,
  generatedAt: 0,
};

const DEFAULT_SETTINGS: AppSettings = {
  displayMode: "single",
  maxOrbs: 4,
  onlyActiveSessions: true,
  currency: "USD",
  usdToCny: 7.25,
  budgetMode: "balanced",
  perfBudgetDefault: 160_000,
  activeSkinId: "elk-official",
  lockedSessionId: null,
  wingExpanded: true,
  theme: "auto",
  deepseekLogDir: null,
  compactCommands: {
    claude: "/compact",
    codex: "/compact",
    antigravity: "/compact",
    deepseek: "/compact",
  },
};

const DEFAULT_SKINS: SkinPack[] = [
  {
    id: "elk-official",
    name: "3D 水晶发光小麋鹿 (WebGL 玻璃球)",
    mode: "states",
    builtin: true,
    healthySrc: "/skins/elk-official/elk-3d.png",
    sleepySrc: "/skins/elk-official/elk-3d.png",
    dizzySrc: "/skins/elk-official/elk-3d.png",
  },
  {
    id: "elk-spritesheet",
    name: "小麋鹿 4×4 像素活体动画",
    mode: "spritesheet",
    builtin: true,
    spritesheetSrc: "/skins/elk-official/spritesheet.webp",
    gridCols: 4,
    gridRows: 4,
    fps: 4,
  },
  {
    id: "cyber-cat",
    name: "赛博像素橘猫",
    mode: "states",
    builtin: true,
    healthySrc: "/skins/cyber-cat/healthy.webp",
    sleepySrc: "/skins/cyber-cat/sleepy.webp",
    dizzySrc: "/skins/cyber-cat/dizzy.webp",
  },
];

export const App: React.FC = () => {
  const params = new URLSearchParams(window.location.search);
  const windowType = params.get("window") || "orb";
  const demoState = params.get("demo") as "healthy" | "sleepy" | "dizzy" | null;
  const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

  const initialMonitor: MonitorPayload =
    !isTauri && demoState
      ? {
          sessions: [
            {
              id: "demo-1",
              provider: "claude",
              hostCli: "claude",
              model: "claude-sonnet-4-6",
              projectName: "elk-monitor",
              cwd: "/demo/elk-monitor",
              contextTokens: demoState === "healthy" ? 48_000 : demoState === "sleepy" ? 115_000 : 156_000,
              hardWindowLimit: 200_000,
              perfBudget: 160_000,
              perfRatio: demoState === "healthy" ? 0.30 : demoState === "sleepy" ? 0.72 : 0.98,
              hardRatio: demoState === "healthy" ? 0.24 : demoState === "sleepy" ? 0.58 : 0.78,
              watermarkState: demoState,
              usage: { input: 80_000, output: 12_000, cacheRead: 23_000, cacheWrite: 0 },
              sessionCostUsd: 2.48,
              updatedAt: Date.now(),
              isLive: true,
            },
          ],
          daily: { totalCostUsd: 2.48, byProviderUsd: { claude: 2.48 }, totalTokens: 115_000, cacheHitRatio: 0.2 },
          alertCount: demoState === "dizzy" ? 1 : 0,
          generatedAt: Date.now(),
        }
      : DEFAULT_MONITOR;

  const [monitor, setMonitor] = useState<MonitorPayload>(initialMonitor);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [skins, setSkins] = useState<SkinPack[]>(DEFAULT_SKINS);

  const loadSkins = () => {
    if (!isTauri) return;
    invoke<SkinPack[]>("list_skins")
      .then((list) => {
        if (Array.isArray(list) && list.length > 0) setSkins(list);
      })
      .catch(() => {});
  };

  useEffect(() => {
    const mode = settings.theme || "auto";
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const apply = () => {
      const resolved = mode === "auto" ? (mq.matches ? "light" : "dark") : mode;
      document.documentElement.dataset.theme = resolved;
    };
    apply();
    if (mode === "auto") {
      mq.addEventListener("change", apply);
      return () => mq.removeEventListener("change", apply);
    }
  }, [settings.theme]);

  useEffect(() => {
    if (!isTauri) return;
    invoke<MonitorPayload>("get_monitor_state")
      .then(setMonitor)
      .catch(() => {});
    invoke<AppSettings>("get_settings")
      .then(setSettings)
      .catch(() => {});
    loadSkins();

    const unlistenMonitor = listen<MonitorPayload>("monitor:update", (e) => {
      setMonitor(e.payload);
    });
    const unlistenSettings = listen<AppSettings>("settings:update", (e) => {
      setSettings(e.payload);
    });

    return () => {
      unlistenMonitor.then((fn) => fn()).catch(() => {});
      unlistenSettings.then((fn) => fn()).catch(() => {});
    };
  }, [isTauri]);

  if (windowType === "popover") {
    return (
      <PopoverView
        monitor={monitor}
        settings={settings}
        skins={skins}
        onSettingsChange={setSettings}
        onSkinsRefresh={loadSkins}
      />
    );
  }

  return (
    <OrbView
      monitor={monitor}
      settings={settings}
      skins={skins}
      onSettingsChange={setSettings}
    />
  );
};

export default App;
