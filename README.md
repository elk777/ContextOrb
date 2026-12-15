<div align="center">

<img src="./src-tauri/icons/128x128@2x.png" alt="ContextOrb Logo" width="108" height="108" />

# ContextOrb

**AI 编程助手的「防降智」活体桌面悬浮球 & 本地 Token / 成本监控仪**

[![Version](https://img.shields.io/badge/release-v1.1.0-10b981?style=flat-square)](../../releases)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows-3b82f6?style=flat-square)](../../releases)
[![Tauri](https://img.shields.io/badge/Tauri-v2-24c8db?style=flat-square)](https://v2.tauri.app/)
[![License](https://img.shields.io/badge/license-MIT-f59e0b?style=flat-square)](./LICENSE)

*实时感知 **Claude Code / Codex / Antigravity / DeepSeek** 上下文水位，在模型「变笨」前一键或自动预约 `/compact` 醒脑。*

</div>

---

## 为什么需要 ContextOrb？

使用 AI Coding Agent 进行长对话开发时，**上下文腐化（Context Rot）** 往往在远未触及硬上限前就开始发生：模型逐渐遗忘早期约束、注意力被历史工具输出稀释、推理质量断崖式下降，同时每次请求都在为海量冗余上下文重复买单。

**ContextOrb** 基于社区与工程实践验证的 **「40% / 60% 智能区（Smart Zone）」** 经验，将原本藏在终端里的上下文占用可视化为一个始终漂浮在桌面角落的**活体水晶球桌宠**：

<div align="center">
  <table>
    <tr>
      <td align="center" width="33%">
        <img src="./src/assets/elk-3d-healthy.png" width="96" alt="清醒态" /><br/>
        <b>🟢 清醒态（&lt; 40% 硬窗口）</b><br/>
        <sub>思路清晰，高效编码</sub>
      </td>
      <td align="center" width="33%">
        <img src="./src/assets/elk-3d.png" width="96" alt="犯困态" /><br/>
        <b>🟡 犯困态（40% ~ 60%）</b><br/>
        <sub>记忆渐重，定时轻柔提醒</sub>
      </td>
      <td align="center" width="33%">
        <img src="./src/assets/elk-3d-dizzy.png" width="96" alt="眩晕态" /><br/>
        <b>🔴 眩晕态（≥ 60%）</b><br/>
        <sub>即将降智，建议立即醒脑</sub>
      </td>
    </tr>
  </table>
</div>

---

## ✨ 核心特性（v1.1.0）

### 1. 🫧 活体水晶悬浮球与可换肤桌宠
- **WebGL 实时流体水位**：球内液体随当前会话上下文比例实时起伏，颜色在翡翠绿 / 琥珀黄 / 珊瑚红之间平滑过渡。
- **单球跟随 & 多球并排**：支持单球滚轮/点击切换活跃项目、锁定主球，也支持最多 4 球并排监控多并行任务。
- **拟人化定时胶囊提醒**：进入黄色/红色水位时，小鹿定时弹出提醒气泡；醒脑恢复绿色后自动弹出元气恢复提示。
- **自定义皮肤热导入**：内置 3D 活体小鹿，兼容 CodexPet 风格皮肤包（支持 3 态独立图与精灵图 Spritesheet）。

### 2. 🧠 动态本地模型窗口识别 & 三档防降智策略
自动读取本机真实配置，无需手动填表：
- **Claude Code**：解析 `~/.claude/settings.json`（兼容 `[1m]`、cc-switch、自定义映射等）。
- **Codex**：解析 `~/.codex/config.toml` 及 `model_catalog_json`（如 `272k` / `200k`）。
- **Antigravity**：解析 `~/.gemini/antigravity-cli/magpie-settings.json` 与 `transcript.jsonl` 顶层精确 token 字段。
- **三档防降智策略**：
  - **均衡 40/60%（默认）**：按各模型真实窗口的 40% 黄线 / 60% 红线动态适配（1M 模型自动释放至 600k）。
  - **省钱 ≤200k**：将 1M 模型红线压在 200k 以内，避开长上下文 2× 阶梯加价。
  - **手动上限**：自定义 60k ~ 1M 全局红线预算。

### 3. ⚡ 零白名单「一键醒脑」与「忙时预约醒脑（A+B）」
- **进程树溯源（零白名单）**：无需硬编码终端列表，通过进程树自动定位实际宿主窗口（iTerm2、Warp、Ghostty、Cursor、VS Code、ChatGPT、CLI-Manager、`tmux` 等），自动置前对应项目窗口并通过 `Cmd+V` 粘贴 `/compact`（免疫中文输入法把 `/` 打成 `、`）。
- **实时运行态 `isBusy` 检测 + 预约醒脑**：
  - 自动识别 Codex（`task_started` / `task_complete`）与 Claude Code（`tool_use` / `end_turn`）是否正在执行任务，避免对话中途发送 `/compact` 触发报错。
  - 任务进行中点击醒脑自动进入 **「⏳ 已预约」**（再次点击可取消，`Option + 点击` 可强制立即发送）。
  - **模式 A（自动发送，默认）**：本轮任务一结束，缓冲 1.2 秒后自动切窗发送 `/compact`。
  - **模式 B（结束提醒）**：本轮结束时在上方弹出可点击气泡「本轮已结束，点我立即醒脑」，不抢焦点。

### 4. 💰 多 CLI 实时 Token 与成本追踪
- 支持 **Claude Code / Codex / Antigravity / DeepSeek**（支持独立 DeepSeek 目录与协议路由识别）。
- 精确区分 `input`、`output`、`cache_read`、`cache_write`（已修正 OpenAI/Codex `cached_input_tokens` 重复计费问题），按官方 API 单价实时折算等效成本。
- 悬浮球仪表翼跟随展示**当前选中会话费用**，面板汇总**今日总费用与缓存命中率**，支持 **USD ($) / CNY (¥)** 一键切换。

### 5. 🎨 深浅双主题 & 动态防遮挡交互
- 支持 **跟随系统 / 深熏黑 / 浅白霜** 三种外观主题，在纯白与纯黑桌面/编辑器背景上均保持高对比度。
- 通知条与提醒胶囊采用**底边锚定向上扩展**：设置面板关闭时显示在悬浮球正上方，面板打开时无缝上移至面板正上方，彻底告别 Dock 遮挡与窗口跳动。

### 6. 🧪 权威模型智力检测（IQ Probe，v1.1.0 新增）
针对「上下文很少时模型仍疑似降智 / 量化 / 路由降级」的痛点，内置低频、隔离、零密钥的辅助智力探测：
- **权威程序化动态题库（拒绝“你是谁 / 数草莓”等低级触发词）**：覆盖 **GSM-Symbolic**（多步动态算术）、**CRUXEval**（代码干跑追踪）、**BBH Logic**（形式逻辑推理）与 **IFEval**（多约束结构化 JSON）四大维度，每次探测程序化随机生成参数并由 Rust 确定性判分，杜绝背题与主观误差。
- **用户自定义题库**：支持导入 `.json` 文件或在线增删自定义题目与标准答案，内置 5 种确定性判分模式（`exact` / `number` / `pattern` / `contains_all` / `json_fields`）。
- **双通道零密钥执行（100% 兼容客户端校验严格的中转站/公益站）**：绝不读取或接触用户任何 API Key：
  - **🟢 原会话子代理模式（默认推荐）**：自动定位当前项目宿主窗口（CLI-Manager / Codex / iTerm2 / Cursor 等），将动态题目打包为 1 条极简指令委托主 Agent 开启无上下文只读子代理作答；主会话忙时支持 **「🚀 立即排队发送」** 或 **「⏳ 预约本轮结束后自动发」**；后台静默只读监听本地会话日志自动收卷出图（并附带「📝 手动粘贴回复立即出图」兜底）。
  - **⚡ 独立无头 CLI 模式**：拉起原生无痕子进程（`claude -p` / `codex exec --ephemeral` / `agy --print`）严格单路串行（并发=1 + 1.5s 间隔），遇 `401 / 403 / 429` 瞬时熔断止损。
- **图文可视化报告 & 一键导出**：环形总分、四维能力雷达图、历史基线对比与趋势曲线、逐题 Diff 折叠展开，支持 **2x Retina PNG 长图导出** 与 **Markdown 报告一键复制**。
- **强制风险确认 & 零调用兜底**：每次测试前（含内置题与自定义题）均需手动勾选免责声明；同时提供 **「📋 仅复制题目」** 零调用模式，方便手动粘贴验证。

### 7. 🔄 内置 GitHub Releases 检测更新与一键下载（v1.1.0 新增）
- **应用内版本与开源信息**：主面板底部极简脚注与设置页「关于 ContextOrb & 软件更新」卡片展示当前版本号、作者（`elk777`）与 GitHub 开源地址，支持一键打开或复制仓库链接。
- **自动检测 & 一键下载安装包**：启动后后台静默检查一次 GitHub Releases 最新版本（也支持手动点击检查），发现新版本时自动匹配当前系统架构安装包（`aarch64.dmg` / `x64.dmg` / `-setup.exe` / `.msi`），实时显示下载进度条，下载完成后一键打开安装包覆盖替换旧版。

### 8. 🔒 本地优先，零隐私风险
- 无遥测埋点、不上传对话或日志、不读取任何 API Key；仅在检测更新时访问公开的 GitHub Releases 接口。
- 仅以只读方式解析本机会话日志目录。

---

## 📦 下载与安装（Releases）

前往本仓库的 [**GitHub Releases**](../../releases) 页面下载对应平台安装包：

| 平台 | 安装包文件 | 说明 |
| --- | --- | --- |
| **macOS (Apple Silicon M1–M4)** | `ContextOrb_1.1.0_aarch64.dmg` | 拖入 `Applications` 即可使用 |
| **macOS (Intel)** | `ContextOrb_1.1.0_x64.dmg` | 拖入 `Applications` 即可使用 |
| **Windows (64-bit)** | `ContextOrb_1.1.0_x64-setup.exe` / `.msi` | 双击向导安装（依赖系统自带 WebView2） |

> **macOS 首次使用提示**：
> 1. 若提示「无法验证开发者」，请右键应用选择「打开」，或在终端执行 `xattr -cr /Applications/ContextOrb.app`。
> 2. 如需启用「自动切窗发送 `/compact`」，请在 **系统设置 → 隐私与安全性 → 辅助功能** 中勾选 `ContextOrb`（可在应用设置页一键跳转）。若日后覆盖安装新版无签名包，需先选中旧项点 `−` 删除再点 `+` 重新添加。
>
> **Windows 使用提示**：
> - 点击「⚡ 醒脑」会自动将 `/compact` 复制到剪贴板并弹出提示，在目标终端直接粘贴回车即可；日志监控、水位预警、成本追踪、换肤与双主题全功能可用。

---

## 🛠️ 本地开发与构建

### 环境要求
- **Node.js** `>= 20`
- **Rust** `stable`（`rustc` + `cargo`）
- **Tauri v2** 系统依赖（[官方文档](https://v2.tauri.app/start/prerequisites/)）

### 常用命令

```bash
# 1. 安装前端依赖
npm install

# 2. 启动桌面开发模式（热重载）
npm run tauri dev

# 3. 运行 Rust 单元测试（20 项核心解析、定价、IQ 探测与更新检测测试）
cd src-tauri && cargo test

# 4. 打包当前平台发布版安装包
npm run tauri build
```

### 🚀 自动发布 Windows + macOS 安装包到 GitHub Releases

本项目已内置 [`.github/workflows/release.yml`](./.github/workflows/release.yml)（基于 `tauri-apps/tauri-action`）。将仓库推送到 GitHub 后，只需打标签推送即可在云端自动并行构建 **macOS（Apple Silicon + Intel）** 与 **Windows（`.exe` + `.msi`）** 安装包并生成草稿 Release：

```bash
git tag v1.0.0
git push origin v1.0.0
```

等待 GitHub Actions 运行完毕后，打开仓库 **Releases** 页面检查附件并点击 **Publish release** 即可正式发布。

---

## 📁 项目结构

```text
context-orb/
├── src/                        # React 19 + TypeScript + WebGL 前端
│   ├── components/
│   │   ├── LiquidPetOrb.tsx    # WebGL 流体水晶球 + 活体桌宠渲染
│   │   ├── OrbView.tsx         # 桌面悬浮球、仪表翼、预约醒脑与上方胶囊
│   │   ├── PopoverView.tsx     # 会话管理面板、筛选与全局设置
│   │   └── IqProbeView.tsx     # 智力检测确认、进度、图文报告与自定义题库
│   ├── assets/brands/          # 官方品牌矢量 SVG (Claude/OpenAI/Antigravity/DeepSeek)
│   ├── styles.css              # 深浅双主题自适应磨砂玻璃样式
│   └── types.ts                # 前后端共享数据模型
├── src-tauri/                  # Tauri v2 + Rust 后端
│   └── src/
│       ├── adapters.rs         # 多 CLI 日志解析、isBusy 检测与成本汇总
│       ├── model_config.rs     # 本机模型上下文窗口动态读取器
│       ├── live.rs             # 进程树溯源与活跃会话检测
│       ├── compact.rs          # 自动切窗发送 /compact 与剪贴板兜底
│       ├── iq_probe.rs         # 权威动态题库、确定性判分与零密钥串行探测引擎
│       ├── pricing.rs          # 分模型 / 缓存折扣 API 成本计算
│       ├── skins.rs            # 自定义皮肤包扫描与导入
│       ├── updater.rs          # GitHub Releases 版本检测、平台匹配与进度下载
│       └── lib.rs              # 窗口底边锚定缩放与 Tauri 命令注册
├── benchmarks/                 # Context-Rot 基准测试脚本与报告工具
└── .github/workflows/          # Windows & macOS 自动打包发版 CI
```

---

## ⚠️ 免责声明（Disclaimer）

1. **智力检测（IQ Probe）风险自担**：本工具的「智力检测」功能仅作为本地辅助评估工具，通过调用用户本机已配置的官方 CLI 发起低频单路串行问答，**绝不读取、存储或上传任何 API Key**。部分第三方中转站、公益站或代理服务商可能在其条款中明令禁止“降智检测 / 跑分测试 / 探活探测”，**如您的服务商有此类限制，请勿点击自动运行**（可使用「仅复制题目」模式）。无论使用内置题库还是用户自行上传的自定义题库，用户点击确认并运行即视为已充分知悉相关服务条款风险，**由此引发的账号封禁、限流、扣费或任何直接/间接损失，均由用户自行承担，本开源工具及作者不承担任何责任**。
2. **数据参考性**：测试分数、历史基线对比及 Token 成本估算仅供个人开发调优参考，不构成对任何模型厂商或服务商的正式评测结论。

---

## 📄 开源协议

本项目基于 [MIT License](./LICENSE) 开源，欢迎提交 Issue 与 PR！
