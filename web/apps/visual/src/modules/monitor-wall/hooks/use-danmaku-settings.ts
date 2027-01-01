import { useSyncExternalStore } from 'react';

import { DEFAULT_DANMAKU_SETTINGS, normalizeDanmakuSettings } from '../model';
import type { DanmakuSettings } from '../model';

export const DANMAKU_SETTINGS_STORAGE_KEY = 'insight.visual.danmaku-settings.v1';

let currentSettings: DanmakuSettings = DEFAULT_DANMAKU_SETTINGS;
let loaded = false;
let storageListenerAttached = false;
const listeners = new Set<() => void>();

function readStoredSettings(): DanmakuSettings {
  if (typeof window === 'undefined') {
    return DEFAULT_DANMAKU_SETTINGS;
  }
  try {
    const raw = window.localStorage.getItem(DANMAKU_SETTINGS_STORAGE_KEY);
    if (!raw) {
      return DEFAULT_DANMAKU_SETTINGS;
    }
    return normalizeDanmakuSettings(JSON.parse(raw) as unknown);
  } catch {
    return DEFAULT_DANMAKU_SETTINGS;
  }
}

function emit(): void {
  for (const listener of listeners) {
    listener();
  }
}

function ensureLoaded(): void {
  if (loaded) {
    return;
  }
  loaded = true;
  currentSettings = readStoredSettings();
  if (typeof window !== 'undefined' && !storageListenerAttached) {
    storageListenerAttached = true;
    window.addEventListener('storage', (event) => {
      if (event.key !== DANMAKU_SETTINGS_STORAGE_KEY) {
        return;
      }
      try {
        currentSettings = event.newValue
          ? normalizeDanmakuSettings(JSON.parse(event.newValue) as unknown)
          : DEFAULT_DANMAKU_SETTINGS;
      } catch {
        currentSettings = DEFAULT_DANMAKU_SETTINGS;
      }
      emit();
    });
  }
}

export function getDanmakuSettings(): DanmakuSettings {
  ensureLoaded();
  return currentSettings;
}

export function setDanmakuSettings(
  update: Partial<DanmakuSettings> | ((previous: DanmakuSettings) => DanmakuSettings)
): void {
  ensureLoaded();
  const next = normalizeDanmakuSettings(
    typeof update === 'function' ? update(currentSettings) : { ...currentSettings, ...update }
  );
  currentSettings = next;
  if (typeof window !== 'undefined') {
    try {
      window.localStorage.setItem(DANMAKU_SETTINGS_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // Storage may be unavailable in private browsing or a sandboxed iframe.
    }
  }
  emit();
}

export function resetDanmakuSettings(): void {
  setDanmakuSettings(DEFAULT_DANMAKU_SETTINGS);
}

function subscribe(listener: () => void): () => void {
  ensureLoaded();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function getServerSnapshot(): DanmakuSettings {
  return DEFAULT_DANMAKU_SETTINGS;
}

export function useDanmakuSettings(): DanmakuSettings {
  return useSyncExternalStore(subscribe, getDanmakuSettings, getServerSnapshot);
}
