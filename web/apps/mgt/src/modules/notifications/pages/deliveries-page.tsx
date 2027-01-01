import { PageContainer } from '@insight/site-ui';
import type { ReactElement } from 'react';

import { DeliveriesPanel } from '../components/deliveries-panel';

export default function NotificationDeliveriesPage(): ReactElement {
  return (
    <PageContainer
      title="投递记录"
      subTitle="跟踪各通知渠道的投递状态与重试结果"
    >
      <DeliveriesPanel />
    </PageContainer>
  );
}
