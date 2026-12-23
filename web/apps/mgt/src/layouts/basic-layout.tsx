import { MonitorOutlined } from '@ant-design/icons';
import { ProLayout } from '@ant-design/pro-components';
import { Link, Outlet, history, useLocation } from '@umijs/max';
import { theme } from 'antd';
import { useMemo } from 'react';
import type { ReactElement } from 'react';

import { UserMenu } from '@/components/user-menu';
import { buildMenuData } from './menu';

export default function BasicLayout(): ReactElement {
  const { pathname } = useLocation();
  const { token } = theme.useToken();
  const menuData = useMemo(() => buildMenuData(), []);

  const logo = (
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
      <MonitorOutlined />
    </span>
  );

  return (
    <ProLayout
      layout="mix"
      navTheme="light"
      title="Insight 管理后台"
      logo={logo}
      fixSiderbar
      fixedHeader
      siderWidth={216}
      location={{ pathname }}
      route={{ routes: menuData }}
      menuItemRender={(item, dom) => <Link to={item.path || '/'}>{dom}</Link>}
      onMenuHeaderClick={() => history.push('/dashboard')}
      avatarProps={{ render: () => <UserMenu /> }}
    >
      <Outlet />
    </ProLayout>
  );
}
