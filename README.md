# AI 状态监视器

参照岛仔的精致感做的普通窗口小软件（不是灵动岛）：可拖到任意位置、窗口大小可调并记忆、始终置顶可选、托盘图标、关闭隐藏到托盘。

监视平台：宙斯 Muse、ChatGPT、Claude、Gemini、DeepSeek、豆包、Kimi、通义千问、智谱 GLM、Grok。设置里可开关显示、填 API Key、填手动用量。

## 数据真实性

- **宙斯**：真实数据。读本机状态文件 `%APPDATA%\com.lee.aimonitor\muse-status.json`（兼容 fly-island 的 `%APPDATA%\com.flyisland.app\muse-status.json`），含周额度已用%、重置时间、额外符元、工作状态。超过 10 分钟未更新显示离线。
- **ChatGPT / Claude**：状态灯来自官方状态页（status.openai.com / status.anthropic.com）。
- **其他平台**：状态灯为官网连通性检测（延迟 + HTTP 码），不代表账号可用。
- **Token/余额**：DeepSeek、Kimi 填 API Key 后显示真实 API 余额；其他平台无公开用量接口，填 Key 只验证有效性，用量可在设置里手动填写（卡片上标注「手动填写」）。没填 Key 显示「未配置」。不编造数据。

API Key 只存在本机 `%APPDATA%\com.lee.aimonitor\config.json`，不上传、不进仓库。

## 宙斯状态同步

宙斯侧用 `tools/write_muse_status.py` 生成 `muse-status.json`（用量来自 Muse 订阅状态，工作状态来自 `tools/muse-state.txt` 两行：状态 + 一句话），再把文件同步到用户电脑上述路径。每 1–5 分钟刷新一次；不占用剪贴板。

## 构建

Tauri 2 + 原生 HTML/CSS/JS，无前端构建步骤。GitHub Actions（windows-latest）云端构建 NSIS 安装包，推 tag `v*` 自动发 Release。用户电脑不装工具链。
