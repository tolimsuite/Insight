import { useAuth } from '@insight/site-authentication/react';
import { Button, Result, Spin } from 'antd';
import { history } from '@umijs/max';
import { useEffect, useSyncExternalStore } from 'react';
import type { ReactElement, ReactNode } from 'react';

import { LOGIN_AUDIENCE } from '@/constants';
import { isAuthCallbackPath, redirectToLogin, shouldStartBrainIdLogin } from '@/utils/login-flow';

export function RouteGuard({ children }: Readonly<{ children: ReactNode }>): ReactElement {
  const pathname = useSyncExternalStore(
    (onStoreChange) => history.listen(onStoreChange),
    () => history.location.pathname
  );
  const { currentUser, isAdmin, loading, loginUrl, logout, refresh, sessionError } = useAuth();

  const isCallback = isAuthCallbackPath(pathname);
  const shouldLogin = shouldStartBrainIdLogin({ isCallback, loading, sessionError, currentUser });
  useEffect(() => {
    if (!shouldLogin) {
      return;
    }
    redirectToLogin(loginUrl(LOGIN_AUDIENCE));
  }, [loginUrl, shouldLogin]);

  if (isCallback) {
    return <>{children}</>;
  }

  if (loading) {
    return (
      <div style={{ display: 'grid', minHeight: '100vh', placeItems: 'center' }}>
        <Spin size="large" />
      </div>
    );
  }

  if (sessionError) {
    return (
      <Result
        status="warning"
        title="暂时无法确认登录状态"
        subTitle="请检查网络连接后重试。"
        extra={
          <Button
            type="primary"
            onClick={() => {
              void refresh().catch(() => undefined);
            }}
          >
            重试
          </Button>
        }
      />
    );
  }

  if (!currentUser) {
    return (
      <div style={{ display: 'grid', minHeight: '100vh', placeItems: 'center' }}>
        <Spin size="large" />
      </div>
    );
  }

  if (!isAdmin) {
    return (
      <Result
        status="403"
        title="需要管理员权限"
        subTitle="当前 BrainID 账号没有 Insight 管理员角色，请换一个管理员账号登录。"
        extra={
          <Button
            onClick={() => {
              void logout().catch(() => undefined);
            }}
          >
            退出并切换账号
          </Button>
        }
      />
    );
  }

  return <>{children}</>;
}
