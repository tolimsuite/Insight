import type { CurrentUserResponse } from '@insight/api-client';

export type Audience = 'user' | 'admin';
export type UserType = 'user' | 'admin';
export type CurrentUser = CurrentUserResponse;

export interface AuthServiceLike {
  getCurrentUser(): Promise<CurrentUser | undefined>;
  loginUrl(audience: Audience): string;
  logout(): Promise<string | undefined>;
}
