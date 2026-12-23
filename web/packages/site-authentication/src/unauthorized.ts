import type { AxiosError, AxiosInstance } from 'axios';

export interface UnauthorizedHandlerOptions {
  onUnauthorized: (error: AxiosError) => void;
  onForbidden?: (error: AxiosError) => void;
  isIgnoredUrl?: (url: string | undefined) => boolean;
}

function defaultIsIgnoredUrl(url: string | undefined): boolean {
  if (!url) {
    return false;
  }
  return url.includes('/auth/');
}

export function installUnauthorizedHandler(
  axios: AxiosInstance,
  options: UnauthorizedHandlerOptions
): () => void {
  const isIgnoredUrl = options.isIgnoredUrl ?? defaultIsIgnoredUrl;
  const interceptorId = axios.interceptors.response.use(undefined, (error: AxiosError) => {
    if (isIgnoredUrl(error.config?.url)) {
      return Promise.reject(error);
    }
    if (error.response?.status === 401) {
      options.onUnauthorized(error);
    } else if (error.response?.status === 403) {
      options.onForbidden?.(error);
    }
    return Promise.reject(error);
  });
  return () => {
    axios.interceptors.response.eject(interceptorId);
  };
}
