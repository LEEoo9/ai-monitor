use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WindowEvent};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct PlatformResult {
    state: String, // ok | busy | bad | off
    status: String,
    detail: String,
    usage_percent: Option<f64>,
    usage_text: Option<String>,
    source: Option<String>,
}

impl PlatformResult {
    fn new(state: &str, status: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            state: state.into(),
            status: status.into(),
            detail: detail.into(),
            usage_percent: None,
            usage_text: None,
            source: None,
        }
    }
}

fn config_path(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_config_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&dir);
    dir.join("config.json")
}

#[tauri::command]
fn get_config(app: AppHandle) -> Value {
    std::fs::read_to_string(config_path(&app))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({}))
}

#[tauri::command]
fn save_config(app: AppHandle, config: Value) -> Result<(), String> {
    let path = config_path(&app);
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&config).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// 宙斯（Muse）状态：读本机状态文件。
/// 优先 %APPDATA%\com.lee.aimonitor\muse-status.json，
/// 兼容 fly-island 的 %APPDATA%\com.flyisland.app\muse-status.json。
#[tauri::command]
fn read_muse_status(app: AppHandle) -> PlatformResult {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = app.path().app_config_dir() {
        candidates.push(dir.join("muse-status.json"));
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        candidates.push(
            PathBuf::from(&roaming)
                .join("com.flyisland.app")
                .join("muse-status.json"),
        );
    }
    let data: Option<Value> = candidates.iter().find_map(|p| {
        std::fs::read_to_string(p)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
    });
    let Some(v) = data else {
        return PlatformResult::new(
            "off",
            "未同步",
            "等待宙斯同步状态文件到本机（见 README）",
        );
    };
    let updated = v.get("updatedAt").and_then(|x| x.as_i64()).unwrap_or(0);
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let stale = updated <= 0 || now_ms - updated > 10 * 60 * 1000;
    let state_raw = v.get("state").and_then(|x| x.as_str()).unwrap_or("idle");
    let text = v
        .get("statusText")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let (state, label) = if stale {
        ("off", "离线（状态未更新）")
    } else {
        match state_raw {
            "working" => ("busy", "工作中"),
            "waiting" => ("bad", "等你回复"),
            _ => ("ok", "空闲"),
        }
    };
    let status = if text.is_empty() {
        label.to_string()
    } else {
        format!("{label} · {text}")
    };
    let usage = v.get("usagePercent").and_then(|x| x.as_f64());
    let reset = v
        .get("usageResetAt")
        .and_then(|x| x.as_str())
        .unwrap_or("");
    let extra = v.get("extraTokensRemaining").and_then(|x| x.as_f64());
    let mut detail = String::new();
    if let Some(u) = usage {
        detail.push_str(&format!("周额度已用 {u:.0}%"));
    }
    if !reset.is_empty() {
        if !detail.is_empty() {
            detail.push_str(" · ");
        }
        detail.push_str(&format!("{reset} 重置"));
    }
    if let Some(e) = extra {
        if !detail.is_empty() {
            detail.push_str(" · ");
        }
        detail.push_str(&format!("额外符元剩 {:.0} 亿", e / 1e8));
    }
    let mut r = PlatformResult::new(state, status, detail);
    r.usage_percent = usage;
    if usage.is_some() {
        r.usage_text = Some("周额度已用".into());
        r.source = Some("真实数据".into());
    }
    r
}

struct PlatformDef {
    id: &'static str,
    /// 公开状态页 JSON（Statuspage 格式），有则优先
    status_url: Option<&'static str>,
    /// 连通性探测地址（无状态页时）
    probe_url: &'static str,
    /// 填了 API Key 后验证/查余额的接口；(url, 认证方式)
    key_url: Option<&'static str>,
    auth: Auth,
    /// 余额接口返回的 JSON 路径说明，见 parse_balance
    balance: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq)]
enum Auth {
    Bearer,
    Anthropic, // x-api-key + anthropic-version
    Google,    // ?key=
    None,
}

const PLATFORMS: &[PlatformDef] = &[
    PlatformDef {
        id: "chatgpt",
        status_url: Some("https://status.openai.com/api/v2/status.json"),
        probe_url: "https://chatgpt.com",
        key_url: Some("https://api.openai.com/v1/models"),
        auth: Auth::Bearer,
        balance: None,
    },
    PlatformDef {
        id: "claude",
        status_url: Some("https://status.anthropic.com/api/v2/status.json"),
        probe_url: "https://claude.ai",
        key_url: Some("https://api.anthropic.com/v1/models"),
        auth: Auth::Anthropic,
        balance: None,
    },
    PlatformDef {
        id: "gemini",
        status_url: None,
        probe_url: "https://gemini.google.com",
        key_url: Some("https://generativelanguage.googleapis.com/v1beta/models"),
        auth: Auth::Google,
        balance: None,
    },
    PlatformDef {
        id: "deepseek",
        status_url: None,
        probe_url: "https://chat.deepseek.com",
        key_url: Some("https://api.deepseek.com/user/balance"),
        auth: Auth::Bearer,
        balance: Some("deepseek"),
    },
    PlatformDef {
        id: "doubao",
        status_url: None,
        probe_url: "https://www.doubao.com",
        key_url: Some("https://ark.cn-beijing.volces.com/api/v3/models"),
        auth: Auth::Bearer,
        balance: None,
    },
    PlatformDef {
        id: "kimi",
        status_url: None,
        probe_url: "https://www.kimi.com",
        key_url: Some("https://api.moonshot.cn/v1/users/me/balance"),
        auth: Auth::Bearer,
        balance: Some("kimi"),
    },
    PlatformDef {
        id: "qwen",
        status_url: None,
        probe_url: "https://www.qianwen.com",
        key_url: Some("https://dashscope.aliyuncs.com/compatible-mode/v1/models"),
        auth: Auth::Bearer,
        balance: None,
    },
    PlatformDef {
        id: "glm",
        status_url: None,
        probe_url: "https://chatglm.cn",
        key_url: Some("https://open.bigmodel.cn/api/monitor/usage/quota/limit"),
        auth: Auth::Bearer,
        balance: Some("glm"),
    },
    PlatformDef {
        id: "grok",
        status_url: None,
        probe_url: "https://grok.com",
        key_url: Some("https://api.x.ai/v1/models"),
        auth: Auth::Bearer,
        balance: None,
    },
];

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("ai-monitor/1.0")
        .build()
        .unwrap_or_default()
}

/// Statuspage: {status:{indicator:"none|minor|major|critical",description:"..."}}
async fn check_status_page(c: &reqwest::Client, url: &str) -> Option<PlatformResult> {
    let v: Value = c.get(url).send().await.ok()?.json().await.ok()?;
    let indicator = v
        .get("status")
        .and_then(|s| s.get("indicator"))
        .and_then(|x| x.as_str())
        .unwrap_or("");
    let desc = v
        .get("status")
        .and_then(|s| s.get("description"))
        .and_then(|x| x.as_str())
        .unwrap_or("");
    let (state, label) = match indicator {
        "none" => ("ok", "运行正常"),
        "minor" => ("busy", "轻微异常"),
        "major" | "critical" => ("bad", "服务异常"),
        _ => return None,
    };
    Some(PlatformResult::new(
        state,
        label,
        format!("官方状态页：{desc}"),
    ))
}

async fn probe(c: &reqwest::Client, url: &str) -> PlatformResult {
    let start = Instant::now();
    match c.get(url).send().await {
        Ok(resp) => {
            let ms = start.elapsed().as_millis();
            let code = resp.status().as_u16();
            if code < 500 {
                PlatformResult::new("ok", "可访问", format!("连通性检测 {ms}ms · HTTP {code}"))
            } else {
                PlatformResult::new("bad", "服务异常", format!("连通性检测 HTTP {code}"))
            }
        }
        Err(_) => PlatformResult::new("bad", "不可达", "连通性检测失败（网络或服务问题）"),
    }
}

fn parse_balance(kind: &str, v: &Value) -> Option<String> {
    match kind {
        // DeepSeek: {balance_infos:[{currency,total_balance,granted_balance,topped_up_balance}]}
        "deepseek" => {
            let info = v.get("balance_infos")?.get(0)?;
            let total = info.get("total_balance")?.as_str()?;
            let cur = info
                .get("currency")
                .and_then(|x| x.as_str())
                .unwrap_or("CNY");
            Some(format!("API 余额 {total} {cur}"))
        }
        // Kimi/Moonshot: {data:{available_balance,cash_balance,voucher_balance}}
        "kimi" => {
            let d = v.get("data")?;
            let avail = d.get("available_balance")?.as_f64()?;
            Some(format!("API 可用余额 {avail:.2} 元"))
        }
        // 智谱 GLM Coding Plan: {data:{limits:[{type,unit,percentage,nextResetTime}]}}
        // unit: 3=5小时, 6=周, 5=分钟, 1=天
        "glm" => {
            let limits = v.get("data")?.get("limits")?.as_array()?;
            let parts: Vec<String> = limits
                .iter()
                .filter_map(|l| {
                    let pct = l.get("percentage")?.as_f64()?;
                    let unit = match l.get("unit").and_then(|x| x.as_i64()) {
                        Some(3) => "5小时",
                        Some(6) => "周",
                        Some(1) => "天",
                        _ => "额度",
                    };
                    Some(format!("{unit}已用 {pct:.0}%"))
                })
                .collect();
            if parts.is_empty() {
                None
            } else {
                Some(format!("GLM 套餐 {}", parts.join(" · ")))
            }
        }
        _ => None,
    }
}

/// 填了 Key：调模型列表/余额接口验证；余额型平台返回真实余额。
/// 返回 (是否有效, 用量文本)
async fn check_key(
    c: &reqwest::Client,
    def: &PlatformDef,
    key: &str,
) -> (bool, Option<String>) {
    let Some(url) = def.key_url else {
        return (false, None);
    };
    let req = match def.auth {
        Auth::Bearer => c.get(url).bearer_auth(key),
        Auth::Anthropic => c
            .get(url)
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01"),
        Auth::Google => c.get(format!("{url}?key={key}")),
        Auth::None => c.get(url),
    };
    match req.send().await {
        Ok(resp) if resp.status().is_success() => {
            let usage = match def.balance {
                Some(kind) => resp
                    .json::<Value>()
                    .await
                    .ok()
                    .and_then(|v| parse_balance(kind, &v)),
                None => None,
            };
            (true, usage)
        }
        _ => (false, None),
    }
}

#[tauri::command]
async fn check_platforms(api_keys: HashMap<String, String>) -> HashMap<String, PlatformResult> {
    let c = client();
    let mut out = HashMap::new();
    let mut handles = Vec::new();
    for def in PLATFORMS {
        let c = c.clone();
        let key = api_keys.get(def.id).cloned().filter(|k| !k.trim().is_empty());
        handles.push(tauri::async_runtime::spawn(async move {
            let mut r = match def.status_url {
                Some(u) => match check_status_page(&c, u).await {
                    Some(r) => r,
                    None => probe(&c, def.probe_url).await,
                },
                None => probe(&c, def.probe_url).await,
            };
            match key {
                Some(k) => {
                    let (valid, usage) = check_key(&c, def, k.trim()).await;
                    if valid {
                        r.detail = format!("{} · API Key 有效", r.detail);
                        if let Some(u) = usage {
                            r.usage_text = Some(u);
                            r.source = Some("真实数据".into());
                        } else if r.usage_text.is_none() {
                            r.usage_text = Some("该平台无公开用量接口，可在设置里手动填写".into());
                            r.source = Some("已配置".into());
                        }
                    } else {
                        r.detail = format!("{} · API Key 无效或无权限", r.detail);
                        if r.state == "ok" {
                            r.state = "busy".into();
                        }
                    }
                }
                None => {
                    if r.usage_text.is_none() {
                        r.usage_text = Some("未配置 API Key".into());
                        r.source = Some("未配置".into());
                    }
                }
            }
            (def.id.to_string(), r)
        }));
    }
    for h in handles {
        if let Ok((id, r)) = h.await {
            out.insert(id, r);
        }
    }
    out
}


/// 扫码登录：内嵌 WebView 打开平台官方登录/用量页，用户在官方页面扫码。
/// 登录 cookie 只存在本机 WebView 配置里，不读取、不上传、不抓包。
#[tauri::command]
fn open_login_window(app: AppHandle, id: String, url: String, title: String) -> Result<(), String> {
    let label = format!("login-{id}");
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let parsed: tauri::Url = url.parse().map_err(|e| e.to_string())?;
    tauri::WebviewWindowBuilder::new(&app, &label, tauri::WebviewUrl::External(parsed))
        .title(title)
        .inner_size(980.0, 760.0)
        .min_inner_size(480.0, 480.0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Serialize, Clone, Default)]
struct InstalledInfo {
    installed: bool,
    running: bool,
    evidence: String,
}

/// 自动识别本机安装的 AI 应用：只读扫描开始菜单快捷方式、常见安装目录与运行进程，不上传。
#[tauri::command]
fn detect_installed() -> HashMap<String, InstalledInfo> {
    // (平台 id, 关键词小写)
    const KEYS: &[(&str, &[&str])] = &[
        ("chatgpt", &["chatgpt"]),
        ("claude", &["claude"]),
        ("gemini", &["gemini"]),
        ("deepseek", &["deepseek"]),
        ("doubao", &["doubao", "豆包"]),
        ("kimi", &["kimi", "moonshot"]),
        ("qwen", &["qwen", "通义", "千问", "tongyi"]),
        ("glm", &["chatglm", "智谱", "glm"]),
        ("grok", &["grok"]),
    ];
    let mut names: Vec<String> = Vec::new();
    let mut scan_dir = |dir: PathBuf, depth: u32, names: &mut Vec<String>| {
        fn walk(dir: &std::path::Path, depth: u32, names: &mut Vec<String>) {
            if depth == 0 {
                return;
            }
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    names.push(e.file_name().to_string_lossy().to_lowercase());
                    if e.path().is_dir() {
                        walk(&e.path(), depth - 1, names);
                    }
                }
            }
        }
        walk(&dir, depth, names);
    };
    if let Some(v) = std::env::var_os("APPDATA") {
        scan_dir(
            PathBuf::from(&v).join("Microsoft\\Windows\\Start Menu\\Programs"),
            3,
            &mut names,
        );
    }
    if let Some(v) = std::env::var_os("ProgramData") {
        scan_dir(
            PathBuf::from(&v).join("Microsoft\\Windows\\Start Menu\\Programs"),
            3,
            &mut names,
        );
    }
    if let Some(v) = std::env::var_os("LOCALAPPDATA") {
        scan_dir(PathBuf::from(&v).join("Programs"), 1, &mut names);
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(v) = std::env::var_os(var) {
            scan_dir(PathBuf::from(&v), 1, &mut names);
        }
    }
    // 运行进程
    let mut procs: Vec<String> = Vec::new();
    let mut cmd = std::process::Command::new("tasklist");
    cmd.args(["/fo", "csv", "/nh"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    if let Ok(out) = cmd.output() {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some(first) = line.split(',').next() {
                procs.push(first.trim_matches('"').to_lowercase());
            }
        }
    }
    let mut result = HashMap::new();
    for (id, keys) in KEYS {
        let running = procs.iter().any(|n| keys.iter().any(|k| n.contains(k)));
        let installed = running || names.iter().any(|n| keys.iter().any(|k| n.contains(k)));
        result.insert(
            id.to_string(),
            InstalledInfo {
                installed,
                running,
                evidence: if running {
                    "进程运行中".into()
                } else if installed {
                    "本机已安装".into()
                } else {
                    String::new()
                },
            },
        );
    }
    result
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            read_muse_status,
            check_platforms,
            open_login_window,
            detect_installed
        ])
        .setup(|app| {
            let show = MenuItem::with_id(app, "show", "显示窗口", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let mut tray = TrayIconBuilder::with_id("main-tray")
                .tooltip("AI 状态监视器")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::Click {
                        button: tauri::tray::MouseButton::Left,
                        button_state: tauri::tray::MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(w) = tray.app_handle().get_webview_window("main") {
                            if w.is_visible().unwrap_or(false) {
                                let _ = w.hide();
                            } else {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // 关闭按钮改为隐藏到托盘，真正退出走托盘菜单
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running ai-monitor");
}
