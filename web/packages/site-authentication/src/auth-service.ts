import type { CurrentUserResponse, LogoutResponse } from '@insight/api-client';
import type { AxiosInstance } from 'axios';

import {
  DEFAULT_CURRENT_USER_URL,
  DEFAULT_LOGOUT_URL,
  loginUrl as defaultLoginUrl
} from './constants';
import { isAuthenticationFailure } from './session';
import type { Audience, AuthServiceLike } from './types';

export interface AuthServiceOptions {
  axios: AxiosInstance;
  loginUrl?: (audience: Audience) => string;
  logoutUrl?: string;
  currentUserUrl?: string;
}

export class AuthService implements AuthServiceLike {
  private readonly axios: AxiosInstance;
  private readonly loginUrlBuilder: (audience: Audience) => string;
  private readonly logoutUrl: string;
  private readonly currentUserUrl: string;

  constructor(options: AuthServiceOptions) {
    this.axios = options.axios;
    this.loginUrlBuilder = options.loginUrl ?? defaultLoginUrl;
    this.logoutUrl = options.logoutUrl ?? DEFAULT_LOGOUT_URL;
    this.currentUserUrl = options.currentUserUrl ?? DEFAULT_CURRENT_USER_URL;
  }

  async getCurrentUser(): Promise<CurrentUserResponse | undefined> {
    const response = await this.axios.get<CurrentUserResponse>(this.currentUserUrl);
    return response.data;
  }

  loginUrl(audience: Audience): string {
    return this.loginUrlBuilder(audience);
  }

  async logout(): Promise<string | undefined> {
    try {
      const response = await this.axios.post<LogoutResponse>(this.logoutUrl);
      return response.data.logoutUrl;
    } catch (reason) {
      if (!isAuthenticationFailure(reason)) {
        throw reason;
      }
      return undefined;
    }
  }
}

export function createAuthService(options: AuthServiceOptions): AuthService {
  return new AuthService(options);
}
