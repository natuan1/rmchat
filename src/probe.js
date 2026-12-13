// RMChat · đầu dò unread. Chạy lúc documentStart, chỉ frame trên. Chỉ đọc: tiêu đề
// trang, một con số trên một phần tử, hình dạng danh sách hội thoại. Tên và dòng
// xem trước chỉ gửi khi người dùng bật readNames và recipe cho phép.
// Duy nhất một trường hợp được bấm vào trang: người dùng bấm thông báo mà trang
// không còn giữ đối tượng gốc, khi đó app gọi openThread để chọn đúng hàng.
(() => {
  'use strict';
  const CFG = /*%CONFIG%*/{};
  try { if (CFG.quietHosts && new RegExp(CFG.quietHosts).test(location.hostname)) return; } catch (e) {}
  if (window.__rmchatProbe || window.top !== window) return;

  // WKWebView/WebKitGTK: webkit.messageHandlers.ipc; WebView2 không có nó mà chỉ có
  // window.ipc (wry định nghĩa → chrome.webview.postMessage). Trước đây chỉ gọi
  // nhánh đầu nên trên Windows mọi tin nhắn rơi im trong catch.
  const post = m => { const s = JSON.stringify(m); try { const h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.ipc; if (h) h.postMessage(s); else window.ipc.postMessage(s); } catch (e) {} };
  let readNames = !!CFG.readNames;
  const fnv = s => { let h = 0x811c9dc5; for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 0x01000193); } return (h >>> 0).toString(36); };

  // ---------- 1. Tiêu đề và số (N) ----------
  let lastTitle = null, lastCount = null;
  const checkTitle = () => {
    const t = document.title || '';
    if (t !== lastTitle) { lastTitle = t; post({ type: 'title', text: t.slice(0, 200) }); }
    // "(3)", "(99+)", "(1.234)", "(1,234)".
    const m = t.match(/\((\d{1,3}(?:[.,]\d{3})+|\d+)\+?\)/);
    const c = m ? +m[1].replace(/[.,]/g, '') : 0;
    if (c !== lastCount) { lastCount = c; post({ type: 'title-count', count: c }); }
  };
  const watch = () => {
    try {
      new MutationObserver(checkTitle).observe(document, { subtree: true, childList: true, characterData: true });
    } catch (e) {}
    setInterval(checkTitle, 3000); checkTitle();
  };
  if (document.documentElement) watch(); else document.addEventListener('DOMContentLoaded', watch);

  // ---------- 2. Badge từ DOM ----------
  if (typeof CFG.badgeSelector === 'string' && CFG.badgeSelector) {
    const sel = CFG.badgeSelector;
    let lastBadge = null, home = null;
    const find = whole => {
      try {
        if (!whole && home && home.isConnected) { const inside = home.querySelector(sel); if (inside) return inside; }
        const el = document.querySelector(sel);
        home = null;
        return el;
      } catch (e) { return null; }
    };
    const readBadge = whole => {
      let c = 0;
      try {
        const el = find(whole);
        const n = el && el.textContent ? parseInt(el.textContent.replace(/[^0-9]/g, ''), 10) : 0;
        c = isFinite(n) ? n : 0;
      } catch (e) {}
      if (c !== lastBadge) { lastBadge = c; post({ type: 'badge', count: c }); }
    };
    const startBadge = () => {
      try {
        let lastRead = 0;
        new MutationObserver(() => { if (Date.now() - lastRead >= 300) { lastRead = Date.now(); readBadge(false); } })
          .observe(document, { subtree: true, childList: true, characterData: true });
      } catch (e) {}
      readBadge(true);
      setInterval(() => readBadge(true), 1000);
    };
    if (document.documentElement) startBadge(); else document.addEventListener('DOMContentLoaded', startBadge);
  }

  // ---------- 3. Danh sách hội thoại ----------
  // Mỗi hàng tóm thành: chưa đọc (chữ đậm) + mã băm của tên và dòng xem trước.
  // Hàng chưa đọc đổi mã băm → báo "vừa có tin", kèm đường dẫn nếu hàng là liên kết.
  const listStats = { scans: 0, emits: 0, armed: false };
  let domChanges = 0;
  const startList = spec => {
    const re = spec.pattern ? new RegExp(spec.pattern) : null;
    const settleMs = spec.settleMs || 15000;
    const throttleMs = spec.throttleMs || 3000;
    const intervalMs = spec.intervalMs || 700;
    const state = new Map();
    let firstRowsAt = 0, dirty = true, lastCount = null;

    const readRow = el => {
      const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
      const parts = []; let n, unread = false, boldAt = -1;
      while ((n = w.nextNode()) && parts.length < 14) {
        const t = n.nodeValue.replace(/\s+/g, ' ').trim();
        if (!t || !n.parentElement) continue;
        const cs = getComputedStyle(n.parentElement);
        const size = parseFloat(cs.fontSize) || 0;
        if (size <= 2) continue;                       // nhãn cho trình đọc màn hình
        if ((parseInt(cs.fontWeight, 10) || 400) >= 600 && size >= 11) { unread = true; if (boldAt < 0) boldAt = parts.length; }
        parts.push({ t, sep: /^[·•∙‧]$/.test(t) });
      }
      // Sau dấu ngăn cách đầu tiên là giờ gửi, tự đổi theo thời gian: bỏ khỏi mã băm.
      let end = parts.length;
      for (let i = 1; i < parts.length; i++) if (parts[i].sep) { end = i; break; }
      if (end === parts.length && parts.length >= 3 && parts[parts.length - 1].t.length <= 5) end = parts.length - 1;
      const body = parts.slice(0, end).filter(p => !p.sep);
      const name = body.length ? body[0].t : '';
      const preview = body.slice(1).map(p => p.t).join(' ');
      return { unread, boldAt, sig: fnv(name + '\u0001' + preview), name, preview };
    };
    let paths = new WeakMap(), pathBase = '';
    const linkRows = () => {
      const out = [];
      if (!re) return out;
      const base = location.href;
      if (base !== pathBase) { pathBase = base; paths = new WeakMap(); }
      for (const a of document.querySelectorAll('a[href]')) {
        const href = a.getAttribute('href');
        let known = paths.get(a);
        if (!known || known.href !== href) {
          let path = '';
          try { const u = new URL(href, base); if (u.origin === location.origin && re.test(u.pathname)) path = u.pathname; } catch (e) {}
          known = { href, path }; paths.set(a, known);
        }
        if (!known.path) continue;
        out.push({ key: known.path, el: a, path: known.path });
        if (out.length >= 40) break;
      }
      return out;
    };
    const avatarRows = () => {
      const scope = spec.scope ? document.querySelector(spec.scope) : document.body;
      const out = [], seen = new Set(), limit = innerWidth * 0.6;
      if (!scope) return out;
      for (const img of scope.querySelectorAll('img')) {
        const r = img.getBoundingClientRect();
        if (r.width < 28 || r.width > 72 || Math.abs(r.width - r.height) > 3 || r.left > limit) continue;
        let p = img.parentElement, row = null;
        while (p && p !== scope && p !== document.body) {
          const b = p.getBoundingClientRect();
          if (b.height > 110) break;
          if (b.width > 180 && b.height >= 48) row = p;
          p = p.parentElement;
        }
        if (!row || seen.has(row)) continue;
        seen.add(row);
        out.push({ el: row, path: '' });
        if (out.length >= 40) break;
      }
      return out;
    };
    const emit = (r, info, index, isNew) => {
      listStats.emits++;
      const m = { type: 'thread', key: String(r.key).slice(0, 200), index, isNew, visibility: document.visibilityState };
      if (readNames) { m.name = info.name.slice(0, 120); m.preview = info.preview.slice(0, 300); }
      post(m);
    };
    const scan = () => {
      dirty = false; listStats.scans++;
      const rows = spec.mode === 'avatar' ? avatarRows() : linkRows();
      const now = Date.now();
      if (rows.length && !firstRowsAt) firstRowsAt = now;
      const armed = !!firstRowsAt && now - firstRowsAt > settleMs;
      listStats.armed = armed;
      if (!rows.length) return;
      let counted = 0; const seen = new Set();
      rows.forEach((r, index) => {
        let info; try { info = readRow(r.el); } catch (e) { return; }
        if (!r.key) r.key = 'n:' + fnv(info.name);
        if (seen.has(r.key)) return;
        seen.add(r.key);
        let muted = false;
        if (spec.muteSelector) { try { muted = !!r.el.querySelector(spec.muteSelector); } catch (e) {} }
        if (info.unread && !muted) counted++;
        const prev = state.get(r.key);
        let emitted = prev ? prev.emitted : 0;
        if (armed && info.unread && !muted) {
          const fresh = prev ? ((prev.sig !== info.sig && !prev.recent.includes(info.sig)) || !prev.unread) : index < 3;
          if (fresh && now - emitted >= throttleMs) { emitted = now; emit(r, info, index, !prev); }
        }
        const recent = prev ? prev.recent : [];
        if (!recent.includes(info.sig)) { recent.push(info.sig); if (recent.length > 6) recent.shift(); }
        state.delete(r.key);
        state.set(r.key, { sig: info.sig, unread: info.unread, recent, t: now, emitted });
      });
      if (spec.countUnread && counted !== lastCount) { lastCount = counted; post({ type: 'list-count', count: counted }); }
      if (state.size > 400) for (const k of state.keys()) { if (state.size <= 250) break; if (!seen.has(k)) state.delete(k); }
    };
    let lastScan = 0, timer = 0;
    const due = () => dirty || (firstRowsAt && !listStats.armed);
    const arm = () => { if (timer || !due()) return; timer = setTimeout(tick, Math.max(0, intervalMs - (Date.now() - lastScan))); };
    const tick = () => { timer = 0; if (due() && Date.now() - lastScan >= intervalMs) { lastScan = Date.now(); try { scan(); } catch (e) {} } arm(); };
    const begin = () => {
      try {
        new MutationObserver(() => { dirty = true; domChanges++; if (Date.now() - lastScan >= intervalMs) { lastScan = Date.now(); try { scan(); } catch (e) {} } arm(); })
          .observe(document, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['class', 'style', 'aria-current'] });
      } catch (e) {}
      arm();
    };
    if (document.documentElement) begin(); else document.addEventListener('DOMContentLoaded', begin);
  };
  if (CFG.list && typeof CFG.list === 'object') startList(CFG.list);

  // ---------- 4. Nhịp hẹn giờ ----------
  // Nhịp đứng > 150 giây: trang vừa bị treo rồi chạy lại → số unread kế tiếp là số
  // có sẵn, không phải tin mới.
  let lastBeat = Date.now();
  setInterval(() => {
    const now = Date.now(), gap = now - lastBeat;
    lastBeat = now;
    if (gap > 150000) post({ type: 'resumed', gapMs: gap });
  }, 5000);
  try { window.addEventListener('beforeunload', () => post({ type: 'leaving' }), true); } catch (e) {}

  // ---------- 5. openThread: chọn đúng hàng khi bấm thông báo ----------
  const SKIP_ATTRS = new Set(['src', 'srcset', 'href', 'style', 'd', 'points', 'transform', 'value', 'title', 'alt', 'placeholder', 'aria-label']);
  const rectOf = el => { try { return el.getBoundingClientRect(); } catch (e) { return null; } };
  const inColumn = r => !!r && r.width > 0 && r.height > 0 && r.left < innerWidth * 0.3 && r.right <= innerWidth * 0.62;
  const rowLike = r => inColumn(r) && r.width >= 160 && r.height >= 36 && r.height <= 170;
  const rowOf = el => {
    let up = 0;
    for (let p = el; p && p !== document.body && up <= 10; p = p.parentElement, up++) { if (rowLike(rectOf(p))) return { row: p, up }; }
    return null;
  };
  const fold = t => String(t || '').normalize('NFC').toLowerCase().replace(/\s+/g, ' ').trim();
  const alnum = t => fold(t).replace(/[^\p{L}\p{N}]+/gu, '');
  const sameRow = (x, y) => {
    const p = rectOf(x), q = rectOf(y); if (!p || !q) return false;
    const overlap = Math.min(p.bottom, q.bottom) - Math.max(p.top, q.top);
    return overlap > Math.min(p.height, q.height) / 2;
  };
  let openMark = 0;
  const press = row => {
    try { row.scrollIntoView({ block: 'nearest' }); } catch (e) {}
    const r = rectOf(row), x = r.left + Math.min(r.width / 2, 120), y = r.top + r.height / 2;
    let target = document.elementFromPoint(x, y);
    if (!target || !row.contains(target)) target = row;
    const init = { bubbles: true, cancelable: true, composed: true, view: window, clientX: x, clientY: y, button: 0 };
    const pointer = (type, buttons) => { try { target.dispatchEvent(new PointerEvent(type, Object.assign({ pointerId: 1, pointerType: 'mouse', isPrimary: true, buttons }, init))); } catch (e) {} };
    const mouse = (type, buttons) => target.dispatchEvent(new MouseEvent(type, Object.assign({ buttons, detail: 1 }, init)));
    openMark = domChanges;
    pointer('pointerdown', 1); mouse('mousedown', 1); pointer('pointerup', 0); mouse('mouseup', 0); mouse('click', 0);
  };
  const openById = (id, name, out) => {
    const digits = id.replace(/^[a-z]/i, '');
    const strength = v => {
      if (v === id || v === digits) return 2;
      if (v.indexOf(digits) < 0) return 0;
      const parts = v.split(/[^A-Za-z0-9]+/);
      return parts.indexOf(id) >= 0 || parts.indexOf(digits) >= 0 ? 1 : 0;
    };
    const full = fold(name), cut = full.indexOf(': ') > 0 ? full.slice(full.indexOf(': ') + 2) : '';
    const wanted = [full, cut].filter(t => t.length >= 2);
    let best = null;
    for (const el of document.body.querySelectorAll('*')) {
      if (!el.hasAttributes()) continue;
      for (const attr of el.getAttributeNames()) {
        const v = el.getAttribute(attr);
        if (!v || v.length < 6 || v.length > 96 || SKIP_ATTRS.has(attr)) continue;
        const st = strength(v);
        if (!st) continue;
        out.matches++;
        const found = rowOf(el);
        if (!found) continue;
        const score = (found.up === 0 ? 100 : 0) + st * 10 - found.up;
        if (!best || score > best.score) best = { row: found.row, up: found.up, st, score };
      }
    }
    if (!best) return out.matches ? 'no-row' : 'no-list';
    const text = fold(best.row.textContent);
    const nameOK = wanted.some(t => text.indexOf(t) >= 0);
    if (!(nameOK || (best.up === 0 && best.st === 2))) return 'unsure';
    press(best.row);
    out.by = 'id';
    return 'clicked';
  };
  const openByName = (name, out) => {
    const folded = fold(name), colon = folded.indexOf(': ');
    const wanted = [alnum(folded), colon > 0 ? alnum(folded.slice(colon + 2)) : ''];
    const hits = [[], []];
    let rows = 0;
    for (const el of document.body.querySelectorAll('*')) {
      if (rows < 200 && rowLike(rectOf(el))) rows++;
      if (el.childElementCount > 8) continue;
      const t = el.textContent;
      if (!t || t.length > 300) continue;
      const a = alnum(t);
      if (a.length < 2) continue;
      const i = a === wanted[0] ? 0 : (a === wanted[1] ? 1 : -1);
      if (i < 0 || !inColumn(rectOf(el))) continue;
      hits[i].push(el);
    }
    out.rows = rows;
    for (let i = 0; i < 2; i++) {
      const deepest = hits[i].filter(el => !hits[i].some(other => other !== el && el.contains(other)));
      const found = [];
      for (const el of deepest) {
        const f = rowOf(el);
        if (f && !found.some(g => g.row === f.row || sameRow(g.row, f.row))) found.push(f);
      }
      if (!found.length) continue;
      out.nameHits = found.length;
      if (found.length > 1) return 'ambiguous';
      press(found[0].row);
      out.by = 'name';
      return 'clicked';
    }
    return rows >= 3 ? 'name-not-found' : 'no-list';
  };
  const openThread = (raw, name) => {
    const out = { result: 'unsupported', matches: 0 };
    let pattern = null;
    // listOpen nằm trong CFG.list (xem page_config), không ở gốc.
    const listOpen = CFG.list && CFG.list.listOpen;
    try { pattern = listOpen ? new RegExp(listOpen) : null; } catch (e) {}
    if (!pattern || typeof raw !== 'string' || !document.body) return JSON.stringify(out);
    // Khoá hàng là đường dẫn (/messages/t/123…); mã hội thoại là đoạn cuối.
    const id = raw.indexOf('/') >= 0 ? raw.split('/').filter(Boolean).pop() || '' : raw;
    if (!pattern.test(id)) return JSON.stringify(out);
    const first = openById(id, name, out);
    out.result = first;
    if (first !== 'clicked') {
      const second = openByName(name, out);
      if (second === 'clicked' || !(first === 'unsure' || first === 'no-row') || second === 'ambiguous') out.result = second;
    }
    return JSON.stringify(out);
  };

  // ---------- 6. Cổng cho app ----------
  Object.defineProperty(window, '__rmchatProbe', { value: {
    setReadNames(v) { readNames = !!v; return readNames; },
    openThread(id, name) { try { return openThread(id, name); } catch (e) { return JSON.stringify({ result: 'error' }); } },
    openSettled() { return Math.max(0, domChanges - openMark); },
    diag() { return JSON.stringify({ scans: listStats.scans, emits: listStats.emits, armed: listStats.armed, domChanges, readNames }); }
  }, configurable: true });
  post({ type: 'ready', top: true });
})();
