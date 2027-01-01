import { useEffect, useRef, useState } from 'react';

import { apiBasePath } from '@/requests';
import { parseDanmakuMessage } from '../model';
import type { DanmakuConnectionState, DanmakuEntry } from '../model';

const MAX_BUFFERED_MESSAGES = 200;
const MAX_PENDING_PER_FLUSH = 80;
const FLUSH_INTERVAL_MS = 80;
const RECONNECT_BASE_DELAY_MS = 1_000;
const RECONNECT_MAX_DELAY_MS = 10_000;

function buildDanmakuWebSocketUrl(roomId: string): string | undefined {
  if (typeof window === 'undefined') {
    return undefined;
  }
  try {
    const url = new URL(apiBasePath, window.location.origin);
    url.protocol = url.protocol === 'https:' ? 'wss:' : 'ws:';
    url.pathname = `${url.pathname.replace(/\/+$/, '')}/rooms/${encodeURIComponent(roomId)}/danmaku`;
    url.search = '';
    url.hash = '';
    return url.toString();
  } catch {
    return undefined;
  }
}

function reconnectDelay(attempts: number): number {
  const exponent = Math.max(0, Math.min(attempts, 4));
  return Math.min(RECONNECT_MAX_DELAY_MS, RECONNECT_BASE_DELAY_MS * 2 ** exponent);
}

export interface LiveDanmakuState {
  messages: DanmakuEntry[];
  connectionState: DanmakuConnectionState;
}

/** Subscribe to the admin WebSocket for one live room with bounded buffering and reconnect. */
export function useLiveDanmaku(roomId: string, enabled: boolean): LiveDanmakuState {
  const [messages, setMessages] = useState<DanmakuEntry[]>([]);
  const [connectionState, setConnectionState] = useState<DanmakuConnectionState>('closed');
  const roomIdRef = useRef(roomId);

  useEffect(() => {
    roomIdRef.current = roomId;
  }, [roomId]);

  useEffect(() => {
    setMessages([]);
    if (!enabled || !roomId) {
      setConnectionState('closed');
      return;
    }
    if (typeof window === 'undefined' || typeof WebSocket === 'undefined') {
      setConnectionState('closed');
      return;
    }
    const url = buildDanmakuWebSocketUrl(roomId);
    if (!url) {
      setConnectionState('closed');
      return;
    }

    let disposed = false;
    let socket: WebSocket | undefined;
    let reconnectTimer: number | undefined;
    let flushTimer: number | undefined;
    let attempts = 0;
    let pending: DanmakuEntry[] = [];

    const flushPending = (): void => {
      flushTimer = undefined;
      if (disposed || pending.length === 0) {
        return;
      }
      const batch = pending;
      pending = [];
      setMessages((previous) => [...previous, ...batch].slice(-MAX_BUFFERED_MESSAGES));
    };

    const queueMessage = (entry: DanmakuEntry): void => {
      if (entry.roomId && entry.roomId !== roomIdRef.current) {
        return;
      }
      pending.push(entry);
      if (pending.length > MAX_PENDING_PER_FLUSH) {
        pending = pending.slice(pending.length - MAX_PENDING_PER_FLUSH);
      }
      if (flushTimer === undefined) {
        flushTimer = window.setTimeout(flushPending, FLUSH_INTERVAL_MS);
      }
    };

    const handlePayload = (payload: unknown): void => {
      const entry = parseDanmakuMessage(payload);
      if (entry) {
        queueMessage(entry);
      }
    };

    const handleData = (data: unknown): void => {
      if (typeof data === 'string') {
        try {
          handlePayload(JSON.parse(data) as unknown);
        } catch {
          // Ignore malformed frames instead of breaking the stream.
        }
        return;
      }
      if (typeof Blob !== 'undefined' && data instanceof Blob) {
        void data
          .text()
          .then((text) => {
            if (!disposed) {
              handleData(text);
            }
          })
          .catch(() => {
            // Ignore undecodable binary frames.
          });
      }
    };

    const scheduleReconnect = (): void => {
      if (disposed || reconnectTimer !== undefined) {
        return;
      }
      const delay = reconnectDelay(attempts);
      attempts += 1;
      reconnectTimer = window.setTimeout(() => {
        reconnectTimer = undefined;
        if (!disposed) {
          connect();
        }
      }, delay);
    };

    const connect = (): void => {
      if (disposed) {
        return;
      }
      setConnectionState(attempts === 0 ? 'connecting' : 'reconnecting');
      let nextSocket: WebSocket;
      try {
        nextSocket = new WebSocket(url);
      } catch {
        scheduleReconnect();
        return;
      }
      socket = nextSocket;
      nextSocket.onopen = () => {
        if (disposed || socket !== nextSocket) {
          return;
        }
        attempts = 0;
        setConnectionState('open');
      };
      nextSocket.onmessage = (event) => {
        if (disposed || socket !== nextSocket) {
          return;
        }
        handleData(event.data);
      };
      nextSocket.onerror = () => {
        // The close event that follows owns reconnection scheduling.
      };
      nextSocket.onclose = () => {
        if (socket !== nextSocket) {
          return;
        }
        socket = undefined;
        if (disposed) {
          return;
        }
        setConnectionState('reconnecting');
        scheduleReconnect();
      };
    };

    connect();

    return () => {
      disposed = true;
      if (reconnectTimer !== undefined) {
        window.clearTimeout(reconnectTimer);
      }
      if (flushTimer !== undefined) {
        window.clearTimeout(flushTimer);
      }
      pending = [];
      if (socket) {
        const closing = socket;
        socket = undefined;
        closing.onopen = null;
        closing.onmessage = null;
        closing.onerror = null;
        closing.onclose = null;
        try {
          closing.close();
        } catch {
          // The socket may already be closed during route cleanup.
        }
      }
    };
  }, [enabled, roomId]);

  return { messages, connectionState };
}
