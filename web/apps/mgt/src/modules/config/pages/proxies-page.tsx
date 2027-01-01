import { PageContainer } from '@insight/site-ui';
import type { ReactElement } from 'react';

import { ConfigBreadcrumb } from '../components/config-breadcrumb';
import { ProxiesPanel } from '../components/proxies-panel';

export default function ConfigProxiesPage(): ReactElement {
  return (
    <PageContainer
      title="代理"
      subTitle="管理可供配置补丁与平台账号引用的已保存代理"
    >
      <ConfigBreadcrumb items={[{ title: '代理' }]} />
      <ProxiesPanel />
    </PageContainer>
  );
}
