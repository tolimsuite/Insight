import { RadarChartOutlined } from '@ant-design/icons';
import { Layout, theme } from 'antd';
import { Link, Outlet } from '@umijs/max';
import type { ReactElement } from 'react';

import { UserMenu } from '@/components/user-menu';

export default function AppShell(): ReactElement {
  const { token } = theme.useToken();

  return (
    <Layout style={{ minHeight: '100vh', background: token.colorBgLayout }}>
      <Layout.Header
        style={{
          position: 'sticky',
          top: 0,
          zIndex: 20,
          height: 64,
          paddingInline: 'clamp(16px, 4vw, 40px)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          borderBottom: `1px solid ${token.colorBorderSecondary}`,
          background: token.colorBgContainer,
          lineHeight: 'normal'
        }}
      >
        <Link
          to="/"
          style={{ display: 'inline-flex', alignItems: 'center', gap: 10, color: token.colorText }}
        >
          <span
            aria-hidden
            style={{
              display: 'grid',
              width: 32,
              height: 32,
              placeItems: 'center',
              borderRadius: 9,
              background: token.colorPrimary,
              color: token.colorTextLightSolid,
              fontSize: 17
            }}
          >
            <RadarChartOutlined />
          </span>
          <span style={{ fontSize: 18, fontWeight: 600, letterSpacing: 0.2 }}>Insight</span>
          <span style={{ color: token.colorTextTertiary }}>直播监控</span>
        </Link>
        <UserMenu />
      </Layout.Header>
      <Layout.Content
        style={{
          width: '100%',
          maxWidth: 1500,
          margin: '0 auto',
          padding: '28px clamp(16px, 4vw, 40px) 56px'
        }}
      >
        <Outlet />
      </Layout.Content>
    </Layout>
  );
}
