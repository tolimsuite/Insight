import { apiBasePath } from '@insight/api-client';

import type { Audience } from './types';

export const DEFAULT_LOGIN_PATH = `${apiBasePath}/auth/login`;
export const DEFAULT_CURRENT_USER_URL = `${apiBasePath}/auth/me`;
export const DEFAULT_LOGOUT_URL = `${apiBasePath}/auth/logout`;

export function loginUrl(audience: Audience): string {
  return `${DEFAULT_LOGIN_PATH}/${encodeURIComponent(audience)}`;
}
