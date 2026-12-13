// Phím tắt Windows/Linux (macOS dùng menu AppKit với ⌘). Webview giữ focus bàn
// phím nên cửa sổ tao không thấy phím; bắt ở đây (capture, trước trang) rồi
// gửi tag menu sang Rust — cùng tag mà ipc::handle_menu hiểu.
(() => {
  if (window.__rmKeys) return;
  Object.defineProperty(window, '__rmKeys', { value: true });
  const post = m => { const s = JSON.stringify(m); try { const h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.ipc; if (h) h.postMessage(s); else window.ipc.postMessage(s); } catch (e) {} };
  const MAP = { r: 1, ',': 2, w: 3, '\\': 4, '=': 20, '+': 20, '-': 21, '0': 22, l: 30, q: 'quit' };
  window.addEventListener('keydown', e => {
    if (!e.ctrlKey || e.altKey || e.metaKey || e.repeat) return;
    const k = (e.key || '').toLowerCase();
    let tag = null;
    if (e.shiftKey) {
      if (k === 'i') tag = 25; // Ctrl+Shift+I: hộp thư báo
      else if (k === '+') tag = 20; // bàn phím cần Shift mới ra '+'
    } else if (k >= '1' && k <= '9') {
      tag = 10 + Number(k); // Ctrl+1…9 → tag 11…19
    } else if (k in MAP) {
      tag = MAP[k];
    }
    if (tag === null) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    post(tag === 'quit' ? { type: 'shortcut', quit: true } : { type: 'shortcut', tag });
  }, true);
})();
