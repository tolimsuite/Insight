import { LoginOutlined, RadarChartOutlined } from '@ant-design/icons';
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
        overflow: 'hidden',
        background: `radial-gradient(1000px 600px at 50% -20%, ${token.colorPrimaryBg}, transparent 70%), ${token.colorBgLayout}`
      }}
    >
      <section aria-labelledby="visual-login-title" style={{ width: 'min(740px, 100%)' }}>
        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 10, color: token.colorPrimary }}>
          <RadarChartOutlined aria-hidden />
          <Typography.Text style={{ color: token.colorPrimary, letterSpacing: '0.16em' }}>
            INSIGHT / LIVE MONITOR
          </Typography.Text>
        </div>
        <Typography.Title
          id="visual-login-title"
          level={1}
          style={{ margin: '20px 0 12px', fontSize: 'clamp(34px, 5vw, 58px)', lineHeight: 1.1 }}
        >
          看见每一场直播的现场。
        </Typography.Title>
        <Typography.Paragraph style={{ maxWidth: 560, fontSize: 18, color: token.colorTextSecondary }}>
          实时查看直播间的开播状态、观众数，以及主播是否仍在画面中。
        </Typography.Paragraph>
        <Button
          type="primary"
          size="large"
          icon={<LoginOutlined />}
          onClick={handleLogin}
          style={{ marginTop: 20, minWidth: 240 }}
        >
          登录后进入监控墙
        </Button>
        <Typography.Text type="secondary" style={{ display: 'block', marginTop: 16 }}>
          BrainID 统一身份认证 · 管理员会话
        </Typography.Text>
      </section>
    </main>
  );
}
