import { apiBasePath } from '@insight/api-client';
import { describe, expect, it } from 'vitest';

import {
  DEFAULT_CURRENT_USER_URL,
  DEFAULT_LOGIN_PATH,
  DEFAULT_LOGOUT_URL,
  loginUrl
} from '../src/constants';

describe('auth endpoint urls', () => {
  it('derives the current-user and logout urls from the versioned api path', () => {
    expect(DEFAULT_CURRENT_USER_URL).toBe(`${apiBasePath}/auth/me`);
    expect(DEFAULT_LOGOUT_URL).toBe(`${apiBasePath}/auth/logout`);
    expect(DEFAULT_LOGIN_PATH).toBe(`${apiBasePath}/auth/login`);
  });

  it('builds the login url for each audience', () => {
    expect(loginUrl('user')).toBe(`${apiBasePath}/auth/login/user`);
    expect(loginUrl('admin')).toBe(`${apiBasePath}/auth/login/admin`);
  });
});
