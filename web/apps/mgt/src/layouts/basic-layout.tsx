import { SiteLayout } from '@insight/site-ui';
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

  return (
    <SiteLayout
      title={APP_NAME}
      logoSrc={logoUrl}
      pathname={pathname}
      routes={menuData}
      transitionKey={pathname}
      onMenuHeaderClick={() => history.push('/dashboard')}
      userMenuRender={(compact) => <UserMenu compact={compact} />}
      menuItemRender={(item, dom) => <Link to={item.path || '/'}>{dom}</Link>}
    >
      <Outlet />
    </SiteLayout>
  );
}
