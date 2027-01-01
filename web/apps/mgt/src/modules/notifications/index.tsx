import { ReloadOutlined } from '@ant-design/icons';
import { PageContainer } from '@insight/site-ui';
import { Button, Tabs } from 'antd';
import type { ReactElement } from 'react';

import { ChannelsPanel } from './components/channels-panel';
import { DeliveriesPanel } from './components/deliveries-panel';
import { EventsPanel } from './components/events-panel';
import { NotificationStatsCards } from './components/notification-stats-cards';
import { useNotificationStats } from './hooks/use-notification-stats';

export default function NotificationsPage(): ReactElement {
  const { stats, loading, reload } = useNotificationStats();

  return (
    <PageContainer
      title="通知中心"
      subTitle="管理通知渠道、事件订阅与投递记录"
      extra={
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void reload()}>
          刷新统计
        </Button>
      }
    >
      <NotificationStatsCards stats={stats} />
      <Tabs
        defaultActiveKey="channels"
        style={{ marginTop: 8 }}
        items={[
          {
            key: 'channels',
            label: '渠道',
            children: <ChannelsPanel onStatsChanged={() => void reload(false)} />
          },
          { key: 'events', label: '事件日志', children: <EventsPanel /> },
          { key: 'deliveries', label: '投递记录', children: <DeliveriesPanel /> }
        ]}
      />
    </PageContainer>
  );
}
