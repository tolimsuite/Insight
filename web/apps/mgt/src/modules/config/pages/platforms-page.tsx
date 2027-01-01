import { ReloadOutlined } from '@ant-design/icons';
import type { PlatformConfigResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage, isApiErrorCode } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { PLATFORM_OPTIONS } from '@/utils/platforms';
import { Button, Card, Col, Empty, Row, Skeleton, Space, Tag, Typography } from 'antd';
import { Link } from '@umijs/max';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { ConfigBreadcrumb } from '../components/config-breadcrumb';
import { ConfigSummaryTags } from '../components/config-summary-tags';
import { PlatformBadge } from '../components/platform-badge';
import { useConfigFormOptions } from '../hooks/use-config-form-options';

interface PlatformStatus {
  platform: string;
  config?: PlatformConfigResponse;
  error?: string;
}

export default function ConfigPlatformsPage(): ReactElement {
  const [items, setItems] = useState<PlatformStatus[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const options = useConfigFormOptions();

  const load = useCallback(async (showSpinner = true): Promise<void> => {
    if (showSpinner) {
      setLoading(true);
    }
    const results = await Promise.allSettled(
      PLATFORM_OPTIONS.map((option) =>
        apiClient.configuration.getPlatformConfig({ platform: option.value })
      )
    );
    let firstError: string | undefined;
    const nextItems = PLATFORM_OPTIONS.map((option, index) => {
      const result = results[index];
      if (result.status === 'fulfilled') {
        return { platform: option.value, config: result.value.data };
      }
      if (isApiErrorCode(result.reason, 'PLATFORM_CONFIG_NOT_FOUND')) {
        return { platform: option.value };
      }
      if (!firstError) {
        firstError = getApiErrorMessage(result.reason, '无法加载部分平台配置覆盖。');
      }
      return { platform: option.value, error: '加载失败' };
    });
    setItems(nextItems);
    setError(firstError);
    setLoading(false);
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useErrorNotification({
    key: 'mgt-config-platforms-error',
    title: '平台覆盖列表加载失败',
    error,
    onRetry: () => void load()
  });
  useErrorNotification({
    key: 'mgt-config-platforms-options-error',
    title: '配置选项加载失败',
    error: options.error,
    onRetry: () => void options.reload(),
    type: 'warning'
  });

  const configuredCount = items.filter((item) => Boolean(item.config)).length;
  const lookup = {
    accounts: options.accounts,
    schedules: options.schedules,
    proxies: options.proxies
  };

  return (
    <PageContainer
      title="平台覆盖"
      subTitle="按平台覆盖全局配置；未配置的平台继承全局配置"
      extra={
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      }
    >
      <ConfigBreadcrumb items={[{ title: '平台覆盖' }]} />
      <Card>
        <Space
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            marginBottom: 16
          }}
        >
          <Typography.Text type="secondary">
            共 {PLATFORM_OPTIONS.length} 个平台，已配置覆盖 {configuredCount} 个
          </Typography.Text>
        </Space>
        {loading && items.length === 0 ? (
          <Row gutter={[16, 16]}>
            {PLATFORM_OPTIONS.slice(0, 8).map((option) => (
              <Col key={option.value} xs={24} sm={12} lg={8} xl={6}>
                <Card size="small">
                  <Skeleton active paragraph={{ rows: 2 }} />
                </Card>
              </Col>
            ))}
          </Row>
        ) : items.length === 0 ? (
          <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无平台信息" />
        ) : (
          <Row gutter={[16, 16]}>
            {items.map((item) => (
              <Col key={item.platform} xs={24} sm={12} lg={8} xl={6}>
                <Card
                  size="small"
                  style={{ height: '100%' }}
                  title={<PlatformBadge platform={item.platform} size={28} />}
                  extra={
                    item.error ? (
                      <Tag color="error">加载失败</Tag>
                    ) : item.config ? (
                      <Tag color="success">已配置</Tag>
                    ) : (
                      <Tag>未配置</Tag>
                    )
                  }
                  actions={[
                    <Link key="edit" to={`/config/platforms/${item.platform}`}>
                      {item.config ? '编辑覆盖' : '创建覆盖'}
                    </Link>
                  ]}
                >
                  <Space direction="vertical" size={8} style={{ width: '100%' }}>
                    {item.config ? (
                      <>
                        <ConfigSummaryTags
                          config={item.config.config}
                          lookup={lookup}
                          maxItems={4}
                        />
                        <Typography.Text type="secondary" style={{ fontSize: 12 }}>
                          更新于 {formatDateTime(item.config.updatedAt)}
                        </Typography.Text>
                      </>
                    ) : item.error ? (
                      <Typography.Text type="secondary">{item.error}</Typography.Text>
                    ) : (
                      <Typography.Text type="secondary">继承全局配置，未设置平台级覆盖。</Typography.Text>
                    )}
                  </Space>
                </Card>
              </Col>
            ))}
          </Row>
        )}
      </Card>
    </PageContainer>
  );
}
