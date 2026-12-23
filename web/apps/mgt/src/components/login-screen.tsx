import { LoginOutlined, MonitorOutlined } from '@ant-design/icons';
import { useAuth } from '@insight/site-authentication/react';
import { Button, Typography, theme } from 'antd';
import type { ReactElement } from 'react';

import { LOGIN_AUDIENCE } from '@/constants';
import { rememberLoginReturnPath } from '@/utils/login-flow';

export function LoginScreen(): ReactElement {
  const { token } = theme.useToken();
  const { loginUrl } = useAuth();

  const handleLogin = (): void => {
    rememberLoginReturnPath();
    window.location.assign(loginUrl(LOGIN_AUDIENCE));
  };

  return (
    <main
      style={{
        display: 'grid',
        minHeight: '100vh',
        padding: 24,
        placeItems: 'center',
        background: `radial-gradient(900px 500px at 15% 0%, ${token.colorPrimaryBg}, transparent 60%), ${token.colorBgLayout}`
      }}
    >
      <section
        aria-labelledby="mgt-login-title"
        style={{
          width: 'min(460px, 100%)',
          padding: 36,
          border: `1px solid ${token.colorBorderSecondary}`,
          borderRadius: token.borderRadiusLG * 2,
          background: token.colorBgContainer,
          boxShadow: token.boxShadowSecondary
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
          <span
            aria-hidden
            style={{
              display: 'grid',
              width: 42,
              height: 42,
              placeItems: 'center',
              borderRadius: 12,
              background: token.colorPrimary,
              color: token.colorTextLightSolid,
              fontSize: 20
            }}
          >
            <MonitorOutlined />
          </span>
          <Typography.Text strong style={{ fontSize: 18 }}>
            Insight 管理后台
          </Typography.Text>
          <Typography.Text type="secondary" style={{ fontSize: 12, letterSpacing: '0.08em' }}>ADMIN CONSOLE</Typography.Text>
        </div>
        <Typography.Title id="mgt-login-title" level={2} style={{ margin: '28px 0 8px' }}>
          登录后开始管理直播监控
        </Typography.Title>
        <Typography.Paragraph type="secondary" style={{ marginBottom: 28 }}>
          使用 BrainID 统一身份认证的账号登录，进入房间管理、监测状态和事件运维页面。
        </Typography.Paragraph>
        <Button type="primary" size="large" block icon={<LoginOutlined />} onClick={handleLogin}>
          使用 BrainID 登录
        </Button>
        <Typography.Paragraph type="secondary" style={{ margin: '16px 0 0', fontSize: 12 }}>
          登录完成后会自动返回当前页面。
        </Typography.Paragraph>
      </section>
    </main>
  );
}
