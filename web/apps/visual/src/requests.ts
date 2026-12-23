import { apiBasePath, apiClient, axiosInstance } from '@insight/api-client';
import { createAuthService } from '@insight/site-authentication';

export { apiBasePath, apiClient, axiosInstance };

export const authService = createAuthService({
  axios: axiosInstance,
  loginUrl: (audience) => `${apiBasePath}/auth/login/${audience}`,
  logoutUrl: `${apiBasePath}/auth/logout`,
  currentUserUrl: `${apiBasePath}/auth/me`
});
