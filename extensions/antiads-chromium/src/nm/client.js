// DriveShift Anti-Ads — Native Messaging Client (B5-P1, Section 8 / 2.9).
// Talks to `com.driveshift.antiads` (driveshift-app.exe stdio host) via persistent Port
// with request-id correlation, auto-recovery after disconnect, and exact UTF-8 frame-size measurement.

export const NATIVE_HOST_NAME = "com.driveshift.antiads";
const TEXT_ENCODER = new TextEncoder();

let activePort = null;
let nextReqId = 1;
const pending = new Map();

function rejectAllPending(reason) {
  for (const [id, entry] of pending.entries()) {
    clearTimeout(entry.timer);
    pending.delete(id);
    entry.reject(new Error(reason));
  }
}

function ensurePort() {
  if (activePort) return activePort;
  if (!chrome.runtime || typeof chrome.runtime.connectNative !== "function") {
    throw new Error("chrome.runtime.connectNative unavailable (missing nativeMessaging permission)");
  }
  const port = chrome.runtime.connectNative(NATIVE_HOST_NAME);
  port.onMessage.addListener((msg) => {
    const id = msg && Object.prototype.hasOwnProperty.call(msg, "id") ? msg.id : null;
    if (id !== null && pending.has(id)) {
      const entry = pending.get(id);
      pending.delete(id);
      clearTimeout(entry.timer);
      const frameBytes = TEXT_ENCODER.encode(JSON.stringify(msg)).byteLength;
      entry.resolve({ msg, frameBytes });
    }
  });
  port.onDisconnect.addListener(() => {
    const err = chrome.runtime.lastError?.message || "Native host disconnected";
    if (activePort === port) {
      activePort = null;
    }
    rejectAllPending(err);
  });
  activePort = port;
  return port;
}

export function nmDisconnect() {
  if (activePort) {
    try {
      activePort.disconnect();
    } catch {}
    activePort = null;
  }
  rejectAllPending("Disconnected by client");
}

export function nmRequest(payload, timeoutMs = 15000) {
  return new Promise((resolve, reject) => {
    let port;
    try {
      port = ensurePort();
    } catch (err) {
      reject(err);
      return;
    }
    const id = nextReqId++;
    const wire = { v: 1, ...payload, id };
    const timer = setTimeout(() => {
      if (pending.has(id)) {
        pending.delete(id);
        reject(new Error(`Native host timeout after ${timeoutMs}ms (op=${payload?.op})`));
      }
    }, timeoutMs);
    pending.set(id, { resolve, reject, timer });
    try {
      port.postMessage(wire);
    } catch (err) {
      clearTimeout(timer);
      pending.delete(id);
      activePort = null;
      reject(err);
    }
  });
}

export async function nmPing(echo = undefined) {
  const payload = echo === undefined ? { op: "ping" } : { op: "ping", echo };
  const { msg, frameBytes } = await nmRequest(payload, 10000);
  return { ...msg, _frame_bytes: frameBytes };
}

export async function nmStatus() {
  const { msg, frameBytes } = await nmRequest({ op: "status" }, 10000);
  return { ...msg, _frame_bytes: frameBytes };
}

export async function nmHeartbeat(telemetry) {
  const { msg, frameBytes } = await nmRequest(
    { op: "extension.heartbeat", telemetry },
    8000
  );
  return { ...msg, _frame_bytes: frameBytes };
}

export async function nmMasterSet(enabled) {
  const { msg, frameBytes } = await nmRequest(
    { op: "master.set", enabled: Boolean(enabled) },
    20000
  );
  return { ...msg, _frame_bytes: frameBytes };
}

export async function nmLayerSet(layer, enabled) {
  const { msg, frameBytes } = await nmRequest(
    { op: "layer.set", layer: String(layer), enabled: Boolean(enabled) },
    20000
  );
  return { ...msg, _frame_bytes: frameBytes };
}

export async function nmInventoryPage(cursor = 0, pageSize = 200) {
  const { msg, frameBytes } = await nmRequest(
    { op: "inventory.get", cursor, page_size: pageSize },
    15000
  );
  return { ...msg, _frame_bytes: frameBytes };
}

/**
 * Walks ALL paginated `inventory.get` responses from cursor=0 until `next_cursor === null`.
 * Measures exact UTF-8 byte length of every frame to verify <= 1 MB (1,048,576 B) per reply.
 */
export async function nmInventoryAllPages(pageSize = 200) {
  let cursor = 0;
  let pages = 0;
  let totalItems = 0;
  let collectedItems = 0;
  let maxFrameBytes = 0;
  let maxFramePage = 0;
  let firstPageMeta = null;
  let lastPageMeta = null;
  let hostPid = null;

  while (cursor !== null && cursor !== undefined) {
    const res = await nmInventoryPage(cursor, pageSize);
    if (!res.ok) {
      return { ok: false, error: res.error || "INVENTORY_PAGE_FAILED", at_cursor: cursor };
    }
    const bytes = res._frame_bytes || 0;
    if (bytes > maxFrameBytes) {
      maxFrameBytes = bytes;
      maxFramePage = pages;
    }
    if (hostPid === null && res.host_pid) hostPid = res.host_pid;
    totalItems = res.total_items ?? totalItems;
    const count = Array.isArray(res.items) ? res.items.length : 0;
    collectedItems += count;
    const pageMeta = {
      page_index: pages,
      cursor: res.cursor,
      next_cursor: res.next_cursor,
      page_size: res.page_size,
      clamped: res.clamped,
      count,
      frame_bytes: bytes,
      first_item: count > 0 ? res.items[0] : null,
      last_item: count > 0 ? res.items[count - 1] : null,
    };
    if (pages === 0) {
      firstPageMeta = { ...pageMeta, summary: res.summary || null };
    }
    lastPageMeta = pageMeta;
    pages += 1;
    cursor = res.next_cursor;
    if (pages > 5000) {
      return { ok: false, error: "PAGINATION_LOOP_GUARD" };
    }
  }

  return {
    ok: true,
    host_pid: hostPid,
    total_items: totalItems,
    collected_items: collectedItems,
    page_count: pages,
    max_frame_bytes: maxFrameBytes,
    max_frame_page: maxFramePage,
    within_1mb_cap: maxFrameBytes <= 1048576,
    first_page: firstPageMeta,
    last_page: lastPageMeta,
  };
}
