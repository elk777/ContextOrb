import React, { useEffect, useState } from "react";
import { SkinPack, WatermarkState } from "../types";
import { CrystalOrbShader } from "./CrystalOrbShader";
import elk3dHealthyUrl from "../assets/elk-3d-healthy.png";
import elk3dSleepyUrl from "../assets/elk-3d.png";
import elk3dDizzyUrl from "../assets/elk-3d-dizzy.png";
import elkSpritesheetUrl from "../assets/elk-spritesheet.png";

interface Props {
  ratio: number;
  state: WatermarkState;
  skin: SkinPack;
  size?: number;
  isCoding?: boolean;
  alertBadge?: number;
  pinned?: boolean;
  cleanedFlash?: boolean;
  onClick?: () => void;
  onDoubleClick?: () => void;
}

const OUTER_GLOW: Record<WatermarkState, { glow: string; caustic: string }> = {
  healthy: {
    glow: "rgba(16, 185, 129, 0.44)",
    caustic: "rgba(52, 211, 153, 0.38)",
  },
  sleepy: {
    glow: "rgba(245, 158, 11, 0.56)",
    caustic: "rgba(251, 191, 36, 0.46)",
  },
  dizzy: {
    glow: "rgba(239, 68, 68, 0.58)",
    caustic: "rgba(248, 113, 113, 0.46)",
  },
};

export const LiquidPetOrb: React.FC<Props> = ({
  ratio,
  state,
  skin,
  size = 92,
  isCoding = false,
  alertBadge = 0,
  pinned = false,
  cleanedFlash = false,
  onClick,
  onDoubleClick,
}) => {
  const [spriteCol, setSpriteCol] = useState(0);

  const visualLevel = Math.max(0.28, Math.min(0.84, ratio));
  const outer = OUTER_GLOW[state];
  const useSpritesheet =
    skin.mode === "spritesheet" || skin.id === "elk-spritesheet";

  useEffect(() => {
    if (!useSpritesheet) return;
    const cols = skin.gridCols || 4;
    const fps = skin.fps || 4;
    const timer = window.setInterval(() => {
      setSpriteCol((c) => (c + 1) % cols);
    }, Math.max(120, Math.round(1000 / fps)));
    return () => window.clearInterval(timer);
  }, [useSpritesheet, skin.gridCols, skin.fps]);

  const spritesheetUrl =
    skin.id === "elk-spritesheet"
      ? elkSpritesheetUrl
      : skin.spritesheetSrc || elkSpritesheetUrl;

  const petImgSrc =
    skin.id === "elk-official" || skin.id === "elk-3d"
      ? state === "healthy"
        ? elk3dHealthyUrl
        : state === "sleepy"
        ? elk3dSleepyUrl
        : elk3dDizzyUrl
      : state === "healthy"
      ? skin.healthySrc || elk3dHealthyUrl
      : state === "sleepy"
      ? skin.sleepySrc || elk3dSleepyUrl
      : skin.dizzySrc || elk3dDizzyUrl;

  const spriteRow =
    state === "dizzy" ? 3 : state === "sleepy" ? 2 : isCoding ? 1 : 0;
  const cols = skin.gridCols || 4;
  const rows = skin.gridRows || 4;

  // Buoyant vertical position: Elk's curled body dips into the wave while its face & glowing antlers ALWAYS stay clearly above!
  const petBottomPct = Math.max(16, Math.min(26, 15 + visualLevel * 12));
  const animClass =
    state === "healthy" && isCoding ? "pet-anim-coding" : `pet-anim-${state}`;

  return (
    <div className="orb-wrapper" style={{ width: size, height: size }}>
      <div
        className={`orb-shell orb-webgl orb-${state} ${cleanedFlash ? "orb-cleaned" : ""}`}
        style={{
          width: size,
          height: size,
          boxShadow: `0 3px 10px ${outer.glow}, 0 0 7px ${outer.caustic}`,
        }}
        onClick={onClick}
        onDoubleClick={onDoubleClick}
        title="单击展开面板 · 双击一键醒脑 (/compact)"
      >
        {/* Layer 1 & 2 (GPU WebGL): Smoked glass interior + rear glowing volumetric liquid */}
        <CrystalOrbShader
          layer="back"
          ratio={visualLevel}
          state={state}
          size={size}
          className="orb-canvas orb-canvas-back"
        />

        {/* Layer 3: Living 3D Luminous-Antler Elk nestled inside the translucent wave */}
        <div
          className={`orb-pet-stage ${animClass}`}
          style={{ bottom: `${petBottomPct}%` }}
        >
          {useSpritesheet ? (
            <div
              className="orb-sprite-frame"
              style={{
                width: Math.round(size * 0.78),
                height: Math.round(size * 0.78),
                backgroundImage: `url(${spritesheetUrl})`,
                backgroundSize: `${cols * 100}% ${rows * 100}%`,
                backgroundPosition: `${(spriteCol / Math.max(1, cols - 1)) * 100}% ${(spriteRow / Math.max(1, rows - 1)) * 100}%`,
                filter: `drop-shadow(0 0 8px ${outer.glow})`,
              }}
            />
          ) : (
            <img
              src={petImgSrc}
              alt="Elk Pet"
              draggable={false}
              className="orb-3d-elk"
              style={{
                width: Math.round(size * 0.78),
                height: Math.round(size * 0.78),
                objectFit: "contain",
                filter: `drop-shadow(0 0 8px ${outer.glow})`,
              }}
            />
          )}

          {/* Living micro-expression particles inside the glass */}
          {!useSpritesheet && state === "sleepy" && (
            <div className="orb-zzz" aria-hidden="true">
              <span>z</span>
              <span>Z</span>
            </div>
          )}
          {!useSpritesheet && state === "dizzy" && (
            <div className="orb-dizzy-stars" aria-hidden="true">
              <span>✦</span>
              <span>✦</span>
            </div>
          )}
          {!useSpritesheet && state === "healthy" && isCoding && (
            <div className="orb-coding-pulse" aria-hidden="true" />
          )}
        </div>

        {/* Layer 4 & 5 (GPU WebGL): Translucent 3D front wave, meniscus, caustics, fireflies & Fresnel glass */}
        <CrystalOrbShader
          layer="front"
          ratio={visualLevel}
          state={state}
          size={size}
          className="orb-canvas orb-canvas-front"
        />

        {cleanedFlash && <div className="orb-cleaned-pill">已清理</div>}
      </div>

      {/* Unclipped badges outside the circular overflow:hidden shell */}
      {alertBadge > 0 && (
        <div className="orb-alert-badge" title={`后台有 ${alertBadge} 个项目快降智`}>
          !{alertBadge}
        </div>
      )}

      {pinned && <div className="orb-pin-badge">📌</div>}
    </div>
  );
};
