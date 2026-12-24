// @vitest-environment node
import type { CurrentUserResponse, LogoutResponse } from '@insight/api-client';
import axios, { AxiosError, type AxiosAdapter, type InternalAxiosRequestConfig } from 'axios';
import { beforeEach, describe, expect, it } from 'vitest';

import { createAuthService } from '../src/auth-service';
import {
  DEFAULT_CURRENT_USER_URL,
  DEFAULT_LOGOUT_URL,
  loginUrl
} from '../src/constants';

const requests: InternalAxiosRequestConfig[] = [];
let currentUserResponse: CurrentUserResponse;
let logoutResponse: LogoutResponse;
let currentUserStatus: number;

const adapter: AxiosAdapter = async (config) => {
  requests.push(config);
  if (currentUserStatus >= 400) {
    const response = {
      data: null,
      status: currentUserStatus,
      statusText: String(currentUserStatus),
      headers: {},
      config
    };
    throw new AxiosError('request failed', String(currentUserStatus), config, null, response);
  }
  return {
    data: config.url?.endsWith('/auth/logout') ? logoutResponse : currentUserResponse,
    status: 200,
    statusText: 'OK',
    headers: {},
    config
  };
};

const axiosInstance = axios.create({ adapter });

beforeEach(() => {
  requests.length = 0;
  currentUserStatus = 200;
  currentUserResponse = { subject: 'subject-1', username: 'alice', userType: 'user' };
  logoutResponse = { logoutUrl: 'https://brainid.test/oauth2/logout?id_token_hint=test' };
});

describe('AuthService.getCurrentUser', () => {
  it('returns the identity from the current-user endpoint', async () => {
    const service = createAuthService({ axios: axiosInstance });

    await expect(service.getCurrentUser()).resolves.toEqual(currentUserResponse);
    expect(requests[0]?.url).toBe(DEFAULT_CURRENT_USER_URL);
    expect(requests[0]?.method).toBe('get');
  });

  it('propagates an unauthenticated response for the provider to handle', async () => {
    currentUserStatus = 401;
    const service = createAuthService({ axios: axiosInstance });

    await expect(service.getCurrentUser()).rejects.toMatchObject({
      response: { status: 401 }
    });
  });

  it('uses a configured current-user url', async () => {
    const service = createAuthService({
      axios: axiosInstance,
      currentUserUrl: '/custom/auth/me'
    });

    await service.getCurrentUser();

    expect(requests[0]?.url).toBe('/custom/auth/me');
  });
});

describe('AuthService login urls', () => {
  it('builds the default login urls for both audiences', () => {
    const service = createAuthService({ axios: axiosInstance });

    expect(service.loginUrl('user')).toBe(loginUrl('user'));
    expect(service.loginUrl('admin')).toBe(loginUrl('admin'));
  });

  it('supports a custom login-url builder', () => {
    const service = createAuthService({
      axios: axiosInstance,
      loginUrl: (audience) => `https://auth.example.test/start/${audience}`
    });

    expect(service.loginUrl('admin')).toBe('https://auth.example.test/start/admin');
  });
});

describe('AuthService.logout', () => {
  it('posts to the logout endpoint', async () => {
    const service = createAuthService({ axios: axiosInstance });

    await expect(service.logout()).resolves.toBe(logoutResponse.logoutUrl);
    expect(requests[0]?.url).toBe(DEFAULT_LOGOUT_URL);
    expect(requests[0]?.method).toBe('post');
  });

  it('treats an expired session as already logged out', async () => {
    currentUserStatus = 401;
    const service = createAuthService({ axios: axiosInstance });

    await expect(service.logout()).resolves.toBeUndefined();
  });

  it('rethrows non-authentication logout failures', async () => {
    currentUserStatus = 500;
    const service = createAuthService({ axios: axiosInstance });

    await expect(service.logout()).rejects.toMatchObject({ response: { status: 500 } });
  });
});
