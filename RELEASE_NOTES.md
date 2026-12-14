# ContextOrb v1.0.0

🎉 **ContextOrb 首个正式开源版本 v1.0.0 发布！**

ContextOrb 是一款面向 AI 编程助手（**Claude Code / Codex / Antigravity / DeepSeek**）的轻量级桌面悬浮球与防降智监控仪，基于 **Tauri v2 + Rust + React + WebGL** 构建，100% 本地只读运行、零隐私上传。

---

## 🌟 v1.0.0 亮点一览

- **🫧 活体水晶悬浮球桌宠**：WebGL 实时流体水位 + 绿/黄/红三态 3D 小鹿角色，支持单球切换、多球并排、定时提醒胶囊与本地皮肤包热导入。
- **🧠 动态模型上下文识别 & 40%/60% 防降智策略**：自动读取本机 Claude / Codex / Antigravity 模型窗口配置（兼容 1M / 272k / 200k），内置「均衡 40/60% / 省钱 ≤200k / 手动上限」三档策略。
- **⚡ 零白名单一键醒脑 & 忙时预约醒脑（A+B 模式）**：
  - 进程树溯源精准识别任意宿主终端或桌面应用，`Cmd+V` 免疫中文输入法发送 `/compact`。
  - 实时检测 `isBusy` 运行态，任务进行中自动进入「⏳ 已预约」，本轮结束支持 **自动发送（默认）** 或 **气泡提醒确认** 两种模式，彻底避免「聊天期间无法使用 Compact」报错。
- **💰 精确 Token & 等效成本监控**：区分 `input / output / cache_read / cache_write`，悬浮球跟随展示当前会话成本，面板汇总今日总费与缓存命中率，支持 USD / CNY 切换。
- **🎨 深浅双主题 & 动态防遮挡布局**：深熏黑 / 浅白霜 / 跟随系统三模式，消息条自动根据设置面板开关动态位于球上方或面板上方（底边锚定，永不被 Dock 遮挡）。

---

## 📦 下载安装包

- **macOS (Apple Silicon M1–M4)**: `ContextOrb_1.0.0_aarch64.dmg`
- **macOS (Intel)**: `ContextOrb_1.0.0_x64.dmg`
- **Windows (64-bit)**: `ContextOrb_1.0.0_x64-setup.exe` / `ContextOrb_1.0.0_x64_en-US.msi`

> macOS 首次运行如遇未签名拦截，请右键「打开」或执行 `xattr -cr /Applications/ContextOrb.app`；自动切窗发送 `/compact` 需在「系统设置 → 隐私与安全性 → 辅助功能」勾选 `ContextOrb`。
