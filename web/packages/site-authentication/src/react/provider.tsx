import type { CurrentUserResponse } from '@insight/api-client';
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState
} from 'react';
import type { ReactNode } from 'react';

import { isAdminUser, isAuthenticationFailure, toSessionError } from '../session';
import type { Audience, AuthServiceLike } from '../types';

export interface AuthContextValue {
  currentUser: CurrentUserResponse | undefined;
  isAuthenticated: boolean;
  isAdmin: boolean;
  loading: boolean;
  sessionError: Error | undefined;
  loginUrl: (audience: Audience) => string;
  logout: () => Promise<void>;
  refresh: () => Promise<CurrentUserResponse | undefined>;
}

const AuthContext = createContext<AuthContextValue | null>(null);

export interface AuthProviderProps {
  children: ReactNode;
  service: AuthServiceLike;
  initialCurrentUser?: CurrentUserResponse;
  onLogout?: () => void | Promise<void>;
  onSessionExpired?: () => void;
  sessionCheckInterval?: number;
}

export const DEFAULT_SESSION_CHECK_INTERVAL = 25_000;

export function AuthProvider({
  children,
  service,
  initialCurrentUser,
  onLogout,
  onSessionExpired,
  sessionCheckInterval = DEFAULT_SESSION_CHECK_INTERVAL
}: AuthProviderProps) {
  const [currentUser, setCurrentUser] = useState<CurrentUserResponse | undefined>(initialCurrentUser);
  const [loading, setLoading] = useState(initialCurrentUser === undefined);
  const [sessionError, setSessionError] = useState<Error | undefined>();
  const onSessionExpiredRef = useRef(onSessionExpired);

  useEffect(() => {
    onSessionExpiredRef.current = onSessionExpired;
  }, [onSessionExpired]);

  const loadSession = useCallback(async (syncUser = true, notifyExpiry = false) => {
    try {
      const user = await service.getCurrentUser();
      if (syncUser || user === undefined) {
        setCurrentUser(user);
      }
      setSessionError(undefined);
      return user;
    } catch (reason) {
      if (isAuthenticationFailure(reason)) {
        setCurrentUser(undefined);
        setSessionError(undefined);
        if (notifyExpiry) {
          onSessionExpiredRef.current?.();
        }
        return undefined;
      }
      setSessionError(toSessionError(reason));
      throw reason;
    }
  }, [service]);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      return await loadSession();
    } finally {
      setLoading(false);
    }
  }, [loadSession]);

  useEffect(() => {
    if (initialCurrentUser !== undefined) {
      return;
    }
    void refresh().catch(() => undefined);
  }, [initialCurrentUser, refresh]);

  useEffect(() => {
    if (currentUser === undefined || sessionCheckInterval <= 0) {
      return;
    }
    const check = async (): Promise<void> => {
      if (typeof document !== 'undefined' && document.hidden) {
        return;
      }
      try {
        await loadSession(false, true);
      } catch {
        return;
      }
    };
    const timer = setInterval(() => void check(), sessionCheckInterval);
    return () => clearInterval(timer);
  }, [currentUser, loadSession, sessionCheckInterval]);

  const loginUrl = useCallback(
    (audience: Audience) => service.loginUrl(audience),
    [service]
  );

  const logout = useCallback(async () => {
    await service.logout();
    setCurrentUser(undefined);
    setSessionError(undefined);
    await onLogout?.();
  }, [onLogout, service]);

  const value = useMemo<AuthContextValue>(
    () => ({
      currentUser,
      isAuthenticated: currentUser !== undefined,
      isAdmin: isAdminUser(currentUser),
      loading,
      sessionError,
      loginUrl,
      logout,
      refresh
    }),
    [currentUser, loading, loginUrl, logout, refresh, sessionError]
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthContextValue {
  const value = useContext(AuthContext);
  if (value === null) {
    throw new Error('useAuth requires an AuthProvider');
  }
  return value;
}
