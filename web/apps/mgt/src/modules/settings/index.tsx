import { PageContainer } from '@ant-design/pro-components';
import { ReloadOutlined } from '@ant-design/icons';
import { Button, Card, Empty, Skeleton } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';
import type { ObjectStorageSettingsResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { StorageSettingsForm } from './components/storage-settings-form';

export default function SettingsPage(): ReactElement {
  const [settings, setSettings] = useState<ObjectStorageSettingsResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();

  const load = useCallback(async (showSpinner = true): Promise<void> => {
    if (showSpinner) {
      setLoading(true);
    }
    try {
      const response = await apiClient.settings.getObjectStorageSettings();
      setSettings(response.data);
      setError(undefined);
    } catch (reason) {
      setError(getApiErrorMessage(reason, '无法加载对象存储设置。'));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  useErrorNotification({
    key: 'mgt-settings-error',
    title: '对象存储设置加载失败',
    error,
    onRetry: () => void load()
  });

  return (
    <PageContainer
      title="系统设置"
      subTitle="管理对象存储等运行配置"
      extra={
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      }
    >
      {settings ? (
        <StorageSettingsForm settings={settings} onSaved={setSettings} />
      ) : loading ? (
        <Card>
          <Skeleton active paragraph={{ rows: 6 }} />
        </Card>
      ) : (
        <Card>
          <Empty description="暂时无法显示设置，请稍后重试。" image={Empty.PRESENTED_IMAGE_SIMPLE} />
        </Card>
      )}
    </PageContainer>
  );
}
