import { ProLayout } from '@ant-design/pro-components';
import { Link, Outlet, history, useLocation } from '@umijs/max';
import { useMemo } from 'react';
import type { ReactElement } from 'react';

import logoUrl from '@/assets/insight-logo.svg';
import { APP_NAME } from '@/constants';
import { UserMenu } from '@/components/user-menu';
import { buildMenuData } from './menu';

export default function BasicLayout(): ReactElement {
  const { pathname } = useLocation();
  const menuData = useMemo(() => buildMenuData(), []);

  const logo = (
    <img
      src={logoUrl}
      alt=""
      aria-hidden
      draggable={false}
      style={{ display: 'block', width: 32, height: 32, objectFit: 'contain' }}
    />
  );

  return (
    <ProLayout
      layout="mix"
      navTheme="light"
      title={APP_NAME}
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
