import { PageContainer } from '@insight/site-ui';
import type { ReactElement } from 'react';

import { ConfigBreadcrumb } from '../components/config-breadcrumb';
import { SchedulesPanel } from '../components/schedules-panel';

export default function ConfigSchedulesPage(): ReactElement {
  return (
    <PageContainer
      title="录制时段"
      subTitle="管理每周窗口与 Cron 录制时段，供配置补丁绑定"
    >
      <ConfigBreadcrumb items={[{ title: '录制时段' }]} />
      <SchedulesPanel />
    </PageContainer>
  );
}
