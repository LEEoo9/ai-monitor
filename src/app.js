const PLATFORMS = [
  { id:"muse",     name:"宙斯 Muse", vendor:"Muse",      glyph:"⚡", hero:true },
  { id:"chatgpt",  name:"ChatGPT",   vendor:"OpenAI",    glyph:"◎", loginUrl:"https://chatgpt.com", loginLabel:"登录查看" },
  { id:"claude",   name:"Claude",    vendor:"Anthropic", glyph:"✳", loginUrl:"https://claude.ai/settings/usage", loginLabel:"登录查看用量" },
  { id:"gemini",   name:"Gemini",    vendor:"Google",    glyph:"✦", loginUrl:"https://gemini.google.com", loginLabel:"登录查看" },
  { id:"deepseek", name:"DeepSeek",  vendor:"深度求索",   glyph:"🐋", domestic:true, loginUrl:"https://platform.deepseek.com/usage", loginLabel:"扫码登录查用量" },
  { id:"doubao",   name:"豆包",       vendor:"字节跳动",   glyph:"🫘", domestic:true, loginUrl:"https://console.volcengine.com/ark", loginLabel:"扫码登录查用量" },
  { id:"kimi",     name:"Kimi",      vendor:"月之暗面",   glyph:"🌙", domestic:true, loginUrl:"https://platform.moonshot.cn/console/account", loginLabel:"扫码登录查用量" },
  { id:"qwen",     name:"通义千问",   vendor:"阿里云",     glyph:"千", domestic:true, loginUrl:"https://bailian.console.aliyun.com/", loginLabel:"扫码登录查用量" },
  { id:"glm",      name:"智谱 GLM",  vendor:"智谱 AI",    glyph:"智", domestic:true, loginUrl:"https://open.bigmodel.cn/usercenter", loginLabel:"扫码登录查用量" },
  { id:"grok",     name:"Grok",      vendor:"xAI",       glyph:"𝕏", loginUrl:"https://grok.com", loginLabel:"登录查看" },
];

const invoke = window.__TAURI__?.core?.invoke;
const appWindow = window.__TAURI__?.window?.getCurrentWindow?.();

let config = { visible:{}, apiKeys:{}, manual:{}, alwaysOnTop:true, refreshSecs:60, window:null, hideNotInstalled:false };
let installed = {}; // id -> {installed, running, evidence}
let results = {};   // id -> {state:'ok|busy|bad|off', status, detail, usagePercent, usageText, source}
let timer = null;

const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, c => ({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c]));

function fmtTokens(n){
  if (n == null || isNaN(n)) return "—";
  if (n >= 1e8) return (n/1e8).toFixed(n>=1e9?0:1) + " 亿";
  if (n >= 1e4) return (n/1e4).toFixed(1) + " 万";
  return String(Math.round(n));
}

function render(){
  const grid = $("#grid");
  let shown = PLATFORMS.filter(p => config.visible[p.id] !== false);
  if (config.hideNotInstalled) shown = shown.filter(p => p.id==="muse" || installed[p.id]?.installed);
  // 本机已安装/运行中的置顶（宙斯始终第一）
  shown = [...shown].sort((a,b)=>{
    const rank = p => p.id==="muse" ? 0 : installed[p.id]?.running ? 1 : installed[p.id]?.installed ? 2 : 3;
    return rank(a)-rank(b);
  });
  grid.innerHTML = shown.map(p => {
    const r = results[p.id] || { state:"off", status:"检测中…", detail:"" };
    const manual = config.manual[p.id];
    let usage = "";
    if (r.usagePercent != null) {
      usage = `<div class="usage"><div class="ring" style="--p:${Math.min(100,Math.max(0,r.usagePercent))}"><i>${Math.round(r.usagePercent)}%</i></div>
        <div class="usage-text">${esc(r.usageText||"")}<span class="tag">${esc(r.source||"真实数据")}</span></div></div>`;
    } else if (manual && (manual.used || manual.note)) {
      const pct = manual.total > 0 ? Math.min(100, manual.used/manual.total*100) : null;
      usage = `<div class="usage">${pct!=null?`<div class="ring" style="--p:${pct}"><i>${Math.round(pct)}%</i></div>`:""}
        <div class="usage-text">${manual.used?`已用 ${fmtTokens(manual.used)}${manual.total?` / ${fmtTokens(manual.total)}`:""} token`:""}${manual.note?`<br>${esc(manual.note)}`:""}<span class="tag">手动填写</span></div></div>`;
    } else if (r.usageText) {
      usage = `<div class="usage"><div class="usage-text">${esc(r.usageText)}<span class="tag">${esc(r.source||"真实数据")}</span></div></div>`;
    }
    const inst = installed[p.id];
    const instBadge = p.id!=="muse" && inst?.installed
      ? `<span class="tag inst">${inst.running?"运行中":"本机已安装"}</span>` : "";
    const loginBtn = p.loginUrl
      ? `<button class="login-btn" data-login="${p.id}">${esc(p.loginLabel||"登录查看")}</button>` : "";
    return `<article class="card ${p.hero?"hero":""} ${p.id!=="muse" && inst && !inst.installed ? "not-installed":""}">
      <div class="card-top">
        <div class="avatar">${esc(p.glyph)}</div>
        <div style="min-width:0"><div class="name">${esc(p.name)}${instBadge}</div><div class="vendor">${esc(p.vendor)}${inst?.evidence?` · ${esc(inst.evidence)}`:""}</div></div>
        <span class="dot ${esc(r.state)}"></span>
      </div>
      <div class="status">${esc(r.status)}</div>
      ${r.detail?`<div class="detail">${esc(r.detail)}</div>`:""}
      ${usage}
      ${loginBtn}
    </article>`;
  }).join("");
  grid.querySelectorAll("[data-login]").forEach(btn => btn.onclick = () => {
    const p = PLATFORMS.find(x => x.id === btn.dataset.login);
    if (invoke && p) invoke("open_login_window", { id:p.id, url:p.loginUrl, title:`${p.name} · 官方登录/用量` }).catch(()=>{});
  });
  const ok = shown.filter(p => results[p.id]?.state === "ok").length;
  $("#summary").textContent = `${ok}/${shown.length} 个平台可用`;
}

async function refresh(){
  $("#updated").textContent = "正在检测…";
  if (!invoke) { // browser preview fallback
    PLATFORMS.forEach(p => results[p.id] = { state:"off", status:"预览模式", detail:"安装后显示真实状态" });
    results.muse = { state:"busy", status:"工作中 · 开发 AI 状态监视器", detail:"周额度已用 74% · Dec 30 at 9:28 PM CST 重置 · 额外符元剩 40 亿", usagePercent:74, usageText:"周额度已用", source:"真实数据" };
    render(); $("#updated").textContent = "界面预览"; return;
  }
  try {
    const [muse, checks, inst] = await Promise.all([
      invoke("read_muse_status"),
      invoke("check_platforms", { apiKeys: config.apiKeys }),
      invoke("detect_installed").catch(() => ({})),
    ]);
    results = { ...checks, muse };
    installed = inst || {};
  } catch (e) {
    $("#updated").textContent = "检测失败：" + e;
  }
  render();
  $("#updated").textContent = "更新于 " + new Date().toLocaleTimeString("zh-CN",{hour12:false});
}

function schedule(){
  clearInterval(timer);
  timer = setInterval(refresh, Math.max(15, config.refreshSecs||60) * 1000);
}

async function saveConfig(){
  if (invoke) { try { await invoke("save_config", { config }); } catch(e){} }
}

async function applyOnTop(){
  $("#pinBtn").classList.toggle("active", !!config.alwaysOnTop);
  try { await appWindow?.setAlwaysOnTop(!!config.alwaysOnTop); } catch(e){}
}

/* settings */
function openSettings(){
  $("#intervalInput").value = config.refreshSecs || 60;
  $("#ontopInput").checked = !!config.alwaysOnTop;
  $("#hideNotInstalledInput").checked = !!config.hideNotInstalled;
  $("#platformSettings").innerHTML = PLATFORMS.map(p => {
    const m = config.manual[p.id] || {};
    const keyField = p.id === "muse"
      ? `<div class="hint" style="margin:6px 0 0">宙斯数据由状态文件自动同步，无需 Key。</div>`
      : `<div class="hint" style="margin:6px 0 0">${p.domestic?"国内平台二选一：点卡片「扫码登录查用量」在官方页面扫码查看（登录态只存本机），或填 API Key 自动查询。":"填 API Key 自动验证/查询，或点卡片按钮登录官方页面查看。"}</div>
         <div class="pset-fields">
           <label>API Key（本机保存）<input type="password" data-key="${p.id}" value="${esc(config.apiKeys[p.id]||"")}" placeholder="未配置"/></label>
           <label>手动已用 token<input type="number" min="0" data-used="${p.id}" value="${m.used??""}" placeholder="可选"/></label>
           <label>备注<input type="text" data-note="${p.id}" value="${esc(m.note||"")}" placeholder="如：本月套餐"/></label>
           <label>手动总 token<input type="number" min="0" data-total="${p.id}" value="${m.total??""}" placeholder="可选"/></label>
         </div>`;
    return `<div class="pset">
      <div class="pset-head"><span>${esc(p.glyph)} ${esc(p.name)}</span>
      <label style="font-weight:400;font-size:12px;color:var(--muted)">显示 <input type="checkbox" data-visible="${p.id}" ${config.visible[p.id]!==false?"checked":""}/></label></div>
      ${keyField}</div>`;
  }).join("");
  $("#settings").classList.remove("hidden");
}

async function saveSettings(){
  config.refreshSecs = Math.max(15, parseInt($("#intervalInput").value) || 60);
  config.alwaysOnTop = $("#ontopInput").checked;
  config.hideNotInstalled = $("#hideNotInstalledInput").checked;
  document.querySelectorAll("[data-visible]").forEach(el => config.visible[el.dataset.visible] = el.checked);
  document.querySelectorAll("[data-key]").forEach(el => {
    if (el.value.trim()) config.apiKeys[el.dataset.key] = el.value.trim();
    else delete config.apiKeys[el.dataset.key];
  });
  PLATFORMS.forEach(p => {
    const used = document.querySelector(`[data-used="${p.id}"]`)?.value;
    const total = document.querySelector(`[data-total="${p.id}"]`)?.value;
    const note = document.querySelector(`[data-note="${p.id}"]`)?.value?.trim();
    if (used || total || note) config.manual[p.id] = { used:+used||0, total:+total||0, note:note||"" };
    else delete config.manual[p.id];
  });
  await saveConfig();
  $("#settings").classList.add("hidden");
  await applyOnTop(); schedule(); render(); refresh();
}

/* window state persistence */
let saveWinTimer = null;
async function persistWindow(){
  if (!appWindow) return;
  clearTimeout(saveWinTimer);
  saveWinTimer = setTimeout(async () => {
    try {
      const [pos, size, factor] = await Promise.all([appWindow.outerPosition(), appWindow.innerSize(), appWindow.scaleFactor()]);
      config.window = { x:pos.x, y:pos.y, width:Math.round(size.width/factor), height:Math.round(size.height/factor) };
      await saveConfig();
    } catch(e){}
  }, 600);
}

async function init(){
  if (invoke) {
    try { const c = await invoke("get_config"); if (c) config = { ...config, ...c }; } catch(e){}
    if (config.window && appWindow) {
      try {
        const { LogicalSize, PhysicalPosition } = window.__TAURI__.window;
        await appWindow.setSize(new LogicalSize(config.window.width, config.window.height));
        await appWindow.setPosition(new PhysicalPosition(config.window.x, config.window.y));
      } catch(e){}
    }
    appWindow?.onResized(persistWindow);
    appWindow?.onMoved(persistWindow);
  }
  $("#refreshBtn").onclick = refresh;
  $("#settingsBtn").onclick = openSettings;
  $("#settingsClose").onclick = () => $("#settings").classList.add("hidden");
  $("#saveSettings").onclick = saveSettings;
  $("#pinBtn").onclick = async () => { config.alwaysOnTop = !config.alwaysOnTop; await applyOnTop(); await saveConfig(); };
  $("#minBtn").onclick = () => appWindow?.hide();
  $("#closeBtn").onclick = () => appWindow?.hide();
  await applyOnTop();
  render(); refresh(); schedule();
}
init();
