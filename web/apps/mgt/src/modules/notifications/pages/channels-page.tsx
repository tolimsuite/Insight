import { ReloadOutlined } from '@ant-design/icons';
import { PageContainer } from '@insight/site-ui';
import { Button } from 'antd';
import type { ReactElement } from 'react';

import { ChannelsPanel } from '../components/channels-panel';
import { NotificationStatsCards } from '../components/notification-stats-cards';
import { useNotificationStats } from '../hooks/use-notification-stats';

export default function NotificationChannelsPage(): ReactElement {
  const { stats, loading, reload } = useNotificationStats();

  return (
    <PageContainer
      title="通知渠道"
      subTitle="管理通知渠道、发送配置与订阅过滤"
      extra={
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void reload()}>
          刷新统计
        </Button>
      }
    >
      <NotificationStatsCards stats={stats} />
      <div style={{ marginTop: 16 }}>
        <ChannelsPanel onStatsChanged={() => void reload(false)} />
      </div>
    </PageContainer>
  );
}
