(function () {
"use strict";

// ===================== 选项 =====================
const CATEGORIES = ["售前咨询", "使用指导", "参数设置", "面罩问题", "漏气/管路问题", "湿化与冷凝水", "身体不适", "机器故障/报警", "数据与APP", "清洁保养/耗材", "保修/维修", "退换货/退款", "物流问题", "投诉/情绪安抚", "质量瑕疵", "其他"];
const KB_CATEGORIES = ["呼吸机基础原理", "参数与模式设置", "面罩与配件", "常见不适与处理", "故障代码与报警", "数据报告与APP", "清洁保养与耗材", "售后政策与流程", "客服话术模板", "产品说明书与资料"];
const STATUSES = ["待处理", "跟进中", "已解决", "已关闭"];
const URGENCIES = ["一般", "紧急", "特急"];
const PLATFORMS = ["淘宝/天猫", "京东", "拼多多", "抖音", "微信/私域", "线下门店", "电话", "其他"];
const BRANDS = ["瑞思迈 ResMed", "飞利浦伟康 Philips Respironics", "费雪派克 Fisher & Paykel", "瑞迈特 BMC", "鱼跃 Yuwell", "凯迪泰 Curative", "比扬 Beyond", "其他 / 未提供"];
const DIAGNOSES = ["阻塞性睡眠呼吸暂停 OSA", "慢阻肺 COPD", "肥胖低通气综合征", "中枢性呼吸暂停", "心肺疾病相关", "术后 / 康复", "未告知"];
const MODES = ["CPAP 单水平", "APAP 自动单水平", "BiPAP 双水平", "ST 模式", "Auto BiPAP 自动双水平", "不清楚"];
const MASKS = ["鼻罩", "鼻枕", "口鼻罩", "混合式面罩", "未提供"];
const WARRANTIES = ["在保", "过保", "不清楚"];
const HANDLE_METHODS = ["远程指导", "视频指导", "补发配件", "换货", "退货退款", "维修", "转厂家处理", "到店处理", "无需处理", "其他"];
const RESPONSIBILITIES = ["产品质量", "物流问题", "客户使用不当", "售前沟通不足", "服务态度", "其他", "待定"];
const SATISFACTIONS = ["未回访", "满意", "一般", "不满意"];
const MAX_FILE = 20 * 1024 * 1024;

// ===================== 状态 =====================
let token = localStorage.getItem("snow_token") || "";
let agent = localStorage.getItem("snow_agent") || "";
let records = [];
let articles = [];
let blobList = [];
let blobMap = {};
let filteredRecs = [];
const recFilter = { kw: "", status: "", category: "", platform: "", urgency: "", from: "", to: "", follow: false };
const kbFilter = { kw: "", category: "" };
const fileFilter = { kw: "", kind: "", usage: "" };
let statPeriod = "all";
let draft = null;            // 正在编辑的记录
let pendingImages = [];      // 待上传的图片
let pendingFiles = [];       // 待上传的附件
let recSession = 0;          // 防止关闭弹窗后异步压缩的图片混进下一次编辑
let kbDraft = null;          // 正在编辑的知识

// ===================== 基础工具 =====================
const $ = id => document.getElementById(id);

function el(tag, attrs, children) {
  const node = document.createElement(tag);
  if (attrs) {
    Object.keys(attrs).forEach(k => {
      const v = attrs[k];
      if (v == null) return;
      if (k === "class") node.className = v;
      else if (k === "style") node.style.cssText = v;
      else if (k.indexOf("on") === 0) node[k] = v;
      else if (k === "value" || k === "checked" || k === "disabled" || k === "selected" || k === "hidden") node[k] = v;
      else node.setAttribute(k, v);
    });
  }
  if (children != null) {
    (Array.isArray(children) ? children : [children]).forEach(c => {
      if (c == null) return;
      node.appendChild(typeof c === "string" || typeof c === "number" ? document.createTextNode(String(c)) : c);
    });
  }
  return node;
}
function esc(s) {
  return String(s == null ? "" : s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}
function pad(n) { return String(n).padStart(2, "0"); }
function dateStr(d) { return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate()); }
function todayStr() { return dateStr(new Date()); }
function fmtDateTime(iso) {
  if (!iso) return "";
  const d = new Date(iso);
  if (isNaN(d.getTime())) return String(iso);
  return dateStr(d) + " " + pad(d.getHours()) + ":" + pad(d.getMinutes());
}
function fmtSize(n) {
  n = Number(n) || 0;
  if (n < 1024) return n + " B";
  if (n < 1048576) return (n / 1024).toFixed(0) + " KB";
  return (n / 1048576).toFixed(1) + " MB";
}
function extOf(name) {
  const m = /\.([A-Za-z0-9]{1,6})$/.exec(String(name || ""));
  return m ? m[1] : "文件";
}
function splitTags(s) { return String(s || "").split(/[\s,，;；]+/).map(t => t.trim()).filter(Boolean); }
function union(base, extra) {
  const out = base.slice();
  (extra || []).forEach(x => { if (x && out.indexOf(x) < 0) out.push(x); });
  return out;
}
function debounce(fn, ms) {
  let t;
  return function () { clearTimeout(t); const a = arguments, c = this; t = setTimeout(() => fn.apply(c, a), ms); };
}
let toastTimer = null;
function toast(msg) {
  const t = $("toast");
  t.innerText = msg;
  t.style.display = "block";
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { t.style.display = "none"; }, 2400);
}
function imgSrc(v) { if (/^(data:|https?:|blob:)/.test(v)) return v; return blobUrlCache[v] || ("snow-blob://" + v); }
function blobMeta(id) { return blobMap[id] || null; }
function fileName(id) { const b = blobMap[id]; return b ? b.name : "附件"; }
function findRecord(id) { return records.find(r => r.id === id); }
function findArticle(id) { return articles.find(a => a.id === id); }
function rebuildBlobMap() { blobMap = {}; blobList.forEach(b => { blobMap[b.id] = b; }); }
function addBlob(m) { const i = blobList.findIndex(b => b.id === m.id); if (i >= 0) blobList[i] = m; else blobList.push(m); blobMap[m.id] = m; }
function closeModal(id) { $(id).classList.remove("active"); }
function setVal(id, v) { $(id).value = v == null ? "" : v; }
function fillSelect(sel, options, emptyLabel, current) {
  sel.innerHTML = "";
  if (emptyLabel) sel.appendChild(el("option", { value: "" }, emptyLabel));
  union(options, current ? [current] : []).forEach(o => sel.appendChild(el("option", { value: o }, o)));
  sel.value = current || "";
}
function fillDatalist(id, options) {
  const d = $(id);
  d.innerHTML = "";
  options.forEach(o => d.appendChild(el("option", { value: o })));
}
function zoomImg(src) { $("lightImg").src = src; $("lightbox").style.display = "flex"; }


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
  if (path === "/api/records") return apiInvoke("list_records", { kw: recFilter.kw || null });
  if (path === "/api/kb") return apiInvoke("list_kb");
  if (path === "/api/blobs") return apiInvoke("list_blobs");
  throw new Error("未知接口 " + path);
}
async function loadFullRecord(id) {
  if (!id) return null;
  return apiInvoke("get_record", { id });
}
async function loadFullArticle(id) {
  if (!id) return null;
  return apiInvoke("get_kb", { id });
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
/* uploadBlobs provided by bridge */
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
    const info = await invoke("check_for_update");
    if (!info.available) {
      if (manual) toast("已是最新版本 " + (info.currentVersion || await invoke("app_version")));
      return;
    }
    if (!confirm("发现新版本 " + info.version + "\n\n" + (info.body || "") + "\n\n是否下载并安装？")) return;
    toast("正在下载更新...");
    await invoke("install_update");
    await invoke("relaunch_app");
  } catch (e) {
    if (manual) alert("检查更新失败：" + (e && e.message ? e.message : e) + "\n请确认已配置 GitHub Releases 地址。");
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
  if (!confirm("即将导入：记录 " + preview.counts.records + " / 知识 " + preview.counts.kb + " / 文件 " + preview.counts.blobs + "\n模式：" + (mode === "replace" ? "清空后导入" : "合并覆盖") + "\n继续？")) return;
  await apiInvoke("import_pack", { opts: { mode, records, kb, blobs, dataBase64 } });
  inp.value = "";
  closeModal("backupModal");
  await loadAll();
  toast("导入完成");
}

async function refreshBlobs() { blobList = await fetchJson("/api/blobs"); rebuildBlobMap(); }

// ===================== 登录 =====================
async function doLogin() {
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
}
function logout() {
  const t = token;
  localStorage.removeItem("snow_token");
  token = "";
  leaveWorkMode();
  if (t) invoke("logout", { token: t }).catch(()=>{});
  location.reload();
}
async function enterApp() {
  $("appHeader").style.display = "";
  $("appMain").style.display = "";
  try { await loadAll(); } catch (e) { alert("加载失败：" + e.message); }
}
async function loadAll() {
  const r = await Promise.all([fetchJson("/api/records"), fetchJson("/api/kb"), fetchJson("/api/blobs")]);
  records = Array.isArray(r[0]) ? r[0] : [];
  articles = Array.isArray(r[1]) ? r[1] : [];
  blobList = Array.isArray(r[2]) ? r[2] : [];
  rebuildBlobMap();
  fillDatalist("agentList", union([agent], records.map(x => x.agent).filter(Boolean)));
  renderAll();
}
function renderAll() { renderRecords(); renderKb(); renderFiles(); renderStats(); }

function switchTab(name) {
  document.querySelectorAll(".tab").forEach(t => t.classList.toggle("active", t.dataset.tab === name));
  ["records", "kb", "files", "stats"].forEach(n => { $("tab-" + n).hidden = n !== name; });
  if (name === "records") renderRecords();
  if (name === "kb") renderKb();
  if (name === "files") renderFiles();
  if (name === "stats") renderStats();
}

// ===================== 售后记录：列表 =====================
function statusClass(st) { return st === "已解决" ? "st-done" : st === "已关闭" ? "st-closed" : st === "跟进中" ? "st-doing" : "st-pending"; }
function statusBadge(st) { return el("span", { class: "badge " + statusClass(st) }, st || "待处理"); }
function urgencyBadge(u) { return u && u !== "一般" ? el("span", { class: "badge " + (u === "特急" ? "ug-urgent" : "ug-high"), style: "margin-left:4px;" }, u) : null; }
function isClosed(r) { return r.status === "已解决" || r.status === "已关闭"; }
function isOpenFollowUp(r) { return !!(r.needFollowUp && r.followUpDate && !isClosed(r)); }
function isDueFollowUp(r) { return isOpenFollowUp(r) && r.followUpDate <= todayStr(); }
function recordCategories() { return union(CATEGORIES, records.map(r => r.category)); }

function filteredRecords() {
  // 关键字已在 Rust 侧按完整字段（含聊天记录）检索；这里只做其它筛选
  const f = recFilter, today = todayStr();
  return records.filter(r => {
    if (f.status && r.status !== f.status) return false;
    if (f.category && r.category !== f.category) return false;
    if (f.platform && r.platform !== f.platform) return false;
    if (f.urgency && r.urgency !== f.urgency) return false;
    if (f.from && (r.date || "") < f.from) return false;
    if (f.to && (r.date || "") > f.to) return false;
    if (f.follow && !(isOpenFollowUp(r) && r.followUpDate <= today)) return false;
    return true;
  });
}
async function renderRecords() {
  const thumbIds = [];
  filteredRecords().forEach(r => (r.images || []).slice(0, 4).forEach(id => thumbIds.push(id)));
  await hydrateBlobUrls(thumbIds);
  fillSelect($("fStatus"), STATUSES, "全部状态", recFilter.status);
  fillSelect($("fCategory"), recordCategories(), "全部类型", recFilter.category);
  fillSelect($("fPlatform"), PLATFORMS, "全部平台", recFilter.platform);
  fillSelect($("fUrgency"), URGENCIES, "全部紧急度", recFilter.urgency);
  filteredRecs = filteredRecords();
  $("countInfo").innerText = "筛选出 " + filteredRecs.length + " 条 / 共 " + records.length + " 条";
  const cnt = st => records.filter(r => r.status === st).length;
  const due = records.filter(isDueFollowUp).length;
  const open = records.filter(isOpenFollowUp).length;
  const stats = $("recStats");
  stats.innerHTML = "";
  [["待处理", cnt("待处理"), ""], ["跟进中", cnt("跟进中"), ""], ["已解决", cnt("已解决"), ""], ["已关闭", cnt("已关闭"), ""], ["待跟进", open, ""], ["已到期需跟进", due, due ? "warn" : ""]].forEach(([lbl, n, cls]) => {
    stats.appendChild(el("div", { class: "stat-box " + cls }, [el("div", { class: "num" }, String(n)), el("div", { class: "lbl" }, lbl)]));
  });
  const tbody = $("tbody");
  tbody.innerHTML = "";
  if (!filteredRecs.length) tbody.appendChild(el("tr", null, el("td", { colspan: "8", style: "text-align:center;color:#94a3b8;padding:40px 0;" }, "没有符合条件的记录")));
  filteredRecs.forEach(r => tbody.appendChild(recordRow(r)));
}
function recordRow(r) {
  const today = todayStr();
  const due = isDueFollowUp(r), late = due && r.followUpDate < today;
  const followCell = isOpenFollowUp(r)
    ? el("div", { class: late ? "follow-late" : due ? "follow-due" : "" }, [el("div", null, r.followUpDate), el("div", { class: "sub" }, late ? "已逾期" : due ? "今天" : "待跟进")])
    : el("span", { class: "sub" }, "—");
  const kbN = (r.kbIds || []).length;
  const issueCell = [el("div", { style: "font-weight:600;" }, r.issue || "（无摘要）")];
  if ((r.images || []).length) issueCell.push(el("div", { class: "thumb-row" }, r.images.slice(0, 4).map(src => el("img", { class: "thumb", src: imgSrc(src), onclick: e => { e.stopPropagation(); zoomImg(imgSrc(src)); } }))));
  if (r.tags) issueCell.push(el("div", null, splitTags(r.tags).map(t => el("span", { class: "tag" }, t))));
  if (kbN) issueCell.push(el("div", { class: "sub" }, "📚 关联知识 " + kbN + " 篇"));
  return el("tr", { style: "cursor:pointer;", onclick: () => openDetail(r) }, [
    el("td", null, [el("div", null, r.date || ""), el("div", { class: "sub" }, r.agent || "")]),
    el("td", null, [el("strong", null, r.customer || "未命名客户"), r.contact ? el("div", { class: "sub" }, r.contact) : null, el("div", { class: "sub" }, [r.platform || "", r.orderNo ? " · " + r.orderNo : ""].join(""))]),
    el("td", null, [el("div", null, [r.brand || "", r.model ? " " + r.model : ""].join("").trim() || "—"), r.serial ? el("div", { class: "sub" }, "SN " + r.serial) : null, r.warranty ? el("div", { class: "sub" }, r.warranty) : null]),
    el("td", null, [el("div", null, r.category || ""), urgencyBadge(r.urgency)]),
    el("td", null, statusBadge(r.status)),
    el("td", null, issueCell),
    el("td", null, followCell),
    el("td", null, el("div", { class: "btns" }, [
      el("button", { class: "btn btn-ghost btn-xs", onclick: e => { e.stopPropagation(); openDetail(r); } }, "详情"),
      el("button", { class: "btn btn-primary btn-xs", onclick: e => { e.stopPropagation(); openRecordModal(r); } }, "编辑"),
      el("button", { class: "btn btn-danger btn-xs", onclick: e => { e.stopPropagation(); deleteRecord(r.id); } }, "删除")
    ]))
  ]);
}
function csvCell(v) {
  v = v == null ? "" : String(v);
  return /[",\n\r]/.test(v) ? '"' + v.replace(/"/g, '""') + '"' : v;
}
async function exportCsv() {
  try {
    const ids = filteredRecs.map(r => r.id);
    const csv = await apiInvoke("export_records_csv", { ids });
    const a = el("a", { href: URL.createObjectURL(new Blob([csv], { type: "text/csv;charset=utf-8" })), download: "售后记录_" + todayStr() + ".csv" });
    document.body.appendChild(a); a.click(); a.remove();
    toast("已导出 " + ids.length + " 条记录");
  } catch (e) { alert(e.message); }
}

// ===================== 售后记录：详情 =====================
function kv(pairs) {
  const dl = el("dl", { class: "kv" });
  pairs.forEach(([k, v]) => {
    if (v == null || v === "") return;
    dl.appendChild(el("dt", null, k));
    dl.appendChild(el("dd", null, String(v)));
  });
  return dl;
}
function section(title, node) {
  return el("div", { class: "section" }, [el("div", { class: "section-title" }, title), node]);
}
function imageGallery(ids) {
  const box = el("div", { class: "gallery" });
  (ids || []).forEach(id => box.appendChild(el("div", { class: "img-item" }, [
    el("img", { src: imgSrc(id), onclick: () => zoomImg(imgSrc(id)) }),
    el("div", { class: "cap", title: fileName(id) }, fileName(id))
  ])));
  return box;
}
// 通用附件行：o = { id, name, size, note, onRemove, extra:[按钮] }
function fileItem(o) {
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
}
function fileList(ids) {
  return (ids || []).map(id => { const m = blobMeta(id); return fileItem({ id, name: fileName(id), size: m ? m.size : null }); });
}
async function openDetail(rOrId) {
  let r = rOrId;
  if (!r) return;
  if (typeof r === "string") r = findRecord(r);
  if (!r) return;
  if (r.lean) {
    try { r = await loadFullRecord(r.id); } catch (e) { alert(e.message); return; }
  }
  await hydrateBlobUrls((r.images || []).concat(r.files || []));
  const body = $("detailBody");
  body.innerHTML = "";
  body.appendChild(el("div", { class: "modal-header" }, [
    el("h3", null, (r.customer || "未命名客户") + " · " + (r.issue || "售后记录")),
    el("div", { class: "btns" }, [
      el("button", { class: "btn btn-primary btn-sm", "data-act": "edit", "data-id": r.id }, "编辑"),
      el("button", { class: "btn btn-ghost btn-sm", "data-act": "close-detail" }, "✕")
    ])
  ]));
  const meta = [statusBadge(r.status), urgencyBadge(r.urgency), el("span", { class: "sub" }, "登记 " + (r.date || "") + " · 客服 " + (r.agent || "—") + " · 更新 " + fmtDateTime(r.updatedAt))];
  if (isDueFollowUp(r)) meta.push(el("span", { class: "badge st-pending" }, r.followUpDate < todayStr() ? "跟进已逾期" : "今天需跟进"));
  body.appendChild(el("div", { class: "article-meta" }, meta));
  body.appendChild(section("客户与产品", kv([
    ["客户", r.customer], ["联系方式", r.contact], ["平台", r.platform], ["订单号", r.orderNo],
    ["品牌 / 型号", [r.brand, r.model].filter(Boolean).join(" ")], ["SN", r.serial], ["购买日期", r.purchaseDate], ["保修", r.warranty],
    ["诊断", r.diagnosis], ["模式", r.mode], ["压力", r.pressure], ["面罩", r.mask]
  ])));
  const tags = splitTags(r.tags).map(t => el("span", { class: "tag" }, t));
  body.appendChild(section("问题", el("div", null, [
    el("div", { class: "article-meta" }, [el("span", { class: "badge st-doing" }, r.category || "未分类")].concat(tags)),
    el("div", { style: "font-weight:600;margin-bottom:6px;" }, r.issue || ""),
    r.detail ? el("div", { class: "chat-box", style: "max-height:none;" }, r.detail) : null
  ])));
  body.appendChild(section("处理情况", el("div", null, [
    kv([["处理方式", r.handleMethod], ["责任归属", r.responsibility], ["产生费用", r.cost], ["满意度", r.satisfaction], ["下次跟进", isOpenFollowUp(r) ? r.followUpDate : ""]]),
    r.solution ? el("div", { class: "chat-box", style: "max-height:none;margin-top:10px;" }, r.solution) : null
  ])));
  const logBox = el("div", null);
  (r.logs || []).forEach(l => logBox.appendChild(el("div", { class: "log-item" }, [
    el("div", { class: "t" }, el("span", null, fmtDateTime(l.time) + " · " + (l.agent || "—"))),
    el("div", null, l.note)
  ])));
  const stSel = el("select", null, STATUSES.map(s => el("option", { value: s }, s)));
  stSel.value = r.status;
  stSel.style.width = "120px";
  const noteBox = el("textarea", { rows: "2", placeholder: "追加一条跟进记录..." });
  noteBox.style.width = "100%";
  logBox.appendChild(el("div", { class: "link-row", style: "grid-template-columns:1fr 120px auto;align-items:start;margin-top:10px;" }, [
    noteBox, stSel,
    el("button", { class: "btn btn-primary", "data-act": "follow-save", "data-id": r.id }, "添加跟进")
  ]));
  body.appendChild(section("跟进记录", logBox));
  body.appendChild(section("聊天记录与凭证", el("div", null, [
    r.chatLog ? el("div", { class: "chat-box" }, r.chatLog) : el("p", { class: "sub" }, "无聊天记录"),
    (r.images || []).length || (r.files || []).length ? el("div", { style: "margin-top:10px;" }, [imageGallery(r.images), el("div", { style: "height:8px;" }), fileList(r.files)]) : null
  ])));
  const linked = (r.kbIds || []).map(id => findArticle(id)).filter(Boolean);
  body.appendChild(section("关联知识", linked.length
      ? el("div", { class: "kb-pick", style: "max-height:none;" }, linked.map(a => el("div", { class: "row" }, [el("span", null, a.title), el("button", { class: "btn btn-ghost btn-xs", "data-act": "kb-open", "data-id": a.id }, "阅读")])))
      : el("p", { class: "sub" }, "未关联知识")));
  if (r.lesson) body.appendChild(section("经验总结", el("div", { class: "hint-box", style: "margin:0;" }, r.lesson)));
  $("detailModal").classList.add("active");
  body.scrollTop = 0;
}
async function addFollowUp(id) {
  let r;
  try { r = await loadFullRecord(id); } catch (e) { alert(e.message); return; }
  if (!r) return;
  const noteBox = $("detailBody").querySelector("textarea");
  const stSel = $("detailBody").querySelector("select");
  const note = noteBox.value.trim();
  if (!note) return toast("请先填写跟进内容");
  const item = JSON.parse(JSON.stringify(r));
  item.logs = (item.logs || []).concat([{ time: new Date().toISOString(), agent: agent || r.agent, note }]);
  item.status = stSel.value;
  const data = await postJson("/api/records", { action: "save", item });
  records = data.list;
  renderRecords(); renderStats();
  openDetail(id);
  toast("已添加跟进");
}

// ===================== 售后记录：新增 / 编辑 =====================
function blankRecord() {
  return { id: "", createdAt: "", date: todayStr(), agent: agent, customer: "", contact: "", platform: "", orderNo: "", brand: "", model: "", serial: "", purchaseDate: "", warranty: "", diagnosis: "", mode: "", pressure: "", mask: "", category: "使用指导", tags: "", urgency: "一般", issue: "", detail: "", status: "待处理", handleMethod: "", responsibility: "", solution: "", cost: "", satisfaction: "未回访", needFollowUp: false, followUpDate: "", kbIds: [], logs: [], chatLog: "", images: [], files: [], lesson: "" };
}
async function openRecordModal(r) {
  recSession++;
  if (r && r.lean) {
    try { r = await loadFullRecord(r.id); } catch (e) { alert(e.message); return; }
  }
  draft = r ? JSON.parse(JSON.stringify(r)) : blankRecord();
  draft.logs = draft.logs || []; draft.kbIds = draft.kbIds || []; draft.images = draft.images || []; draft.files = draft.files || [];
  pendingImages = []; pendingFiles = [];
  closeModal("detailModal");
  $("recModalTitle").innerText = r ? "编辑售后记录" : "新增售后记录";
  $("r_id").value = draft.id;
  setVal("r_date", draft.date || todayStr());
  setVal("r_agent", draft.agent || agent);
  fillSelect($("r_platform"), PLATFORMS, "未选择", draft.platform);
  fillSelect($("r_category"), recordCategories(), null, draft.category || "使用指导");
  fillSelect($("r_urgency"), URGENCIES, null, draft.urgency || "一般");
  fillSelect($("r_status"), STATUSES, null, draft.status || "待处理");
  fillSelect($("r_warranty"), WARRANTIES, "未选择", draft.warranty);
  fillSelect($("r_diagnosis"), DIAGNOSES, "未选择", draft.diagnosis);
  fillSelect($("r_mode"), MODES, "未选择", draft.mode);
  fillSelect($("r_mask"), MASKS, "未选择", draft.mask);
  fillSelect($("r_handleMethod"), HANDLE_METHODS, "未选择", draft.handleMethod);
  fillSelect($("r_responsibility"), RESPONSIBILITIES, "未选择", draft.responsibility);
  fillSelect($("r_satisfaction"), SATISFACTIONS, null, draft.satisfaction || "未回访");
  ["r_customer", "r_contact", "r_orderNo", "r_brand", "r_model", "r_serial", "r_purchaseDate", "r_pressure", "r_tags", "r_issue", "r_detail", "r_solution", "r_cost", "r_followUpDate", "r_lesson"].forEach(id => setVal(id, draft[id.slice(2)]));
  setVal("r_chatLog", draft.chatLog);
  $("r_needFollowUp").checked = !!draft.needFollowUp;
  setVal("r_kbSearch", "");
  renderLogs(); renderRecImages(); renderRecFiles(); renderKbChips(); renderKbRecs(); renderKbPick("");
  $("recModal").classList.add("active");
  $("recModal").querySelector(".modal-card").scrollTop = 0;
}
function readRecordForm() {
  const g = id => $(id).value.trim();
  return {
    id: $("r_id").value, createdAt: draft.createdAt,
    date: g("r_date") || todayStr(), agent: g("r_agent") || agent,
    customer: g("r_customer"), contact: g("r_contact"), platform: $("r_platform").value, orderNo: g("r_orderNo"),
    brand: g("r_brand"), model: g("r_model"), serial: g("r_serial"), purchaseDate: g("r_purchaseDate"), warranty: $("r_warranty").value,
    diagnosis: $("r_diagnosis").value, mode: $("r_mode").value, pressure: g("r_pressure"), mask: $("r_mask").value,
    category: $("r_category").value, urgency: $("r_urgency").value, tags: g("r_tags"), issue: g("r_issue"), detail: g("r_detail"),
    status: $("r_status").value, handleMethod: $("r_handleMethod").value, responsibility: $("r_responsibility").value, cost: g("r_cost"), satisfaction: $("r_satisfaction").value,
    needFollowUp: $("r_needFollowUp").checked, followUpDate: $("r_needFollowUp").checked ? g("r_followUpDate") : "",
    solution: g("r_solution"), logs: draft.logs, kbIds: draft.kbIds, lesson: g("r_lesson"),
    chatLog: g("r_chatLog"), images: draft.images, files: draft.files
  };
}
async function saveRecord() {
  const item = readRecordForm();
  if (!item.customer) return toast("请填写客户名称");
  if (!item.issue) return toast("请填写问题摘要");
  const btn = $("recSaveBtn");
  btn.disabled = true;
  try {
    if (pendingImages.length || pendingFiles.length) {
      btn.innerText = "上传图片 / 附件中...";
      const metas = await uploadBlobs(pendingImages.concat(pendingFiles));
      metas.forEach(m => (m.kind === "image" ? draft.images : draft.files).push(m.id));
      pendingImages = []; pendingFiles = [];
    }
    btn.innerText = "保存中...";
    const data = await postJson("/api/records", { action: "save", item });
    records = data.list;
    draft = null;
    closeModal("recModal");
    renderRecords(); renderStats();
    toast("已保存");
  } catch (e) {
    alert("保存失败：" + e.message);
  } finally {
    btn.disabled = false; btn.innerText = "保存记录";
  }
}
async function deleteRecord(id) {
  const r = findRecord(id);
  if (!r) return;
  if (!confirm("确定删除「" + (r.customer || "") + "」的这条售后记录？\n记录里的图片和附件会一并删除，不可恢复。")) return;
  const data = await postJson("/api/records", { action: "delete", id });
  records = data.list;
  await refreshBlobs();
  closeModal("detailModal");
  renderRecords(); renderStats();
  toast("已删除");
}
function renderLogs() {
  const box = $("r_logList");
  box.innerHTML = "";
  draft.logs.forEach((l, i) => box.appendChild(el("div", { class: "log-item" }, [
    el("div", { class: "t" }, [el("span", null, fmtDateTime(l.time) + " · " + (l.agent || "—")), el("button", { onclick: () => { draft.logs.splice(i, 1); renderLogs(); } }, "删除")]),
    el("div", null, l.note)
  ])));
}
function addLogEntry() {
  const note = $("r_logNote").value.trim();
  if (!note) return toast("请先填写跟进内容");
  draft.logs.push({ time: new Date().toISOString(), agent: $("r_agent").value.trim() || agent, note });
  setVal("r_logNote", "");
  renderLogs();
}

// ---- 图片 / 附件 ----
function compressImage(file) {
  return new Promise((resolve, reject) => {
    if (!/^image\//.test(file.type)) return reject(new Error("不是图片文件：" + file.name));
    if (/svg/i.test(file.type)) return reject(new Error("暂不支持 SVG 图片"));
    if (/gif/i.test(file.type) || file.size < 120 * 1024) return resolve({ blob: file, name: file.name || "图片", w: 0, h: 0 });
    const url = URL.createObjectURL(file);
    const img = new Image();
    img.onload = () => {
      URL.revokeObjectURL(url);
      try {
        const max = 1600, s = Math.min(1, max / Math.max(img.width, img.height));
        const c = document.createElement("canvas");
        c.width = Math.round(img.width * s); c.height = Math.round(img.height * s);
        const ctx = c.getContext("2d");
        ctx.fillStyle = "#fff"; ctx.fillRect(0, 0, c.width, c.height); ctx.drawImage(img, 0, 0, c.width, c.height);
        c.toBlob(b => b ? resolve({ blob: b, name: (file.name || "图片").replace(/\.[^.]*$/, "") + ".jpg", w: c.width, h: c.height }) : reject(new Error("图片压缩失败")), "image/jpeg", 0.85);
      } catch (e) { reject(e); }
    };
    img.onerror = () => { URL.revokeObjectURL(url); reject(new Error("图片无法读取：" + file.name)); };
    img.src = url;
  });
}
function previewItem(src, name, onRemove) {
  return el("div", { class: "img-item" }, [
    el("img", { src, onclick: () => zoomImg(src) }),
    el("button", { class: "del", title: "移除", onclick: onRemove }, "×"),
    el("div", { class: "cap", title: name }, name)
  ]);
}
function addPendingImages(files) {
  const s = recSession;
  Array.from(files || []).forEach(f => compressImage(f).then(it => {
    if (s !== recSession) return;
    pendingImages.push(it);
    if ($("recModal").classList.contains("active")) renderRecImages();
  }).catch(e => toast(e.message)));
}
function addPendingFiles(files) {
  Array.from(files || []).forEach(f => {
    if (f.size > MAX_FILE) return toast(f.name + " 超过 20MB，已跳过");
    pendingFiles.push({ blob: f, name: f.name || "附件" });
  });
  if ($("recModal").classList.contains("active")) renderRecFiles();
}
async function renderRecImages() {
  await hydrateBlobUrls(draft.images);
  const box = $("r_imgPreview");
  box.innerHTML = "";
  draft.images.forEach((id, i) => box.appendChild(previewItem(imgSrc(id), fileName(id), () => { draft.images.splice(i, 1); renderRecImages(); })));
  pendingImages.forEach((it, i) => box.appendChild(previewItem(it.url || (it.url = URL.createObjectURL(it.blob)), it.name + "（待上传）", () => { pendingImages.splice(i, 1); renderRecImages(); })));
}
function renderRecFiles() {
  const box = $("r_filePreview");
  box.innerHTML = "";
  const items = draft.files.map((id, i) => { const m = blobMeta(id); return { id, name: fileName(id), size: m ? m.size : null, onRemove: () => { draft.files.splice(i, 1); renderRecFiles(); } }; })
    .concat(pendingFiles.map((it, i) => ({ name: it.name + "（待上传）", size: it.blob.size, onRemove: () => { pendingFiles.splice(i, 1); renderRecFiles(); } })));
  if (!items.length) { box.appendChild(el("p", { class: "sub" }, "暂无附件")); return; }
  items.forEach(it => box.appendChild(fileItem(it)));
}
function onPaste(e) {
  if (!$("recModal").classList.contains("active") || !e.clipboardData) return;
  const imgs = [];
  for (const it of e.clipboardData.items) {
    if (it.type && it.type.indexOf("image") === 0) { const f = it.getAsFile(); if (f) imgs.push(f); }
  }
  if (imgs.length) { addPendingImages(imgs); toast("已添加 " + imgs.length + " 张截图"); }
}
async function uploadBlobs(items) {
  if (!items.length) return [];
  const fd = new FormData();
  items.forEach(it => { fd.append("files", it.blob, it.name); fd.append("wh", (it.w || 0) + "x" + (it.h || 0)); });
  const res = await fetch("/api/blobs?a=upload", { method: "POST", headers: authHeaders(), body: fd });
  if (res.status === 401) return logout();
  const data = await res.json();
  if (!res.ok) throw new Error(data.msg || "上传失败");
  (data.list || []).forEach(addBlob);
  return data.list || [];
}

// ---- 关联知识 ----
function renderKbChips() {
  const box = $("r_kbChips");
  box.innerHTML = "";
  if (!draft.kbIds.length) box.appendChild(el("span", { class: "sub" }, "尚未关联"));
  draft.kbIds.forEach(id => {
    const a = findArticle(id);
    if (!a) return;
    box.appendChild(el("span", { class: "chip" }, [
      a.title,
      el("button", { title: "移除", onclick: () => { draft.kbIds = draft.kbIds.filter(x => x !== id); renderKbChips(); renderKbRecs(); } }, "×")
    ]));
  });
}
function recommendKb(category, tags) {
  const words = splitTags(category + " " + tags);
  return articles.map(a => {
    let score = 0;
    if ((a.relatedCategories || []).indexOf(category) >= 0) score += 10;
    const hay = a.title + " " + (a.tags || []).join(" ") + " " + (a.category || "");
    words.forEach(w => { if (hay.indexOf(w) >= 0) score += 2; });
    return { a, score };
  }).filter(x => x.score > 0).sort((x, y) => y.score - x.score).map(x => x.a);
}
function renderKbRecs() {
  const box = $("r_kbRec");
  box.innerHTML = "";
  const list = recommendKb($("r_category").value, $("r_tags").value).filter(a => draft.kbIds.indexOf(a.id) < 0).slice(0, 6);
  if (!list.length) { box.appendChild(el("div", { class: "row" }, el("span", { class: "sub" }, "暂无推荐，可在左侧搜索后添加"))); return; }
  list.forEach(a => box.appendChild(el("div", { class: "row" }, [
    el("span", { title: a.title }, a.title),
    el("span", { class: "btns" }, [
      el("button", { class: "btn btn-ghost btn-xs", "data-act": "kb-open", "data-id": a.id }, "阅读"),
      el("button", { class: "btn btn-primary btn-xs", onclick: () => { draft.kbIds.push(a.id); renderKbChips(); renderKbRecs(); } }, "关联")
    ])
  ])));
}
function renderKbPick(q) {
  const box = $("r_kbPick");
  box.innerHTML = "";
  q = (q || "").trim().toLowerCase();
  if (!q) return;
  const list = articles.filter(a => (a.title + " " + (a.tags || []).join(" ") + " " + (a.category || "")).toLowerCase().indexOf(q) >= 0).slice(0, 8);
  if (!list.length) { box.appendChild(el("div", { class: "row" }, el("span", { class: "sub" }, "没有匹配的知识"))); return; }
  list.forEach(a => {
    const linked = draft.kbIds.indexOf(a.id) >= 0;
    box.appendChild(el("div", { class: "row" }, [
      el("span", { title: a.title }, a.title),
      el("span", { class: "btns" }, [
        el("button", { class: "btn btn-ghost btn-xs", "data-act": "kb-open", "data-id": a.id }, "阅读"),
        linked ? el("span", { class: "sub" }, "已关联") : el("button", { class: "btn btn-primary btn-xs", onclick: () => { draft.kbIds.push(a.id); renderKbChips(); renderKbRecs(); renderKbPick($("r_kbSearch").value); } }, "添加")
      ])
    ]));
  });
}

// ===================== Markdown（知识正文）=====================
function isSafeUrl(u) { return /^(https?:\/\/|\/(?!\/)|mailto:|#)/i.test(u); }
function mdInline(src) {
  let s = esc(src);
  const codes = [];
  s = s.replace(/\x60([^\x60]+)\x60/g, (m, c) => { codes.push("<code>" + c + "</code>"); return "\x00" + (codes.length - 1) + "\x00"; });
  s = s.replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, (m, alt, url) => isSafeUrl(url) ? '<img class="md-img" src="' + url + '" alt="' + alt + '">' : m);
  s = s.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (m, t, url) => isSafeUrl(url) ? '<a href="' + url + '" target="_blank" rel="noopener">' + t + "</a>" : m);
  s = s.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  s = s.replace(/(^|[^*])\*([^*\s][^*]*)\*/g, "$1<em>$2</em>");
  s = s.replace(/~~([^~]+)~~/g, "<del>$1</del>");
  s = s.replace(/\x00(\d+)\x00/g, (m, i) => codes[+i]);
  return s;
}
function splitRow(line) {
  return line.trim().replace(/^\|/, "").replace(/\|$/, "").split("|").map(c => c.trim());
}
function mdToHtml(src) {
  const lines = String(src || "").replace(/\r\n?/g, "\n").split("\n");
  const out = [];
  const buf = [];
  const flushPara = () => { if (buf.length) { out.push("<p>" + mdInline(buf.join(" ")) + "</p>"); buf.length = 0; } };
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (/^\s*$/.test(line)) { flushPara(); i++; continue; }
    // 围栏代码块
    if (/^\s*\x60{3}/.test(line)) {
      flushPara();
      const code = [];
      i++;
      while (i < lines.length && !/^\s*\x60{3}/.test(lines[i])) { code.push(lines[i]); i++; }
      i++;
      out.push("<pre><code>" + esc(code.join("\n")) + "</code></pre>");
      continue;
    }
    // 表格
    if (line.indexOf("|") >= 0 && i + 1 < lines.length && /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/.test(lines[i + 1])) {
      flushPara();
      const head = splitRow(line);
      const aligns = splitRow(lines[i + 1]).map(c => (/^:-+:$/.test(c) ? "center" : /^-+:$/.test(c) ? "right" : "left"));
      i += 2;
      const rows = [];
      while (i < lines.length && lines[i].indexOf("|") >= 0 && !/^\s*$/.test(lines[i])) { rows.push(splitRow(lines[i])); i++; }
      let h = '<div class="table-scroll"><table><thead><tr>' + head.map((c, k) => '<th style="text-align:' + (aligns[k] || "left") + '">' + mdInline(c) + "</th>").join("") + "</tr></thead><tbody>";
      rows.forEach(r => { h += "<tr>" + head.map((c, k) => "<td>" + mdInline(r[k] == null ? "" : r[k]) + "</td>").join("") + "</tr>"; });
      out.push(h + "</tbody></table></div>");
      continue;
    }
    // 标题
    const h = /^(#{1,4})\s+(.*)$/.exec(line);
    if (h) { flushPara(); out.push("<h" + h[1].length + ">" + mdInline(h[2]) + "</h" + h[1].length + ">"); i++; continue; }
    // 分隔线
    if (/^\s*(-{3,}|\*{3,})\s*$/.test(line)) { flushPara(); out.push("<hr>"); i++; continue; }
    // 引用
    if (/^\s*>\s?/.test(line)) {
      flushPara();
      const q = [];
      while (i < lines.length && /^\s*>/.test(lines[i])) { q.push(lines[i].replace(/^\s*>\s?/, "")); i++; }
      out.push("<blockquote>" + mdInline(q.join(" ")) + "</blockquote>");
      continue;
    }
    // 列表
    if (/^\s*[-*+]\s+/.test(line)) {
      flushPara();
      const items = [];
      while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i])) { items.push("<li>" + mdInline(lines[i].replace(/^\s*[-*+]\s+/, "")) + "</li>"); i++; }
      out.push("<ul>" + items.join("") + "</ul>");
      continue;
    }
    if (/^\s*\d+[.)]\s+/.test(line)) {
      flushPara();
      const items = [];
      while (i < lines.length && /^\s*\d+[.)]\s+/.test(lines[i])) { items.push("<li>" + mdInline(lines[i].replace(/^\s*\d+[.)]\s+/, "")) + "</li>"); i++; }
      out.push("<ol>" + items.join("") + "</ol>");
      continue;
    }
    buf.push(line.trim());
    i++;
  }
  flushPara();
  return out.join("\n");
}

// ===================== 知识库 =====================
function kbCategories() { return union(KB_CATEGORIES, articles.map(a => a.category)); }
function renderKb() {
  fillSelect($("kbCategory"), kbCategories(), "全部分类", kbFilter.category);
  const kw = kbFilter.kw.trim().toLowerCase();
  const list = articles
    .filter(a => (!kbFilter.category || a.category === kbFilter.category) && (!kw || (a.title + " " + (a.tags || []).join(" ") + " " + (a.summary || "") + " " + (a.content || "")).toLowerCase().indexOf(kw) >= 0))
    .sort((x, y) => ((y.pinned ? 1 : 0) - (x.pinned ? 1 : 0)) || String(y.updatedAt || "").localeCompare(String(x.updatedAt || "")));
  $("kbCount").innerText = "共 " + list.length + " 篇知识" + (kw || kbFilter.category ? "（全部 " + articles.length + " 篇）" : "");
  const box = $("kbCards");
  box.innerHTML = "";
  if (!list.length) box.appendChild(el("p", { class: "sub" }, "没有匹配的知识。可以点击右上角“新建知识”，或“载入示例知识”。"));
  list.forEach(a => box.appendChild(el("div", { class: "card", onclick: () => openArticle(a) }, [
    a.pinned ? el("span", { class: "pin", title: "置顶" }, "📌") : null,
    el("h4", null, a.title),
    el("div", { class: "sum" }, a.summary || ""),
    el("div", { class: "article-meta", style: "margin:8px 0 0;" }, [el("span", { class: "badge st-doing" }, a.category || "未分类")].concat((a.tags || []).slice(0, 4).map(t => el("span", { class: "tag" }, t)))),
    el("div", { class: "meta" }, [el("span", null, "更新 " + fmtDateTime(a.updatedAt)), el("span", null, (a.images || []).length + " 图 · " + ((a.files || []).length + (a.links || []).length) + " 附件")])
  ])));
}
async function openArticle(a) {
  if (!a) return;
  if (a.lean || !a.content) {
    try { a = await loadFullArticle(a.id); } catch (e) { alert(e.message); return; }
  }
  await hydrateBlobUrls(a.images || []);
  const body = $("kbViewBody");
  body.innerHTML = "";
  body.appendChild(el("div", { class: "modal-header" }, [
    el("h3", null, a.title),
    el("div", { class: "btns" }, [
      el("button", { class: "btn btn-primary btn-sm", "data-act": "kb-edit", "data-id": a.id }, "编辑"),
      el("button", { class: "btn btn-danger btn-sm", "data-act": "kb-del", "data-id": a.id }, "删除"),
      el("button", { class: "btn btn-ghost btn-sm", "data-act": "close-kb-view" }, "✕")
    ])
  ]));
  const meta = [el("span", { class: "badge st-doing" }, a.category || "未分类")].concat((a.tags || []).map(t => el("span", { class: "tag" }, t)));
  meta.push(el("span", { class: "sub" }, "更新 " + fmtDateTime(a.updatedAt) + (a.author ? " · " + a.author : "")));
  body.appendChild(el("div", { class: "article-meta" }, meta));
  if (a.summary) body.appendChild(el("div", { class: "hint-box" }, a.summary));
  if (a.models) body.appendChild(el("div", { class: "sub", style: "margin-bottom:10px;" }, "适用型号 / 品牌：" + a.models));
  const content = el("div", { class: "article" });
  let htmlContent = mdToHtml(a.content);
  const reBlob = /\/api\/blob\/(b_[A-Za-z0-9]+)/g;
  const needed = [];
  let mm; while ((mm = reBlob.exec(a.content || ""))) needed.push(mm[1]);
  await hydrateBlobUrls(needed);
  htmlContent = htmlContent.replace(reBlob, (m, id) => blobUrlCache[id] || m);
  content.innerHTML = htmlContent;
  body.appendChild(content);
  if ((a.images || []).length) body.appendChild(section("图片", imageGallery(a.images)));
  if ((a.files || []).length || (a.links || []).length) {
    body.appendChild(section("附件与链接", el("div", null, fileList(a.files).concat((a.links || []).map(l =>
      el("div", { class: "file-item" }, [el("span", { class: "file-icon" }, "链接"), el("a", { class: "name", href: l.url, target: "_blank", rel: "noopener" }, l.name || l.url)])
    )))));
  }
  const related = records.filter(r => (r.kbIds || []).indexOf(a.id) >= 0);
  if (related.length) body.appendChild(section("相关售后记录（" + related.length + "）", el("div", { class: "kb-pick", style: "max-height:none;" }, related.map(r =>
        el("div", { class: "row" }, [el("span", { title: r.issue || "" }, (r.date || "") + " · " + (r.customer || "") + "：" + (r.issue || "")), el("button", { class: "btn btn-ghost btn-xs", "data-act": "detail", "data-id": r.id }, "查看")])
  ))));
  $("kbViewModal").classList.add("active");
  body.scrollTop = 0;
}
async function openKbEditor(a) {
  if (a && (a.lean || !a.content)) {
    try { a = await loadFullArticle(a.id); } catch (e) { alert(e.message); return; }
  }
  kbDraft = a ? JSON.parse(JSON.stringify(a)) : { id: "", title: "", category: kbCategories()[0], tags: [], summary: "", content: "", images: [], files: [], links: [], relatedCategories: [], models: "", pinned: false, author: agent, createdAt: "", updatedAt: "" };
  kbDraft.tags = kbDraft.tags || []; kbDraft.images = kbDraft.images || []; kbDraft.files = kbDraft.files || [];
  kbDraft.links = kbDraft.links || []; kbDraft.relatedCategories = kbDraft.relatedCategories || [];
  closeModal("kbViewModal");
  $("kbModalTitle").innerText = a ? "编辑知识" : "新建知识";
  setVal("k_title", kbDraft.title); setVal("k_category", kbDraft.category); setVal("k_tags", kbDraft.tags.join(", "));
  setVal("k_models", kbDraft.models); setVal("k_summary", kbDraft.summary);
  $("k_pinned").checked = !!kbDraft.pinned;
  setVal("k_content", kbDraft.content);
  $("k_previewBox").hidden = true;
  renderKbRelated(); renderKbImages(); renderKbFiles(); renderKbLinks();
  $("kbModal").classList.add("active");
  $("kbModal").querySelector(".modal-card").scrollTop = 0;
}
function insertAtCursor(text) {
  const t = $("k_content");
  const s = t.selectionStart, e = t.selectionEnd;
  t.value = t.value.slice(0, s) + text + t.value.slice(e);
  t.selectionStart = t.selectionEnd = s + text.length;
  t.focus();
}
function renderKbRelated() {
  const box = $("k_related");
  box.innerHTML = "";
  recordCategories().forEach(c => box.appendChild(el("label", null, [
    el("input", { type: "checkbox", checked: kbDraft.relatedCategories.indexOf(c) >= 0, onchange: e => {
      if (e.target.checked) kbDraft.relatedCategories.push(c);
      else kbDraft.relatedCategories = kbDraft.relatedCategories.filter(x => x !== c);
    } }),
    c
  ])));
}
async function renderKbImages() {
  await hydrateBlobUrls(kbDraft.images);
  const box = $("k_imgList");
  box.innerHTML = "";
  if (!kbDraft.images.length) box.appendChild(el("p", { class: "sub" }, "暂无图片"));
  kbDraft.images.forEach((id, i) => box.appendChild(el("div", { class: "img-item" }, [
    el("img", { src: imgSrc(id), onclick: () => zoomImg(imgSrc(id)) }),
    el("div", { class: "cap", title: fileName(id) }, fileName(id)),
    el("div", { class: "btns" }, [
      el("button", { class: "btn btn-ghost btn-xs", onclick: () => insertAtCursor("![" + fileName(id) + "](/api/blob/" + id + ")") }, "插入正文"),
      el("button", { class: "btn btn-danger btn-xs", onclick: () => { kbDraft.images.splice(i, 1); renderKbImages(); } }, "移除")
    ])
  ])));
}
function renderKbFiles() {
  const box = $("k_fileList");
  box.innerHTML = "";
  if (!kbDraft.files.length) box.appendChild(el("p", { class: "sub" }, "暂无附件"));
  kbDraft.files.forEach((id, i) => { const m = blobMeta(id); box.appendChild(fileItem({ id, name: fileName(id), size: m ? m.size : null, onRemove: () => { kbDraft.files.splice(i, 1); renderKbFiles(); } })); });
}
function renderKbLinks() {
  const box = $("k_linkList");
  box.innerHTML = "";
  kbDraft.links.forEach((l, i) => box.appendChild(el("div", { class: "link-row" }, [
    el("input", { value: l.name || "", placeholder: "链接名称（如：视频教程）", oninput: e => { l.name = e.target.value; } }),
    el("input", { value: l.url || "", placeholder: "https://...（网盘、视频等外链）", oninput: e => { l.url = e.target.value; } }),
    el("button", { class: "btn btn-danger btn-sm", onclick: () => { kbDraft.links.splice(i, 1); renderKbLinks(); } }, "删除")
  ])));
}
function kbPickImages(insert) {
  const inp = $("kbImgInput");
  inp.onchange = async () => {
    const files = Array.from(inp.files || []);
    inp.value = "";
    for (const f of files) {
      try {
        const metas = await uploadBlobs([await compressImage(f)]);
        const m = metas[0];
        if (!m) continue;
        kbDraft.images.push(m.id);
        if (insert) insertAtCursor("![" + m.name + "](/api/blob/" + m.id + ")");
      } catch (e) { toast(e.message); }
    }
    renderKbImages(); renderFiles();
  };
  inp.click();
}
function kbPickFiles() {
  const inp = $("kbFileInput");
  inp.onchange = async () => {
    const files = Array.from(inp.files || []);
    inp.value = "";
    try {
      const metas = await uploadBlobs(files.filter(f => f.size <= MAX_FILE).map(f => ({ blob: f, name: f.name })));
      kbDraft.files = kbDraft.files.concat(metas.map(m => m.id));
      renderKbFiles(); renderFiles();
    } catch (e) { alert("上传失败：" + e.message); }
  };
  inp.click();
}
async function saveKb() {
  kbDraft.title = $("k_title").value.trim();
  kbDraft.category = $("k_category").value.trim() || "未分类";
  kbDraft.tags = splitTags($("k_tags").value);
  kbDraft.models = $("k_models").value.trim();
  kbDraft.pinned = $("k_pinned").checked;
  kbDraft.summary = $("k_summary").value.trim();
  kbDraft.content = $("k_content").value;
  if (!kbDraft.title) return toast("请填写标题");
  const data = await postJson("/api/kb", { action: "save", item: kbDraft });
  articles = data.list;
  closeModal("kbModal");
  renderKb(); renderKbRecs();
  toast("已保存知识");
}
async function deleteArticle(id) {
  const a = findArticle(id);
  if (!a) return;
  if (!confirm("确定删除知识「" + a.title + "」？\n只被这篇知识引用的图片和附件会一并删除。")) return;
  const data = await postJson("/api/kb", { action: "delete", id });
  articles = data.list;
  await refreshBlobs();
  closeModal("kbViewModal");
  renderKb(); renderKbRecs();
  toast("已删除知识");
}
async function seedKb() {
  if (!confirm("将补充缺失的示例知识（已有的不会重复），继续？")) return;
  const data = await postJson("/api/kb", { action: "seed" });
  articles = data.list;
  renderKb(); renderKbRecs();
  toast(data.added ? "新增 " + data.added + " 篇示例知识" : "示例知识都已存在");
}

// ===================== 资料库 =====================
function usageMap() {
  const m = {};
  const add = (id, label) => { if (!id || /^(data:|https?:)/.test(id)) return; (m[id] = m[id] || []).push(label); };
  records.forEach(r => (r.images || []).concat(r.files || []).forEach(id => add(id, "记录：" + (r.customer || ""))));
  articles.forEach(a => {
    (a.images || []).concat(a.files || []).forEach(id => add(id, "知识：" + (a.title || "")));
    const re = /\/api\/blob\/(b_[A-Za-z0-9]+)/g;
    let mm;
    while ((mm = re.exec(String(a.content || "") + JSON.stringify(a.links || [])))) add(mm[1], "知识：" + (a.title || ""));
  });
  return m;
}
async function renderFiles() {
  await hydrateBlobUrls(blobList.map(b => b.id));
  const usage = usageMap(), kw = fileFilter.kw.trim().toLowerCase();
  const list = blobList.filter(b =>
    (!fileFilter.kind || b.kind === fileFilter.kind) &&
    (!kw || String(b.name || "").toLowerCase().indexOf(kw) >= 0) &&
    (!fileFilter.usage || (fileFilter.usage === "used") === !!usage[b.id])
  );
  const total = blobList.reduce((a, b) => a + (b.size || 0), 0);
  const unused = blobList.filter(b => !usage[b.id]).length;
  $("fileSummary").innerText = "共 " + blobList.length + " 个（" + fmtSize(total) + "），未被引用 " + unused + " 个";
  const imgs = list.filter(b => b.kind === "image"), files = list.filter(b => b.kind !== "image");
  $("imgTitle").innerText = "图片（" + imgs.length + "）";
  const g = $("fileImages");
  g.innerHTML = "";
  imgs.forEach(b => {
    const u = usage[b.id];
    g.appendChild(el("div", { class: "img-item" }, [
      el("img", { src: "/api/blob/" + b.id, onclick: () => zoomImg("/api/blob/" + b.id) }),
      el("div", { class: "cap", title: b.name }, b.name),
      el("div", { class: "btns" }, [
        el("a", { class: "btn btn-ghost btn-xs", href: "/api/blob/" + b.id + "?dl=1" }, "下载"),
        el("button", { class: "btn btn-ghost btn-xs", "data-act": "blob-copy", "data-id": b.id }, "链接"),
        el("button", { class: "btn btn-ghost btn-xs", "data-act": "blob-rename", "data-id": b.id }, "改名"),
        el("button", { class: "btn btn-danger btn-xs", "data-act": "blob-del", "data-id": b.id }, "删除")
      ]),
      el("div", { class: "cap", style: "color:" + (u ? "#059669" : "#b45309") + ";", title: u ? u.join("\n") : "" }, u ? "已被引用 " + u.length + " 处" : "未被引用")
    ]));
  });
  const fl = $("fileList");
  fl.innerHTML = "";
  if (!files.length) fl.appendChild(el("p", { class: "sub" }, "暂无文件"));
  files.forEach(b => {
    const u = usage[b.id];
    fl.appendChild(fileItem({
      id: b.id, name: b.name, size: b.size,
      note: fmtDateTime(b.createdAt) + " · " + (u ? "已被引用 " + u.length + " 处" : "未被引用"),
      extra: [
        el("button", { class: "btn btn-ghost btn-xs", "data-act": "blob-copy", "data-id": b.id }, "复制链接"),
        el("button", { class: "btn btn-ghost btn-xs", "data-act": "blob-rename", "data-id": b.id }, "改名"),
        el("button", { class: "btn btn-danger btn-xs", "data-act": "blob-del", "data-id": b.id }, "删除")
      ]
    }));
  });
}
async function uploadToLibrary(files) {
  files = Array.from(files || []);
  if (!files.length) return;
  toast("开始上传 " + files.length + " 个文件...");
  const items = [];
  for (const f of files) {
    if (f.size > MAX_FILE) { toast(f.name + " 超过 20MB，已跳过"); continue; }
    if (/^image\//.test(f.type) && !/svg/i.test(f.type)) {
      try { items.push(await compressImage(f)); } catch (e) { toast(e.message); }
    } else items.push({ blob: f, name: f.name || "文件" });
  }
  const metas = await uploadBlobs(items);
  renderFiles();
  toast("已上传 " + metas.length + " 个文件");
}
async function blobDelete(id) {
  const b = blobMap[id];
  const used = usageMap()[id];
  if (!confirm("确定删除「" + (b ? b.name : id) + "」？" + (used ? "\n注意：它仍被 " + used.length + " 处引用，删除后那些地方会显示不出来。" : ""))) return;
  await postJson("/api/blobs", { action: "delete", ids: [id] });
  blobList = blobList.filter(x => x.id !== id);
  delete blobMap[id];
  renderFiles();
  toast("已删除");
}
async function blobRename(id) {
  const b = blobMap[id];
  const name = prompt("新的文件名", b ? b.name : "");
  if (!name || !name.trim()) return;
  const data = await postJson("/api/blobs", { action: "rename", id, name: name.trim() });
  addBlob(data.item);
  renderFiles();
}
async function blobCopy(id) {
  const url = "snow-blob://" + id;
  try { await navigator.clipboard.writeText(url); toast("已复制内部引用：" + url); } catch (e) { prompt("复制下面的引用", url); }
} catch (e) { prompt("复制下面的链接", url); }
}
async function blobCleanup() {
  if (!confirm("将删除所有没有被任何记录或知识引用的图片 / 文件，确定继续？")) return;
  const data = await postJson("/api/blobs", { action: "cleanup" });
  await refreshBlobs();
  renderFiles();
  toast("已清理 " + data.deleted + " 个文件");
}

// ===================== 统计 =====================
function periodRecords() {
  const now = new Date(), today = todayStr();
  let from = "";
  if (statPeriod === "30") from = dateStr(new Date(now.getTime() - 29 * 86400000));
  else if (statPeriod === "90") from = dateStr(new Date(now.getTime() - 89 * 86400000));
  else if (statPeriod === "month") from = today.slice(0, 8) + "01";
  return from ? records.filter(r => (r.date || "") >= from) : records;
}
function countBy(list, fn) {
  const m = {};
  list.forEach(x => { const k = fn(x) || "未填写"; m[k] = (m[k] || 0) + 1; });
  return Object.keys(m).map(k => [k, m[k]]).sort((a, b) => b[1] - a[1]);
}
function barChart(id, pairs) {
  const box = $(id);
  box.innerHTML = "";
  if (!pairs.length) { box.appendChild(el("p", { class: "sub" }, "暂无数据")); return; }
  const max = Math.max.apply(null, pairs.map(p => p[1]));
  pairs.slice(0, 12).forEach(([lbl, n]) => box.appendChild(el("div", { class: "bar-row" }, [
    el("span", { class: "lbl", title: lbl }, lbl),
    el("div", { class: "bar" }, el("i", { style: "width:" + Math.round(n / max * 100) + "%" })),
    el("span", { class: "sub" }, String(n))
  ])));
}
function renderStats() {
  const list = periodRecords();
  const resolved = list.filter(isClosed);
  const durations = resolved.filter(r => r.resolvedAt && r.createdAt).map(r => Math.max(0, (new Date(r.resolvedAt) - new Date(r.createdAt)) / 86400000));
  const avg = durations.length ? durations.reduce((a, b) => a + b, 0) / durations.length : 0;
  const due = records.filter(isDueFollowUp).length;
  const cards = [
    ["总工单", list.length, ""],
    ["已解决率", list.length ? Math.round(resolved.length / list.length * 100) + "%" : "—", ""],
    ["平均处理时长", durations.length ? (avg < 1 ? Math.round(avg * 24) + " 小时" : avg.toFixed(1) + " 天") : "—", ""],
    ["已到期需跟进", due, due ? "warn" : ""]
  ];
  const box = $("statCards");
  box.innerHTML = "";
  cards.forEach(([lbl, v, cls]) => box.appendChild(el("div", { class: "stat-box " + cls }, [el("div", { class: "num" }, String(v)), el("div", { class: "lbl" }, lbl)])));
  barChart("statCategory", countBy(list, r => r.category));
  barChart("statStatus", countBy(list, r => r.status));
  barChart("statPlatform", countBy(list, r => r.platform));
  barChart("statAgent", countBy(list, r => r.agent));
  barChart("statMonth", countBy(list, r => (r.date || "").slice(0, 7)).sort((a, b) => a[0].localeCompare(b[0])));
  const km = {};
  list.forEach(r => (r.kbIds || []).forEach(id => { km[id] = (km[id] || 0) + 1; }));
  barChart("statKb", Object.keys(km).map(id => [(findArticle(id) || {}).title || id, km[id]]).sort((a, b) => b[1] - a[1]));
}

// ===================== 操作分发 =====================
const actions = {
  "logout": () => logout(),
  "new-record": () => openRecordModal(null),
  "close-rec": () => closeModal("recModal"),
  "save-record": () => saveRecord(),
  "add-log": () => addLogEntry(),
  "add-pending-image": () => $("pickImage").click(),
  "add-pending-file": () => $("pickFile").click(),
  "kb-search": () => renderKbPick($("r_kbSearch").value),
  "detail": id => { closeModal("kbViewModal"); openDetail(findRecord(id)); },
  "edit": id => openRecordModal(findRecord(id)),
  "close-detail": () => closeModal("detailModal"),
  "follow-save": id => addFollowUp(id),
  "export-csv": () => exportCsv(),
  "kb-new": () => openKbEditor(null),
  "kb-open": id => openArticle(findArticle(id)),
  "kb-edit": id => openKbEditor(findArticle(id)),
  "kb-del": id => deleteArticle(id),
  "kb-seed": () => seedKb(),
  "close-kb-view": () => closeModal("kbViewModal"),
  "close-kb": () => closeModal("kbModal"),
  "save-kb": () => saveKb(),
  "kb-upload-insert": () => kbPickImages(true),
  "kb-upload-img": () => kbPickImages(false),
  "kb-upload-file": () => kbPickFiles(),
  "kb-add-link": () => { kbDraft.links.push({ name: "", url: "" }); renderKbLinks(); },
  "kb-preview": () => { const b = $("k_previewBox"); b.innerHTML = mdToHtml($("k_content").value); b.hidden = !b.hidden; },
  "blob-upload": () => $("fileInput").click(),
  "blob-cleanup": () => blobCleanup(),
  "blob-del": id => blobDelete(id),
  "blob-rename": id => blobRename(id),
  "blob-copy": id => blobCopy(id),
  "backup": () => { $("backupModal").classList.add("active"); },
  "close-backup": () => closeModal("backupModal"),
  "export-pack": () => doExportPack(),
  "import-pack": () => doImportPack(),
  "check-update": () => checkAppUpdate(true),
  "dock-left": async () => { const st = await invoke("dock_to_side", { side: "left" }); dockSide = "left"; dockCollapsed = false; document.body.classList.remove("dock-collapsed"); },
  "dock-right": async () => { const st = await invoke("dock_to_side", { side: "right" }); dockSide = "right"; dockCollapsed = false; document.body.classList.remove("dock-collapsed"); },
  "toggle-top": async () => { const on = $("chkTop").checked; await invoke("set_window_always_on_top", { enabled: on }); await apiInvoke("set_always_on_top_pref", { enabled: on }); },
  "hide-tray": () => invoke("hide_to_tray")
};

// ===================== 初始化 =====================
function init() {
  fillDatalist("brandList", BRANDS);
  fillDatalist("kbCatList", KB_CATEGORIES);
  $("agentName").value = agent;
  $("agentName").addEventListener("change", e => {
    agent = e.target.value.trim();
    localStorage.setItem("snow_agent", agent);
    if (token) apiInvoke("set_agent", { agent }).catch(()=>{});
    fillDatalist("agentList", union([agent], records.map(r => r.agent).filter(Boolean)));
  });

  $("loginBtn").addEventListener("click", doLogin);
  $("passInp").addEventListener("keydown", e => { if (e.key === "Enter") doLogin(); });
  $("userInp").addEventListener("keydown", e => { if (e.key === "Enter") $("passInp").focus(); });

  document.querySelectorAll(".tab").forEach(t => t.addEventListener("click", () => switchTab(t.dataset.tab)));

  // 记录筛选
  $("kw").addEventListener("input", debounce(async e => {
    recFilter.kw = e.target.value;
    try {
      records = await apiInvoke("list_records", { kw: recFilter.kw.trim() || null });
      renderRecords();
    } catch (err) { console.warn(err); }
  }, 280));
  [["fStatus", "status"], ["fCategory", "category"], ["fPlatform", "platform"], ["fUrgency", "urgency"], ["fFrom", "from"], ["fTo", "to"]].forEach(([id, key]) => {
    $(id).addEventListener("change", e => { recFilter[key] = e.target.value; renderRecords(); });
  });
  $("fFollow").addEventListener("change", e => { recFilter.follow = e.target.checked; renderRecords(); });
  $("kbKw").addEventListener("input", debounce(e => { kbFilter.kw = e.target.value; renderKb(); }, 200));
  $("kbCategory").addEventListener("change", e => { kbFilter.category = e.target.value; renderKb(); });
  $("fileKw").addEventListener("input", debounce(e => { fileFilter.kw = e.target.value; renderFiles(); }, 200));
  $("fileKind").addEventListener("change", e => { fileFilter.kind = e.target.value; renderFiles(); });
  $("fileUsage").addEventListener("change", e => { fileFilter.usage = e.target.value; renderFiles(); });
  $("statPeriod").addEventListener("change", e => { statPeriod = e.target.value; renderStats(); });

  // 记录表单：问题类型 / 标签变化时刷新推荐知识
  $("r_category").addEventListener("change", renderKbRecs);
  $("r_tags").addEventListener("change", renderKbRecs);
  $("r_kbSearch").addEventListener("keydown", e => { if (e.key === "Enter") { e.preventDefault(); renderKbPick(e.target.value); } });

  // 文件选择
  $("pickImage").addEventListener("change", e => { addPendingImages(e.target.files); e.target.value = ""; });
  $("pickFile").addEventListener("change", e => { addPendingFiles(e.target.files); e.target.value = ""; });
  $("fileInput").addEventListener("change", e => { uploadToLibrary(e.target.files); e.target.value = ""; });

  // 拖拽上传
  [["recImgDrop", addPendingImages], ["recFileDrop", addPendingFiles], ["fileDrop", uploadToLibrary]].forEach(([id, fn]) => {
    const z = $(id);
    z.addEventListener("dragover", e => { e.preventDefault(); z.classList.add("over"); });
    z.addEventListener("dragleave", () => z.classList.remove("over"));
    z.addEventListener("drop", e => { e.preventDefault(); z.classList.remove("over"); fn(e.dataTransfer.files); });
  });
  document.addEventListener("dragover", e => e.preventDefault());
  document.addEventListener("drop", e => e.preventDefault());

  // 弹窗内 Ctrl+V 粘贴截图；富文本里的图片点击放大
  document.addEventListener("paste", onPaste);
  $("kbViewBody").addEventListener("click", e => { if (e.target.classList.contains("md-img")) zoomImg(e.target.src); });
  $("k_previewBox").addEventListener("click", e => { if (e.target.classList.contains("md-img")) zoomImg(e.target.src); });
  $("lightbox").addEventListener("click", () => { $("lightbox").style.display = "none"; });
  document.addEventListener("keydown", e => { if (e.key === "Escape") $("lightbox").style.display = "none"; });

  // 按钮 / 操作分发
  document.addEventListener("click", e => {
    const b = e.target.closest("[data-act]");
    if (!b) return;
    const fn = actions[b.dataset.act];
    if (!fn) return;
    const p = fn(b.dataset.id, b, e);
    if (p && p.catch) p.catch(err => alert("操作失败：" + (err && err.message ? err.message : err)));
  });

  // 切回页面时刷新数据（同事可能已经改过）
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden && token && $("appMain").style.display !== "none") loadAll().catch(() => {});
  });

  document.addEventListener("mouseenter", () => expandIfCollapsed());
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
  })();
}
init();
})();
