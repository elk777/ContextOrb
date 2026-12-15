# ContextOrb v1.1.1

🛠️ **ContextOrb v1.1.1：Windows 关键体验修复（多任务进程识别 + 点击悬浮球弹出面板）**

- **🐛 修复 Windows 多任务终端仅识别 1 个项目的问题**：
  - 为 Windows 补齐原生进程与工作目录（PEB CWD）检测（零黑框弹窗），完整识别 `CLI-Manager` / `Windows Terminal` / `Cursor` / `VS Code` 等宿主下并行开启的多个 Claude / Codex / Antigravity / DeepSeek 任务。
  - 统一处理 Windows 反斜杠 `\`、`\\?\` 前缀与盘符大小写，新增同目录多开标签配额与进程数保底提升，确保并行多任务全部显示。
- **🐛 修复 Windows 鼠标点击悬浮球不弹出信息面板的问题**：
  - 将悬浮球拖拽改为「位移 ≥ 5px 才启动窗口拖拽」，彻底解决 Windows WebView2/Win32 在 `mousedown` 立即 `startDragging()` 吞掉单击与双击事件的问题。
  - 强化 Windows 多倍缩放下的弹窗置顶与首开坐标复核。

---

# ContextOrb v1.1.0

🧪 **ContextOrb v1.1.0 发布：新增「权威模型智力检测（IQ Probe）」与图文报告！**

针对「上下文很少时模型仍疑似降智 / 量化 / 路由降级」的痛点，v1.1.0 在不读取任何用户 API Key 的前提下，新增了低频、串行、隔离的辅助模型智力验证能力。

---

## 🌟 v1.1.0 新增亮点

- **🧪 权威程序化动态题库（零低级触发词）**：覆盖 **GSM-Symbolic**（多步算术）、**CRUXEval**（代码干跑）、**BBH Logic**（形式逻辑）、**IFEval**（多约束 JSON）四大维度，每次随机生成参数并由 Rust 确定性判分，彻底杜绝“你是谁 / 数草莓”等易触发风控的模板词。
- **📚 用户自定义题库**：支持 JSON 文件批量导入与面板内增删改，提供 5 种确定性判分模式（`exact` / `number` / `pattern` / `contains_all` / `json_fields`）。
- **🛡️ 双通道零密钥执行 & 风控保护**：
  - **🟢 原会话子代理模式（默认推荐）**：自动切窗向当前活跃终端/客户端（CLI-Manager / Codex / iTerm2 / Cursor 等）发送 1 条极简委托指令，优先由主 Agent 拉起无上下文子代理作答，100% 原生客户端指纹，兼容客户端校验严格的公益站/中转站；任务忙时支持 **「立即排队发送」** 或 **「预约本轮结束后自动发」**，后台自动监听本地会话日志收卷出图，并支持「手动粘贴回复立即出图」兜底。
  - **⚡ 独立无头 CLI 模式**：零密钥通过原生 CLI（`claude -p` / `codex exec --ephemeral` / `agy --print`）串行执行（并发=1 + 1.5s 间隔），遇 `401 / 403 / 429` 瞬时熔断止损（错误不计 0 分）。
  - 每次运行前（含内置题与自定义题）强制勾选风险与免责声明，并提供 **「📋 仅复制题目」** 零调用兜底模式。
- **📊 图文可视化报告 & 一键导出**：圆形总分仪表、四维 SVG 雷达图（叠加历史基线）、最近 5 次趋势曲线、逐题 Diff 折叠对比，支持 **2x Retina PNG 长图导出** 与 **Markdown 报告复制**。
- **🔄 内置 GitHub Releases 检测更新与一键下载**：面板底栏与设置页新增版本 / 作者（`elk777`）/ 开源地址展示，支持启动静默检测与手动检查 GitHub 最新 Release，自动匹配当前平台安装包并带进度条下载到 `~/Downloads`，一键打开安装包即可覆盖替换旧版。

---

## 📦 v1.1.0 下载安装包

- **macOS (Apple Silicon M1–M4)**: `ContextOrb_1.1.0_aarch64.dmg`
- **macOS (Intel)**: `ContextOrb_1.1.0_x64.dmg`
- **Windows (64-bit)**: `ContextOrb_1.1.0_x64-setup.exe` / `ContextOrb_1.1.0_x64_en-US.msi`

> ⚠️ **免责声明**：部分第三方中转站/公益站可能明令禁止智力/降智检测，请务必先确认服务商条款；用户自行选择运行（含内置题与自定义题）所产生的账号封禁、限流或费用等后果均由用户自行承担，本工具不承担任何责任。

---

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
