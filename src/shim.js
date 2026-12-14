// RMChat · shim chạy lúc documentStart. Việc của nó: hiện thực window.Notification
// (WKWebView không có), bắt thông điệp service worker kiểu Telegram, làm im tiếng
// báo tự phát của trang, giấu passkey, báo focus/visibility cho app.
// Nguyên tắc: chỉ quan sát và chuyển tiếp, không bấm trong trang, không sửa DOM,
// không đụng localStorage. Nội dung thông báo chỉ đi sang app qua kênh WKScriptMessage.
(() => {
  'use strict';
  const CFG = /*%CONFIG%*/{};

  // Host im lặng (trang đăng nhập Google): rút lui ngay.
  try {
    if (CFG.quietHosts) {
      const re = new RegExp(CFG.quietHosts);
      if (re.test(location.hostname)) return;
      const up = location.ancestorOrigins;
      for (let i = 0; up && i < up.length; i++) {
        let h = '';
        try { h = new URL(String(up[i])).hostname; } catch (e) {}
        if (h && re.test(h)) return;
      }
    }
  } catch (e) {}
  if (window.__rmchatShim) return;

  const isTop = window.top === window;
  // Kênh về app: handler "ipc" do wry đăng trên content controller, có ở mọi frame.
  // WKWebView/WebKitGTK: webkit.messageHandlers.ipc; WebView2 không có nó mà chỉ có
  // window.ipc (wry định nghĩa → chrome.webview.postMessage). Trước đây chỉ gọi
  // nhánh đầu nên trên Windows mọi tin nhắn rơi im trong catch.
  const post = m => { const s = JSON.stringify(m); try { const h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.ipc; if (h) h.postMessage(s); else window.ipc.postMessage(s); } catch (e) {} };
  const now = Date.now;
  let seq = 0;
  const nextId = () => now() + '-' + (++seq) + '-' + Math.floor(Math.random() * 1e6);
  const store = new Map();            // id -> { kind, n?, payload? }
  const remember = (id, entry) => { store.set(id, entry); if (store.size > 400) store.delete(store.keys().next().value); };
  const PERMISSION = 'granted';
  const textOf = v => {
    if (typeof v === 'string') return v;
    if (v === undefined || v === null) return '';
    // Một số trang (Messenger) truyền phần tử React: chữ nằm trong props.content[0].
    try { const c = v.props && v.props.content; if (Array.isArray(c) && typeof c[0] === 'string') return c[0]; } catch (e) {}
    try { return String(v); } catch (e) { return ''; }
  };
  const iconOf = u => {
    try {
      if (!u) return '';
      const s = String(u);
      if (/^data:image\//i.test(s)) return s.length <= 200000 ? s : '';
      const url = new URL(s, location.href);
      const ok = url.protocol === 'https:' || url.protocol === 'blob:' ||
        (url.protocol === 'http:' && location.protocol === 'http:');
      return ok && url.href.length <= 2048 ? url.href : '';
    } catch (e) { return ''; }
  };
  const describe = (title, opts, via) => ({
    type: 'notification', via,
    title: textOf(title).slice(0, 400),
    body: textOf(opts.body).slice(0, 1200),
    tag: opts.tag !== undefined && opts.tag !== null ? String(opts.tag).slice(0, 200) : '',
    icon: iconOf(opts.icon),
    silent: !!opts.silent,
    visibility: document.visibilityState,
    hasFocus: document.hasFocus(),
    top: isTop
  });

  // ---------- 1. window.Notification ----------
  const closed = new WeakSet();
  class RNotification extends EventTarget {
    constructor(title, options) {
      super();
      if (arguments.length < 1) throw new TypeError('Not enough arguments');
      const opts = (options && typeof options === 'object') ? options : {};
      this.title = textOf(title); this.body = textOf(opts.body);
      this.tag = opts.tag !== undefined && opts.tag !== null ? String(opts.tag) : '';
      this.icon = opts.icon || ''; this.image = opts.image || ''; this.badge = opts.badge || '';
      this.data = opts.data === undefined ? null : opts.data;
      this.silent = !!opts.silent; this.requireInteraction = !!opts.requireInteraction;
      this.lang = opts.lang || ''; this.dir = opts.dir || 'auto'; this.timestamp = opts.timestamp || now();
      this.actions = []; this.vibrate = [];
      this.onclick = null; this.onclose = null; this.onshow = null; this.onerror = null;
      const id = nextId();
      Object.defineProperty(this, '__id', { value: id });
      remember(id, { kind: 'page', n: this });
      const m = describe(title, opts, 'page'); m.id = id; post(m);
      setTimeout(() => this.__fire('show'), 0);
    }
    __fire(type) {
      const ev = new Event(type);
      const h = this['on' + type];
      if (typeof h === 'function') { try { h.call(this, ev); } catch (e) {} }
      try { this.dispatchEvent(ev); } catch (e) {}
    }
    close() {
      if (closed.has(this)) return;
      closed.add(this);
      post({ type: 'close', id: this.__id });
      setTimeout(() => this.__fire('close'), 0);
    }
    static get permission() { return PERMISSION; }
    static get maxActions() { return 0; }
    static requestPermission(cb) {
      if (typeof cb === 'function') { try { cb(PERMISSION); } catch (e) {} }
      return Promise.resolve(PERMISSION);
    }
  }
  try {
    Object.defineProperty(window, 'Notification', { value: RNotification, writable: true, configurable: true });
  } catch (e) {}

  // permissions.query({name:'notifications'}) → granted.
  try {
    if (navigator.permissions && navigator.permissions.query) {
      const q = navigator.permissions.query.bind(navigator.permissions);
      navigator.permissions.query = d => {
        if (d && d.name === 'notifications') {
          const st = new EventTarget(); st.state = PERMISSION; st.name = 'notifications'; st.onchange = null;
          return Promise.resolve(st);
        }
        return q(d);
      };
    }
  } catch (e) {}

  // ---------- 2. Service worker ----------
  // a) registration.showNotification gọi từ trang: bắt tại chỗ.
  try {
    if (window.ServiceWorkerRegistration) {
      const p = ServiceWorkerRegistration.prototype;
      p.showNotification = function (title, options) {
        const opts = (options && typeof options === 'object') ? options : {};
        const id = nextId(); remember(id, { kind: 'sw-registration' });
        const m = describe(title, opts, 'sw-registration'); m.id = id; post(m);
        return Promise.resolve();
      };
      p.getNotifications = function () { return Promise.resolve([]); };
    }
  } catch (e) {}
  // b) Telegram Web A: trang gửi 'showMessageNotification' cho service worker của nó.
  const telegramChatOf = p => (p && p.chatId !== undefined && p.chatId !== null) ? String(p.chatId) : '';
  try {
    if (window.ServiceWorker && ServiceWorker.prototype.postMessage) {
      const pm = ServiceWorker.prototype.postMessage;
      ServiceWorker.prototype.postMessage = function (msg) {
        try {
          const type = msg && typeof msg === 'object' && typeof msg.type === 'string' ? msg.type : '';
          if (CFG.swMessage === 'telegram' && type === 'showMessageNotification' && msg.payload && typeof msg.payload === 'object') {
            const p = msg.payload, id = nextId();
            remember(id, { kind: 'sw-message', payload: Object.assign({}, p) });
            const m = describe(p.title !== undefined ? p.title : '',
              { body: p.body, icon: p.icon, silent: !!p.isSilent,
                tag: p.chatId !== undefined ? 'chat:' + p.chatId + (p.messageId !== undefined ? '#' + p.messageId : '') : undefined },
              'sw-message');
            m.id = id; post(m);
          }
        } catch (e) {}
        return pm.apply(this, arguments);
      };
    }
  } catch (e) {}
  // Bấm thông báo Telegram: phát lại 'openPushNotification' như service worker của nó sẽ làm.
  const telegramOpen = p => {
    const data = { type: 'openPushNotification', payload: {
      slot: p.slot, userHash: p.userHash, p: p.p, title: '', body: '', id: nextId(), clickedAt: now(),
      chatId: p.chatId, messageId: p.messageId, threadId: p.threadId, storyId: p.storyId,
      isStoryReaction: p.isStoryReaction, kind: p.kind, shouldReplaceHistory: p.shouldReplaceHistory } };
    navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data }));
    return 'dispatched';
  };

  // ---------- 3. Passkey ----------
  // WKWebView ngoài trình duyệt luôn từ chối WebAuthn; trang thấy có PublicKeyCredential thì
  // đứng xoay ở bước passkey. Giấu đi để trang đi sang mật khẩu/mã.
  try {
    delete window.PublicKeyCredential;
    if (window.PublicKeyCredential !== undefined) {
      Object.defineProperty(window, 'PublicKeyCredential', { value: undefined, configurable: true, writable: true });
    }
    const container = navigator.credentials && Object.getPrototypeOf(navigator.credentials);
    if (container) {
      for (const name of ['get', 'create']) {
        const original = container[name];
        if (typeof original !== 'function') continue;
        Object.defineProperty(container, name, { configurable: true, writable: true, value: function (options) {
          if (options && typeof options === 'object' && 'publicKey' in options) {
            return Promise.reject(new DOMException('Passkeys are not supported in this browser.', 'NotSupportedError'));
          }
          return original.apply(this, arguments);
        } });
      }
    }
  } catch (e) {}

  // ---------- 4. Âm báo ----------
  // Tiếng <audio> dài >= 1s làm WebKit đăng ký "Now Playing" → AirPods tự chuyển sang Mac,
  // nhạc trên iPhone dừng. Làm im tiếng tự phát của trang; tiếng do người dùng bấm nghe
  // (trong 5s sau cú bấm/phím), tiếng loa cuộc gọi (srcObject), tiếng lặp (loop) và khi
  // đang dùng mic/camera thì để nguyên.
  const clock = (() => { try { return performance.now.bind(performance); } catch (e) { return now; } })();
  let lastGesture = -Infinity, lastTyping = -Infinity, lastUserAudioEnd = -Infinity;
  const editable = t => { try { return !!(t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName))); } catch (e) { return false; } };
  try {
    const opts = { capture: true, passive: true };
    const mark = e => { if (e.isTrusted) lastGesture = clock(); };
    for (const type of ['pointerdown', 'mousedown', 'touchstart']) window.addEventListener(type, mark, opts);
    window.addEventListener('keydown', e => {
      if (!e.isTrusted) return;
      if (editable(e.target)) { lastTyping = clock(); return; }
      if (e.key === 'Enter' || e.key === ' ') lastGesture = clock();
    }, opts);
  } catch (e) {}
  const streams = [];
  const capturing = () => streams.some(r => { const s = r.deref(); return !!s && s.getTracks().some(t => t.readyState === 'live'); });
  try {
    const md = window.MediaDevices && MediaDevices.prototype;
    if (md) for (const name of ['getUserMedia', 'getDisplayMedia']) {
      const original = md[name];
      if (typeof original !== 'function') continue;
      md[name] = function () {
        const p = original.apply(this, arguments);
        try { p.then(s => { streams.push(new WeakRef(s)); if (streams.length > 16) streams.shift(); }, () => {}); } catch (e) {}
        return p;
      };
    }
  } catch (e) {}
  let lastSoundPost = 0;
  const sound = (kind, quieted) => {
    const t = now();
    if (t - lastSoundPost > 1000) {
      lastSoundPost = t;
      post({ type: 'sound', kind, quieted: !!quieted, typing: clock() - lastTyping <= 3000, visibility: document.visibilityState });
    }
  };
  const byUser = () => clock() - lastGesture <= 5000 || clock() - lastUserAudioEnd <= 3000;
  const hushes = (looping, live) => !looping && !live && !byUser() && !capturing();
  const hushed = new Map();
  const restore = el => {
    const h = hushed.get(el);
    if (!h) return;
    hushed.delete(el);
    for (const t of ['ended', 'pause']) el.removeEventListener(t, h.back);
    try { el.muted = h.was; } catch (e) {}
  };
  const hush = el => {
    if (!hushed.has(el)) {
      const back = () => { if (el.paused || el.ended) restore(el); };
      hushed.set(el, { was: el.muted, back });
      for (const t of ['ended', 'pause']) el.addEventListener(t, back);
    }
    el.muted = true;
  };
  const decided = new WeakMap(), userPlays = new WeakSet(), followed = new WeakSet();
  const judge = el => {
    decided.set(el, clock());
    if (byUser()) {
      userPlays.add(el);
      if (!followed.has(el)) { followed.add(el); el.addEventListener('ended', () => { if (userPlays.has(el)) lastUserAudioEnd = clock(); }); }
    } else userPlays.delete(el);
    if (hushes(!!el.loop, !!el.srcObject)) { hush(el); return true; }
    restore(el);
    return false;
  };
  try {
    const play = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function () {
      try { if (this instanceof HTMLAudioElement) sound('audio', judge(this)); } catch (e) {}
      return play.apply(this, arguments);
    };
    window.addEventListener('play', e => {
      try {
        const el = e.target;
        if (!(el instanceof HTMLAudioElement)) return;
        const at = decided.get(el);
        if (at !== undefined && clock() - at < 2000) return;
        if (judge(el)) sound('audio', true);
      } catch (err) {}
    }, true);
    if (window.AudioBufferSourceNode) {
      const start = AudioBufferSourceNode.prototype.start;
      AudioBufferSourceNode.prototype.start = function (when) {
        let quieted = false;
        try { quieted = hushes(!!this.loop, false); sound('webaudio', quieted); } catch (e) {}
        const result = start.apply(this, arguments);
        if (quieted) { try { this.stop(Math.max(Number(when) || 0, this.context.currentTime)); } catch (e) {} }
        return result;
      };
    }
  } catch (e) {}

  // ---------- 5. Kết nối, hiển thị ----------
  try {
    if (typeof window.WebSocket === 'function') {
      let announced = 0;
      window.WebSocket = new Proxy(window.WebSocket, { construct(t, a, nt) {
        const sock = Reflect.construct(t, a, nt);
        try {
          let h = '';
          try { h = a[0] ? new URL(String(a[0]), location.href).host : ''; } catch (e) {}
          if (h && announced < 12) { announced++; post({ type: 'ws-open', host: h, focus: document.hasFocus(), visibility: document.visibilityState }); }
          if (CFG.traceSockets && isTop && h) {
            let bytes = 0, msgs = 0, timer = 0;
            sock.addEventListener('message', e => {
              try { const sz = typeof e.data === 'string' ? e.data.length : (e.data && (e.data.byteLength || e.data.size)) || 0; if (sz >= 64) { bytes += sz; msgs++; } } catch (err) {}
              if (!timer && msgs > 0) timer = setTimeout(() => {
                timer = 0;
                post({ type: 'ws-burst', host: h, bytes, messages: msgs, visibility: document.visibilityState });
                bytes = 0; msgs = 0;
              }, 1500);
            });
          }
        } catch (e) {}
        return sock;
      } });
    }
  } catch (e) {}
  try { document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible') post({ type: 'visible', hasFocus: document.hasFocus() }); }); } catch (e) {}
  // Ô mật khẩu: báo cho app để quản lý Secure Input (bộ gõ tiếng Việt).
  try {
    document.addEventListener('focusin', e => {
      const t = e.target;
      if (t && (t.type === 'password' || /^INPUT$/.test(t.tagName) && /password/i.test(t.getAttribute('type') || ''))) {
        post({ type: 'password-focus' });
      }
    }, { capture: true, passive: true });
  } catch (e) {}
  try { window.addEventListener('beforeunload', () => post({ type: 'leaving' }), true); } catch (e) {}

  // ---------- 6. Dán ảnh từ clipboard hệ thống (Linux + macOS) ----------
  // WebKitGTK và WKWebView nhúng (khác Safari) đều KHÔNG đưa ảnh clipboard hệ
  // thống vào trang: sự kiện paste có clipboardData không chứa file nào (đo
  // thực tế: WebKitGTK 2.50 trả types=[] hoàn toàn; navigator.clipboard.read()
  // cũng bị chặn NotAllowedError). Thành ra không trang chat nào dán được ảnh
  // bằng Ctrl+V/⌘V. Cầu nối: paste không kèm ảnh và không có text thật →
  // nhờ app đọc ảnh qua clipboard hệ thống rồi gọi
  // __rmchatShim.pasteImage(base64) để phát lại sự kiện paste tự dựng có
  // File image/png (ClipboardEvent với clipboardData khởi tạo hoạt động;
  // isTrusted=false nhưng các trang chat không kiểm tra). Ở mọi frame để
  // hỗ trợ ô soạn thảo trong iframe (Gmail): khung chính sẽ chuyển tiếp.
  // Windows/WebView2 native dán ảnh tốt: CFG.clipboardBridge chỉ bật ở 2 nền
  // tảng trên nên toàn khối này là dead code trên Windows.
  const firePaste = b64 => {
    try {
      const ael = document.activeElement;
      // Ô soạn thảo nằm trong iframe con (Gmail lồng tới 2 cấp): chuyển tiếp
      // xuống khung đang giữ focus; shim ở khung đó nhận 'message' rồi lặp lại.
      if (ael && ael.tagName === 'IFRAME' && ael.contentWindow) {
        ael.contentWindow.postMessage({ __rmchatPaste: b64 }, '*');
        return 'forwarded';
      }
      const bin = atob(b64);
      const arr = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) arr[i] = bin.charCodeAt(i);
      const dt = new DataTransfer();
      dt.items.add(new File([arr], 'image.png', { type: 'image/png' }));
      const el = document.activeElement || document.body;
      el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
      return 'dispatched';
    } catch (e) { return 'error'; }
  };
  if (CFG.clipboardBridge) {
    document.addEventListener('paste', e => {
      try {
        const dt = e.clipboardData;
        if (!dt) return;
        if (dt.files && dt.files.length > 0) return; // engine đã kèm ảnh (nếu có)
        const types = dt.types ? Array.from(dt.types) : [];
        if (types.indexOf('text/plain') !== -1) return; // dán chữ thật → native
        // Không file, không text: clipboard chỉ có ảnh (chụp màn hình,
        // "Copy image" — có thể kèm text/html junk) hoặc trống → nhờ app
        // đọc ảnh hộ rồi phát lại paste tự dựng.
        e.preventDefault();
        post({ type: 'paste-clip-image' });
      } catch (err) {}
    }, true);
    // App trả ảnh vào khung chính (evaluate_script); chuyển tiếp sang khung
    // con đang giữ focus nếu ô soạn thảo nằm trong iframe.
    window.addEventListener('message', e => {
      const b64 = e && e.data && e.data.__rmchatPaste;
      if (typeof b64 === 'string' && b64) firePaste(b64);
    });
  }

  // ---------- 7. Cổng cho app gọi vào ----------
  Object.defineProperty(window, '__rmchatShim', { value: {
    click(id) {
      const e = store.get(id); if (!e) return 'gone';
      try { window.focus(); } catch (_) {}
      if (e.kind === 'page') { e.n.__fire('click'); return 'fired'; }
      if (e.kind === 'sw-message' && CFG.swMessage === 'telegram') { try { return telegramOpen(e.payload); } catch (_) { return 'error'; } }
      return 'no-handler';
    },
    arrived(id) { const e = store.get(id); return !!(e && e.kind === 'sw-message' && telegramChatOf(e.payload) && location.hash.replace(/^#/, '').split('_')[0] === telegramChatOf(e.payload)); },
    pasteImage(b64) {
      if (!b64) return 'no-image';
      try { return firePaste(b64); } catch (e) { return 'error'; }
    },
    reloadTo(id) {
      const e = store.get(id);
      const c = e && e.kind === 'sw-message' ? telegramChatOf(e.payload) : '';
      if (!/^-?[0-9]{1,20}$/.test(c)) return false;
      location.hash = '#' + c; location.reload(); return true;
    }
  }, configurable: true });
  post({ type: 'ready', top: isTop });
})();
