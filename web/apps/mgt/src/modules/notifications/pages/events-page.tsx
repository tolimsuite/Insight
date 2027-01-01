import { PageContainer } from '@insight/site-ui';
import type { ReactElement } from 'react';

import { EventsPanel } from '../components/events-panel';

export default function NotificationEventsPage(): ReactElement {
  return (
    <PageContainer
      title="事件日志"
      subTitle="查看通知事件及结构化事件数据"
    >
      <EventsPanel />
    </PageContainer>
  );
}
