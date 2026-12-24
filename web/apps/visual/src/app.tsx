import { installUnauthorizedHandler } from '@insight/site-authentication';
import { AuthProvider } from '@insight/site-authentication/react';
import { App as AntdApp, ConfigProvider, Result, theme } from 'antd';
import zhCN from 'antd/locale/zh_CN';
import { Component, useEffect } from 'react';
import type { ReactNode } from 'react';

import { RouteGuard } from '@/components/route-guard';
import { axiosInstance, authService } from '@/requests';
import { themeConfig } from '@/theme';
import '@/styles/global.css';

class ErrorBoundary extends Component<Readonly<{ children: ReactNode }>, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError(): { failed: boolean } {
    return { failed: true };
  }

  render(): ReactNode {
    if (this.state.failed) {
      return (
        <Result
          status="error"
          title="页面出错了"
          subTitle="请刷新页面重试；如果问题仍然存在，请稍后再试。"
        />
      );
    }
    return this.props.children;
  }
}

function ThemeDocument() {
  const { token } = theme.useToken();
  useEffect(() => {
    document.body.style.backgroundColor = token.colorBgLayout;
    document.body.style.color = token.colorText;
  }, [token]);
  return null;
}

function SessionWatcher() {
  useEffect(() => {
    let reloading = false;
    return installUnauthorizedHandler(axiosInstance, {
      onUnauthorized: () => {
        if (!reloading) {
          reloading = true;
          window.location.reload();
        }
      }
    });
  }, []);
  return null;
}

function redirectToBrainIdLogout(logoutUrl?: string): void {
  if (logoutUrl) {
    window.location.replace(logoutUrl);
  }
}

function AppShell({ children }: Readonly<{ children: ReactNode }>) {
  return (
    <ConfigProvider locale={zhCN} theme={themeConfig} button={{ autoInsertSpace: false }}>
      <AntdApp>
        <ThemeDocument />
        <AuthProvider service={authService} onLogout={redirectToBrainIdLogout}>
          <SessionWatcher />
          <ErrorBoundary>
            <RouteGuard>{children}</RouteGuard>
          </ErrorBoundary>
        </AuthProvider>
      </AntdApp>
    </ConfigProvider>
  );
}

export function rootContainer(container: ReactNode) {
  return <AppShell>{container}</AppShell>;
}
