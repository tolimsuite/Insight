import { DesktopOutlined } from '@ant-design/icons';
import type { EndpointSummaryResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { Card, Col, Row, Statistic, Typography, theme } from 'antd';
import { Link } from '@umijs/max';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

export function EndpointSummaryCard(): ReactElement {
  const { token } = theme.useToken();
  const [summary, setSummary] = useState<EndpointSummaryResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const seqRef = useRef(0);

  const load = useCallback(async (showSpinner = true): Promise<void> => {
    const seq = ++seqRef.current;
    if (showSpinner) {
      setLoading(true);
    }
    try {
      const response = await apiClient.endpoints.getEndpointSummary();
      if (seq !== seqRef.current) {
        return;
      }
      setSummary(response.data);
      setError(undefined);
    } catch (reason) {
      if (seq !== seqRef.current) {
        return;
      }
      setError(getApiErrorMessage(reason, '无法加载终端汇总数据。'));
    } finally {
      if (seq === seqRef.current) {
        setLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    void load();
    const timer = window.setInterval(() => void load(false), 30_000);
    return () => window.clearInterval(timer);
  }, [load]);

  useErrorNotification({
    key: 'mgt-dashboard-endpoint-error',
    title: '终端汇总加载失败',
    error,
    onRetry: () => void load()
  });

  return (
    <Card
      title={
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
          <DesktopOutlined />
          终端与员工
        </span>
      }
      style={{ marginTop: 16 }}
      extra={<Link to="/endpoints">管理终端</Link>}
      loading={summary === undefined && loading}
    >
      <Row gutter={[16, 16]}>
        <Col xs={24} sm={8}>
          <Statistic title="终端总数" value={summary?.total ?? '—'} suffix="台" />
        </Col>
        <Col xs={24} sm={8}>
          <Statistic
            title="在线终端"
            value={summary?.online ?? '—'}
            suffix="台"
            styles={{
              content: { color: summary && summary.online > 0 ? token.colorSuccess : undefined }
            }}
          />
        </Col>
        <Col xs={24} sm={8}>
          <Statistic
            title="24 小时 DLP 告警"
            value={summary?.dlpAlertsLast24h ?? '—'}
            suffix="条"
            styles={{
              content: {
                color: summary && summary.dlpAlertsLast24h > 0 ? token.colorError : undefined
              }
            }}
          />
        </Col>
      </Row>
      {summary ? (
        <Typography.Text type="secondary" style={{ display: 'block', marginTop: 12 }}>
          离线终端 {summary.offline} 台 · 待下发指令 {summary.pendingCommands} 条
        </Typography.Text>
      ) : null}
    </Card>
  );
}
