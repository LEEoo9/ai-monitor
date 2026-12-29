# AI 状态监视器

参照岛仔的精致感做的普通窗口小软件（不是灵动岛）：可拖到任意位置、窗口大小可调并记忆、始终置顶可选、托盘图标、关闭隐藏到托盘。

监视平台：宙斯 Muse、ChatGPT、Claude、Gemini、DeepSeek、豆包、Kimi、通义千问、智谱 GLM、Grok。设置里可开关显示、填 API Key、填手动用量。

## 数据真实性

- **宙斯**：真实数据。读本机状态文件 `%APPDATA%\com.lee.aimonitor\muse-status.json`（兼容 fly-island 的 `%APPDATA%\com.flyisland.app\muse-status.json`），含周额度已用%、重置时间、额外符元、工作状态。超过 10 分钟未更新显示离线。
- **ChatGPT / Claude**：状态灯来自官方状态页（status.openai.com / status.anthropic.com）。
- **其他平台**：状态灯为官网连通性检测（延迟 + HTTP 码），不代表账号可用。
- **Token/余额**：DeepSeek、Kimi 填 API Key 后显示真实 API 余额；智谱 GLM 填 Key 后显示 Coding Plan 额度已用%（无套餐则只验证 Key）；其他平台无公开用量接口，填 Key 只验证有效性，用量可在设置里手动填写（卡片上标注「手动填写」）。没填 Key 显示「未配置」。不编造数据。
- **扫码登录查用量（国内平台二选一）**：豆包、DeepSeek、Kimi、通义千问、智谱 GLM 卡片上有「扫码登录查用量」按钮，内嵌窗口打开各平台官方控制台/用量页（DeepSeek 开放平台用量页、火山方舟控制台、Moonshot 控制台、百炼控制台、智谱用户中心），用户在官方页面扫码登录查看；登录 cookie 只存本机 WebView，不抓包、不绕风控、不自动抓取页面数据。扫码看到的用量可填回设置的手动用量。ChatGPT/Claude/Gemini/Grok 也有「登录查看」按钮打开官方页面。
- **自动识别本机应用**：只读扫描开始菜单快捷方式、常见安装目录（%LOCALAPPDATA%\Programs、Program Files）和运行进程，识别豆包、DeepSeek、ChatGPT、Claude、Kimi、通义千问、智谱、Gemini、Grok 桌面端；识别到的置顶并标注「本机已安装/运行中」，没装的灰显，设置里可隐藏未安装。不上传。

API Key 只存在本机 `%APPDATA%\com.lee.aimonitor\config.json`，不上传、不进仓库。

## 宙斯状态同步

宙斯侧用 `tools/write_muse_status.py` 生成 `muse-status.json`（用量来自 Muse 订阅状态，工作状态来自 `tools/muse-state.txt` 两行：状态 + 一句话），再把文件同步到用户电脑上述路径。每 1–5 分钟刷新一次；不占用剪贴板。

## 构建

Tauri 2 + 原生 HTML/CSS/JS，无前端构建步骤。GitHub Actions（windows-latest）云端构建 NSIS 安装包，推 tag `v*` 自动发 Release。用户电脑不装工具链。
