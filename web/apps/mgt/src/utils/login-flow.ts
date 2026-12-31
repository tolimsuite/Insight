const RETURN_PATH_KEY = 'insight.login.returnTo';
const ADMIN_BASE_PATH = '/mgt/';

export function isAuthCallbackPath(pathname: string): boolean {
  return pathname.startsWith('/auth/callback/') || pathname.startsWith('/mgt/auth/callback/');
}

export function rememberLoginReturnPath(): void {
  const path = `${window.location.pathname}${window.location.search}`;
  if (!path.startsWith('/auth/') && !isAuthCallbackPath(path)) {
    window.sessionStorage.setItem(RETURN_PATH_KEY, path);
  }
}

interface LoginRedirectState {
  isCallback: boolean;
  loading: boolean;
  sessionError: unknown;
  currentUser: unknown;
}

export function shouldStartBrainIdLogin({
  isCallback,
  loading,
  sessionError,
  currentUser
}: LoginRedirectState): boolean {
  return !isCallback && !loading && !sessionError && !currentUser;
}

export function redirectToLogin(loginUrl: string): void {
  rememberLoginReturnPath();
  window.location.replace(loginUrl);
}

export function takeLoginReturnPath(): string {
  const value = window.sessionStorage.getItem(RETURN_PATH_KEY);
  window.sessionStorage.removeItem(RETURN_PATH_KEY);
  if (
    !value ||
    !value.startsWith('/') ||
    value.startsWith('//') ||
    value.startsWith('/auth/') ||
    isAuthCallbackPath(value)
  ) {
    return ADMIN_BASE_PATH;
  }
  return value;
}
