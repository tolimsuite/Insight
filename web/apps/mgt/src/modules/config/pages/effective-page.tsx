import { PageContainer } from '@insight/site-ui';
import type { ReactElement } from 'react';

import { ConfigBreadcrumb } from '../components/config-breadcrumb';
import { EffectiveConfigPanel } from '../components/effective-config-panel';

export default function ConfigEffectivePage(): ReactElement {
  return (
    <PageContainer
      title="生效配置预览"
      subTitle="按平台、房间或模板解析最终生效的配置"
    >
      <ConfigBreadcrumb items={[{ title: '生效配置预览' }]} />
      <EffectiveConfigPanel />
    </PageContainer>
  );
}
