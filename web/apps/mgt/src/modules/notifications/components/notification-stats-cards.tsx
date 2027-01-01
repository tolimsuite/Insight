import type { NotificationStatsResponse } from '@insight/api-client';
import { Card, Col, Row, Statistic, Typography, theme } from 'antd';
import type { ReactElement } from 'react';

interface NotificationStatsCardsProps {
  stats?: NotificationStatsResponse;
}

export function NotificationStatsCards({ stats }: NotificationStatsCardsProps): ReactElement {
  const { token } = theme.useToken();

  return (
    <>
      <Row gutter={[16, 16]}>
        <Col xs={24} sm={12} xl={6}>
          <Card>
            <Statistic title="已入队事件" value={stats?.queued ?? '—'} />
          </Card>
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <Card>
            <Statistic
              title="已成功投递"
              value={stats?.delivered ?? '—'}
              styles={{ content: { color: stats && stats.delivered > 0 ? token.colorSuccess : undefined } }}
            />
          </Card>
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <Card>
            <Statistic
              title="投递失败"
              value={stats?.failed ?? '—'}
              styles={{ content: { color: stats && stats.failed > 0 ? token.colorError : undefined } }}
            />
          </Card>
        </Col>
        <Col xs={24} sm={12} xl={6}>
          <Card>
            <Statistic
              title="丢弃（无匹配渠道/已丢弃）"
              value={stats?.dropped ?? '—'}
              styles={{ content: { color: stats && stats.dropped > 0 ? token.colorWarning : undefined } }}
            />
          </Card>
        </Col>
      </Row>
      {stats ? (
        <Typography.Paragraph type="secondary" style={{ marginTop: 12, marginBottom: 0 }}>
          统计包含测试通知与后台投递的累计计数。
        </Typography.Paragraph>
      ) : null}
    </>
  );
}
