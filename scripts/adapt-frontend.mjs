import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(__dirname, "..");
let js = fs.readFileSync(path.join(root, "_extracted_app.js"), "utf8");
let html = fs.readFileSync(path.join(root, "_extracted_body.html"), "utf8");

// Strip document shell — keep body inner
const bodyMatch = html.match(/<body[^>]*>([\s\S]*)<\/body>/i);
const bodyInner = bodyMatch ? bodyMatch[1] : html;
const headTitle = (html.match(/<title>([^<]*)<\/title>/) || [, "Snow 售后客服工作台"])[1];

// Replace API / login / blob URL helpers with Tauri bridge hooks
const bridge = `
// ===================== Tauri bridge =====================
const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args || {});
const convertFileSrc = (p) => window.__TAURI__.core.convertFileSrc(p);
const blobUrlCache = {};

async function apiInvoke(cmd, args) {
  try {
    return await invoke(cmd, Object.assign({ token }, args || {}));
  } catch (e) {
    const msg = typeof e === "string" ? e : (e && e.message) ? e.message : String(e);
    if (/未登录|登录已失效/.test(msg)) { logout(); throw new Error(msg); }
    throw new Error(msg);
  }
}
async function fetchJson(path) {
  if (path === "/api/records") return apiInvoke("list_records");
  if (path === "/api/kb") return apiInvoke("list_kb");
  if (path === "/api/blobs") return apiInvoke("list_blobs");
  throw new Error("未知接口 " + path);
}
async function postJson(path, body) {
  if (path === "/api/records") {
    if (body.action === "save") return apiInvoke("save_record", { item: body.item });
    if (body.action === "delete") return apiInvoke("delete_record", { id: body.id });
  }
  if (path === "/api/kb") {
    if (body.action === "save") return apiInvoke("save_kb", { item: body.item });
    if (body.action === "delete") return apiInvoke("delete_kb", { id: body.id });
    if (body.action === "seed") {
      const arts = (await import("./seed-kb.js")).buildSeedKb();
      return apiInvoke("seed_kb", { articles: arts });
    }
  }
  if (path === "/api/blobs") {
    if (body.action === "delete") return apiInvoke("delete_blobs", { ids: body.ids });
    if (body.action === "rename") return apiInvoke("rename_blob", { id: body.id, name: body.name });
    if (body.action === "cleanup") return apiInvoke("cleanup_blobs");
  }
  throw new Error("未知接口 " + path);
}
async function fileToBase64(blob) {
  const buf = await blob.arrayBuffer();
  const bytes = new Uint8Array(buf);
  let bin = "";
  for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
  return btoa(bin);
}
async function uploadBlobs(items) {
  if (!items.length) return [];
  const files = [];
  for (const it of items) {
    files.push({
      name: it.name || "文件",
      mime: (it.blob && it.blob.type) || "application/octet-stream",
      dataBase64: await fileToBase64(it.blob),
      w: it.w || 0,
      h: it.h || 0
    });
  }
  const data = await apiInvoke("upload_blobs", { files });
  (data.list || []).forEach(addBlob);
  return data.list || [];
}
async function resolveBlobSrc(id) {
  if (/^(data:|https?:|blob:)/.test(id)) return id;
  if (blobUrlCache[id]) return blobUrlCache[id];
  try {
    const p = await apiInvoke("blob_path", { id });
    const url = convertFileSrc(p);
    blobUrlCache[id] = url;
    return url;
  } catch (e) {
    const data = await apiInvoke("read_blob_base64", { id });
    const mime = (data.meta && data.meta.type) || "application/octet-stream";
    const url = "data:" + mime + ";base64," + data.dataBase64;
    blobUrlCache[id] = url;
    return url;
  }
}
function imgSrc(v) {
  if (/^(data:|https?:|blob:)/.test(v)) return v;
  return blobUrlCache[v] || ("snow-blob://" + v);
}
async function hydrateBlobUrls(ids) {
  await Promise.all((ids || []).map(async id => { if (id && !/^(data:|https?:|blob:)/.test(id)) await resolveBlobSrc(id); }));
}

// dock / update / backup helpers
let dockSide = "right";
let dockCollapsed = false;
let workMode = false;
let collapseTimer = null;

async function enterWorkMode() {
  try {
    const settings = await apiInvoke("get_settings");
    const st = await invoke("enable_work_mode", { alwaysOnTop: !!settings.alwaysOnTop });
    workMode = true;
    dockSide = st.side || "right";
    dockCollapsed = !!st.collapsed;
    document.body.classList.add("work-mode");
    $("dockBar").hidden = false;
    if ($("chkTop")) $("chkTop").checked = !!settings.alwaysOnTop;
  } catch (e) { console.warn(e); }
}
async function leaveWorkMode() {
  try { await invoke("disable_work_mode"); } catch (e) {}
  workMode = false;
  document.body.classList.remove("work-mode", "dock-collapsed");
  $("dockBar").hidden = true;
}
function scheduleCollapse() {
  if (!workMode || dockCollapsed) return;
  clearTimeout(collapseTimer);
  collapseTimer = setTimeout(async () => {
    try {
      const st = await invoke("collapse_dock", { side: dockSide });
      dockCollapsed = true;
      document.body.classList.add("dock-collapsed");
    } catch (e) {}
  }, 900);
}
async function expandIfCollapsed() {
  clearTimeout(collapseTimer);
  if (!workMode || !dockCollapsed) return;
  try {
    const st = await invoke("expand_dock", { side: dockSide });
    dockCollapsed = false;
    document.body.classList.remove("dock-collapsed");
  } catch (e) {}
}
async function checkAppUpdate(manual) {
  try {
    const { check } = window.__TAURI__.updater;
    const { relaunch } = window.__TAURI__.process;
    const update = await check();
    if (!update) {
      if (manual) toast("已是最新版本 " + (await invoke("app_version")));
      return;
    }
    if (!confirm("发现新版本 " + update.version + "\\n\\n" + (update.body || "") + "\\n\\n是否下载并安装？")) return;
    toast("正在下载更新...");
    await update.downloadAndInstall();
    await relaunch();
  } catch (e) {
    if (manual) alert("检查更新失败：" + (e && e.message ? e.message : e) + "\\n请确认已配置 GitHub Releases 地址。");
  }
}
async function doExportPack() {
  const records = $("exRecords").checked, kb = $("exKb").checked, blobs = $("exBlobs").checked;
  if (!records && !kb && !blobs) return toast("请至少勾选一类数据");
  const data = await apiInvoke("export_pack", { opts: { records, kb, blobs } });
  const bin = atob(data.dataBase64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  const a = el("a", { href: URL.createObjectURL(new Blob([bytes], { type: "application/zip" })), download: data.fileName || "snow-backup.zip" });
  document.body.appendChild(a); a.click(); a.remove();
  closeModal("backupModal");
  toast("备份已导出");
}
async function doImportPack() {
  const inp = $("packInput");
  const file = inp.files && inp.files[0];
  if (!file) return toast("请先选择备份包");
  const buf = await file.arrayBuffer();
  const bytes = new Uint8Array(buf);
  let bin = "";
  for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
  const dataBase64 = btoa(bin);
  const mode = $("imMode").value;
  const records = $("imRecords").checked, kb = $("imKb").checked, blobs = $("imBlobs").checked;
  if (!records && !kb && !blobs) return toast("请至少勾选一类数据");
  const preview = await apiInvoke("preview_pack", { dataBase64 });
  if (!confirm("即将导入：记录 " + preview.counts.records + " / 知识 " + preview.counts.kb + " / 文件 " + preview.counts.blobs + "\\n模式：" + (mode === "replace" ? "清空后导入" : "合并覆盖") + "\\n继续？")) return;
  await apiInvoke("import_pack", { opts: { mode, records, kb, blobs, dataBase64 } });
  inp.value = "";
  closeModal("backupModal");
  await loadAll();
  toast("导入完成");
}
`;

// Remove original fetch helpers and replace login / imgSrc / uploadBlobs / exportCsv slightly
js = js.replace(
  /\/\/ ===================== 接口 =====================[\s\S]*?async function refreshBlobs\(\) \{ blobList = await fetchJson\("\/api\/blobs"\); rebuildBlobMap\(\); \}/,
  bridge + `\nasync function refreshBlobs() { blobList = await fetchJson("/api/blobs"); rebuildBlobMap(); Object.keys(blobMap).forEach(id => { resolveBlobSrc(id).catch(()=>{}); }); }`
);

js = js.replace(
  /function imgSrc\(v\) \{ return \/\^\(data:\|https\?:\|blob:\)\/\.test\(v\) \? v : "\/api\/blob\/" \+ v; \}/,
  `function imgSrc(v) { if (/^(data:|https?:|blob:)/.test(v)) return v; return blobUrlCache[v] || ("snow-blob://" + v); }`
);

js = js.replace(
  /async function doLogin\(\) \{[\s\S]*?finally \{\s*btn\.disabled = false; btn\.innerText = "登录进入系统";\s*\}\s*\}/,
  `async function doLogin() {
  const username = $("userInp").value.trim();
  const password = $("passInp").value;
  const btn = $("loginBtn"), err = $("loginErr");
  btn.disabled = true; btn.innerText = "登录中..."; err.innerText = "";
  try {
    const data = await invoke("login", { username, password });
    if (!data.ok) { err.innerText = data.msg || "登录失败"; return; }
    token = data.token;
    localStorage.setItem("snow_token", token);
    $("loginBox").style.display = "none";
    await enterApp();
    await enterWorkMode();
    checkAppUpdate(false);
  } catch (e) {
    err.innerText = e.message || "登录失败";
  } finally {
    btn.disabled = false; btn.innerText = "登录进入系统";
  }
}`
);

js = js.replace(
  /function logout\(\) \{[\s\S]*?location\.reload\(\);\s*\}/,
  `function logout() {
  const t = token;
  localStorage.removeItem("snow_token");
  token = "";
  leaveWorkMode();
  if (t) invoke("logout", { token: t }).catch(()=>{});
  location.reload();
}`
);

js = js.replace(
  /async function uploadBlobs\(items\) \{[\s\S]*?return data\.list \|\| \[\];\s*\}/,
  `/* uploadBlobs provided by bridge */`
);

js = js.replace(
  /function exportCsv\(\) \{[\s\S]*?toast\("已导出 " \+ rows\.length \+ " 条记录"\);\s*\}/,
  `async function exportCsv() {
  try {
    const ids = filteredRecs.map(r => r.id);
    const csv = await apiInvoke("export_records_csv", { ids });
    const a = el("a", { href: URL.createObjectURL(new Blob([csv], { type: "text/csv;charset=utf-8" })), download: "售后记录_" + todayStr() + ".csv" });
    document.body.appendChild(a); a.click(); a.remove();
    toast("已导出 " + ids.length + " 条记录");
  } catch (e) { alert(e.message); }
}`
);

js = js.replace(
  /function fileItem\(o\) \{[\s\S]*?return row;\s*\}/,
  `function fileItem(o) {
  const row = el("div", { class: "file-item" });
  row.appendChild(el("span", { class: "file-icon" }, extOf(o.name)));
  if (o.id) {
    const a = el("a", { class: "name", href: "#", title: o.name }, o.name);
    a.onclick = async e => {
      e.preventDefault();
      try {
        const data = await apiInvoke("read_blob_base64", { id: o.id });
        const bin = atob(data.dataBase64);
        const bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bytes.length; i++) bytes[i] = bin.charCodeAt(i);
        const url = URL.createObjectURL(new Blob([bytes], { type: (data.meta && data.meta.type) || "application/octet-stream" }));
        const link = el("a", { href: url, download: o.name || "download" });
        document.body.appendChild(link); link.click(); link.remove();
      } catch (err) { alert(err.message); }
    };
    row.appendChild(a);
  } else row.appendChild(el("span", { class: "name", title: o.name }, o.name));
  if (o.note) row.appendChild(el("span", { class: "size" }, o.note));
  if (o.size != null) row.appendChild(el("span", { class: "size" }, fmtSize(o.size)));
  (o.extra || []).forEach(b => row.appendChild(b));
  if (o.onRemove) row.appendChild(el("button", { class: "btn btn-danger btn-xs", onclick: o.onRemove }, "移除"));
  return row;
}`
);

js = js.replace(
  /async function blobCopy\(id\) \{[\s\S]*?\}/,
  `async function blobCopy(id) {
  const url = "snow-blob://" + id;
  try { await navigator.clipboard.writeText(url); toast("已复制内部引用：" + url); } catch (e) { prompt("复制下面的引用", url); }
}`
);

// Patch render functions to hydrate blob urls before showing images
js = js.replace(
  /function renderRecImages\(\) \{/,
  `async function renderRecImages() {
  await hydrateBlobUrls(draft.images);`
);
js = js.replace(
  /function renderKbImages\(\) \{/,
  `async function renderKbImages() {
  await hydrateBlobUrls(kbDraft.images);`
);
js = js.replace(
  /function renderFiles\(\) \{/,
  `async function renderFiles() {
  await hydrateBlobUrls(blobList.map(b => b.id));`
);
js = js.replace(
  /function openDetail\(r\) \{/,
  `async function openDetail(r) {
  await hydrateBlobUrls((r.images || []).concat(r.files || []));`
);
js = js.replace(
  /function openArticle\(a\) \{/,
  `async function openArticle(a) {
  await hydrateBlobUrls(a.images || []);`
);

// Fix markdown image urls that use /api/blob/
js = js.replace(
  /content\.innerHTML = mdToHtml\(a\.content\);/,
  `let htmlContent = mdToHtml(a.content);
  const reBlob = /\\/api\\/blob\\/(b_[A-Za-z0-9]+)/g;
  const needed = [];
  let mm; while ((mm = reBlob.exec(a.content || ""))) needed.push(mm[1]);
  await hydrateBlobUrls(needed);
  htmlContent = htmlContent.replace(reBlob, (m, id) => blobUrlCache[id] || m);
  content.innerHTML = htmlContent;`
);

// Extend actions
js = js.replace(
  /"blob-copy": id => blobCopy\(id\)\s*\}/,
  `"blob-copy": id => blobCopy(id),
  "backup": () => { $("backupModal").classList.add("active"); },
  "close-backup": () => closeModal("backupModal"),
  "export-pack": () => doExportPack(),
  "import-pack": () => doImportPack(),
  "check-update": () => checkAppUpdate(true),
  "dock-left": async () => { const st = await invoke("dock_to_side", { side: "left" }); dockSide = "left"; dockCollapsed = false; document.body.classList.remove("dock-collapsed"); },
  "dock-right": async () => { const st = await invoke("dock_to_side", { side: "right" }); dockSide = "right"; dockCollapsed = false; document.body.classList.remove("dock-collapsed"); },
  "toggle-top": async () => { const on = $("chkTop").checked; await invoke("set_window_always_on_top", { enabled: on }); await apiInvoke("set_always_on_top_pref", { enabled: on }); },
  "hide-tray": () => invoke("hide_to_tray")
}`
);

js = js.replace(
  /\$\("agentName"\)\.addEventListener\("change", e => \{\s*agent = e\.target\.value\.trim\(\);\s*localStorage\.setItem\("snow_agent", agent\);/,
  `$("agentName").addEventListener("change", e => {
    agent = e.target.value.trim();
    localStorage.setItem("snow_agent", agent);
    if (token) apiInvoke("set_agent", { agent }).catch(()=>{});`
);

js = js.replace(
  /if \(token\) \{\s*\$\("loginBox"\)\.style\.display = "none";\s*enterApp\(\);\s*\}/,
  `document.addEventListener("mouseenter", () => expandIfCollapsed());
  document.addEventListener("mouseleave", () => scheduleCollapse());
  $("dockBar").addEventListener("mouseenter", () => expandIfCollapsed());
  window.addEventListener("mouseup", () => { if (workMode) invoke("snap_if_near_edge").then(st => { if (st) { dockSide = st.side; dockCollapsed = !!st.collapsed; } }).catch(()=>{}); });

  (async () => {
    if (!token) return;
    try {
      const ok = await invoke("check_session", { token });
      if (!ok.ok) { localStorage.removeItem("snow_token"); token = ""; return; }
      $("loginBox").style.display = "none";
      await enterApp();
      await enterWorkMode();
      checkAppUpdate(false);
    } catch (e) { localStorage.removeItem("snow_token"); token = ""; }
  })();`
);

// Extra CSS
const extraCss = `
/* desktop chrome */
.hdr-tools{display:flex;gap:6px;align-items:center;flex-wrap:wrap}
#dockBar{display:flex;align-items:center;gap:8px;padding:6px 10px;background:linear-gradient(90deg,#0f172a,#1e293b);color:#e2e8f0;cursor:move;user-select:none}
#dockBar .title{font-weight:700;font-size:.92rem;margin-right:auto}
#dockBar .btn{background:rgba(255,255,255,.08);color:#fff;border-color:rgba(255,255,255,.15)}
#dockBar .btn:hover{background:rgba(255,255,255,.16)}
#dockBar label.chk{color:#cbd5e1;font-size:.8rem}
body.work-mode header{border-radius:0}
body.dock-collapsed #appHeader,
body.dock-collapsed #appMain,
body.dock-collapsed .modal,
body.dock-collapsed #loginBox{display:none !important}
body.dock-collapsed #dockBar{writing-mode:vertical-rl;width:100%;height:100vh;justify-content:center;letter-spacing:.2em}
body.dock-collapsed #dockBar .btns, body.dock-collapsed #dockBar .chk{display:none}
#backupModal .modal-card{max-width:520px}
.backup-grid{display:grid;grid-template-columns:1fr 1fr;gap:16px}
.backup-box{border:1px solid var(--border);border-radius:10px;padding:12px}
.backup-box h4{margin-bottom:8px}
.backup-box label{display:flex;gap:6px;align-items:center;margin:6px 0}
`;

fs.appendFileSync(path.join(root, "src", "styles.css"), extraCss);

const backupModal = `
<!-- 备份导入导出 -->
<div class="modal" id="backupModal">
  <div class="modal-card">
    <div class="modal-header"><h3>备份与迁移</h3><button class="btn btn-ghost btn-sm" data-act="close-backup">✕</button></div>
    <div class="backup-grid">
      <div class="backup-box">
        <h4>导出备份</h4>
        <label><input type="checkbox" id="exRecords" checked> 售后记录</label>
        <label><input type="checkbox" id="exKb" checked> 知识库</label>
        <label><input type="checkbox" id="exBlobs" checked> 资料库文件</label>
        <button class="btn btn-primary" data-act="export-pack" style="margin-top:10px;width:100%;">导出 .snowpack.zip</button>
      </div>
      <div class="backup-box">
        <h4>导入备份</h4>
        <input type="file" id="packInput" accept=".zip,.snowpack.zip">
        <label style="margin-top:8px;">模式
          <select id="imMode"><option value="merge">合并（同 ID 覆盖）</option><option value="replace">清空后导入</option></select>
        </label>
        <label><input type="checkbox" id="imRecords" checked> 售后记录</label>
        <label><input type="checkbox" id="imKb" checked> 知识库</label>
        <label><input type="checkbox" id="imBlobs" checked> 资料库文件</label>
        <button class="btn btn-primary" data-act="import-pack" style="margin-top:10px;width:100%;">一键导入</button>
      </div>
    </div>
  </div>
</div>
`;

const dockBar = `
<div id="dockBar" hidden data-tauri-drag-region>
  <span class="title" data-tauri-drag-region>Snow</span>
  <div class="btns">
    <button class="btn btn-ghost btn-xs" data-act="dock-left">左吸附</button>
    <button class="btn btn-ghost btn-xs" data-act="dock-right">右吸附</button>
    <label class="chk"><input type="checkbox" id="chkTop" data-act="toggle-top"> 置顶</label>
    <button class="btn btn-ghost btn-xs" data-act="hide-tray">隐藏</button>
  </div>
</div>
`;

let body = bodyInner;
body = body.replace(
  `<div class="hdr-right">
    <input id="agentName" class="hdr-input" placeholder="你的名字" title="登录后在这里填你的名字，会自动记为记录的客服">
    <button class="btn btn-primary" data-act="new-record">+ 新增记录</button>
    <button class="btn btn-ghost" data-act="logout">退出</button>
  </div>`,
  `<div class="hdr-right hdr-tools">
    <input id="agentName" class="hdr-input" placeholder="你的名字" title="登录后在这里填你的名字，会自动记为记录的客服">
    <button class="btn btn-primary" data-act="new-record">+ 新增记录</button>
    <button class="btn btn-ghost" data-act="backup">备份</button>
    <button class="btn btn-ghost" data-act="check-update">检查更新</button>
    <button class="btn btn-ghost" data-act="logout">退出</button>
  </div>`
);
body = body.replace('<div id="loginBox">', dockBar + '\n<div id="loginBox">');
body = body.replace('<div id="lightbox">', backupModal + '\n<div id="lightbox">');
body = body.replace('<script src="/app.js"></script>', "");

const index = `<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>${headTitle}</title>
<link rel="stylesheet" href="./styles.css">
</head>
<body>
${body}
<script type="module" src="./main.js"></script>
</body>
</html>
`;

fs.writeFileSync(path.join(root, "src", "index.html"), index);
fs.writeFileSync(path.join(root, "src", "app-core.js"), js);
fs.writeFileSync(
  path.join(root, "src", "main.js"),
  `import "./app-core.js";\n`
);

console.log("frontend adapted", { js: js.length, html: index.length });
