import type { Audience } from '@insight/site-authentication';

// All current monitoring endpoints require an admin session; switch to 'user' when user-facing reads exist.
export const LOGIN_AUDIENCE: Audience = 'admin';
export const APP_NAME = 'Insight 直播监控';
