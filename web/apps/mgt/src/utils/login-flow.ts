const RETURN_PATH_KEY = 'insight.login.returnTo';

export function rememberLoginReturnPath(): void {
  const path = `${window.location.pathname}${window.location.search}`;
  if (!path.startsWith('/auth/')) {
    window.sessionStorage.setItem(RETURN_PATH_KEY, path);
  }
}

export function takeLoginReturnPath(): string {
  const value = window.sessionStorage.getItem(RETURN_PATH_KEY);
  window.sessionStorage.removeItem(RETURN_PATH_KEY);
  if (!value || !value.startsWith('/') || value.startsWith('//') || value.startsWith('/auth/')) {
    return '/';
  }
  return value;
}
