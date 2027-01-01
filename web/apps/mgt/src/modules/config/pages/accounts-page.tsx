import { PageContainer } from '@insight/site-ui';
import type { ReactElement } from 'react';

import { ConfigBreadcrumb } from '../components/config-breadcrumb';
import { AccountsPanel } from '../components/accounts-panel';

export default function ConfigAccountsPage(): ReactElement {
  return (
    <PageContainer
      title="平台账号"
      subTitle="管理平台登录凭据、用途与账号池可用策略"
    >
      <ConfigBreadcrumb items={[{ title: '平台账号' }]} />
      <AccountsPanel />
    </PageContainer>
  );
}
