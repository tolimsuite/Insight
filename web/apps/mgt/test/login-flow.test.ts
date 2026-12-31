import { afterEach, beforeEach, describe, expect, test } from 'bun:test';

import {
  isAuthCallbackPath,
  redirectToLogin,
  shouldStartBrainIdLogin,
  takeLoginReturnPath
} from '../src/utils/login-flow';

const originalWindow = Object.getOwnPropertyDescriptor(globalThis, 'window');
const redirects: string[] = [];
const storage = new Map<string, string>();
const fakeWindow = {
  location: {
    pathname: '/rooms/7',
    search: '?status=live',
    replace: (url: string): void => {
      redirects.push(url);
    }
  },
  sessionStorage: {
    setItem: (key: string, value: string): void => {
      storage.set(key, value);
    },
    getItem: (key: string): string | null => storage.get(key) ?? null,
    removeItem: (key: string): void => {
      storage.delete(key);
    }
  }
};

beforeEach(() => {
  redirects.length = 0;
  storage.clear();
  Object.defineProperty(globalThis, 'window', { configurable: true, writable: true, value: fakeWindow });
});

afterEach(() => {
  if (originalWindow) {
    Object.defineProperty(globalThis, 'window', originalWindow);
  } else {
    delete (globalThis as { window?: unknown }).window;
  }
});

describe('BrainID login redirect', () => {
  test('starts automatically only for an anonymous protected page', () => {
    const base = { isCallback: false, loading: false, sessionError: undefined, currentUser: undefined };
    expect(shouldStartBrainIdLogin(base)).toBe(true);
    expect(shouldStartBrainIdLogin({ ...base, loading: true })).toBe(false);
    expect(shouldStartBrainIdLogin({ ...base, sessionError: new Error('unavailable') })).toBe(false);
    expect(shouldStartBrainIdLogin({ ...base, currentUser: { subject: 'subject-1' } })).toBe(false);
    expect(shouldStartBrainIdLogin({ ...base, isCallback: true })).toBe(false);
  });

  test('remembers the current page and replaces the location', () => {
    const loginUrl = '/apis/insight.tolim.cn/v1/auth/login/admin';
    redirectToLogin(loginUrl);
    expect(redirects).toEqual([loginUrl]);
    expect(storage.get('insight.login.returnTo')).toBe('/rooms/7?status=live');
  });

  test('recognizes callback routes with and without the admin base path', () => {
    expect(isAuthCallbackPath('/auth/callback/admin')).toBe(true);
    expect(isAuthCallbackPath('/mgt/auth/callback/admin')).toBe(true);
    expect(isAuthCallbackPath('/mgt/dashboard')).toBe(false);
  });

  test('falls back to the admin base path when no return path was stored', () => {
    expect(takeLoginReturnPath()).toBe('/mgt/');
  });
});
