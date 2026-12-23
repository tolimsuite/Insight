import type { CurrentUserResponse } from '@insight/api-client';

import { useAuth } from './provider';

export function useCurrentUser(): CurrentUserResponse | undefined {
  return useAuth().currentUser;
}

export function useIsAuthenticated(): boolean {
  return useAuth().isAuthenticated;
}

export function useIsAdmin(): boolean {
  return useAuth().isAdmin;
}
