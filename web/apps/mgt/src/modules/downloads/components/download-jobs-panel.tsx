import { ReloadOutlined } from '@ant-design/icons';
import type { DirectDownloadJobResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { hasMorePageTotal } from '@/utils/pagination';
import { App, Button, Card, Empty, Progress, Space, Table, Tag, Typography } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { useVisibleInterval } from '@/hooks/use-visible-interval';
import { apiClient } from '@/requests';

import {
  canCancelDownload,
  canRetryDownload,
  downloadJobUrl,
  downloadStatusTag,
  hasActiveDownloads,
  summarizeDownloadProgress
} from '../model';

interface DownloadJobsPanelProps {
  refreshKey: number;
}

export function DownloadJobsPanel({ refreshKey }: DownloadJobsPanelProps): ReactElement {
  const { message } = App.useApp();
  const [items, setItems] = useState<DirectDownloadJobResponse[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [busyId, setBusyId] = useState<string>();
  const [refreshNonce, setRefreshNonce] = useState(0);
  const lastRefreshKey = useRef(refreshKey);

  useEffect(() => {
    if (refreshKey !== lastRefreshKey.current) {
      lastRefreshKey.current = refreshKey;
      setPage(1);
      setRefreshNonce((value) => value + 1);
    }
  }, [refreshKey]);

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.engines.listDirectDownloads({ page, size });
        setItems(response.data.items);
        setHasMore(response.data.hasMore);
        setError(undefined);
      } catch (reason) {
        setError(getApiErrorMessage(reason, '无法加载下载任务。'));
      } finally {
        setLoading(false);
      }
    },
    [page, size]
  );

  useEffect(() => {
    void load();
  }, [load, refreshNonce]);

  useVisibleInterval(
    () => {
      void load(false);
    },
    3000,
    hasActiveDownloads(items)
  );

  useErrorNotification({
    key: 'mgt-downloads-jobs-error',
    title: '下载任务加载失败',
    error,
    onRetry: () => void load()
  });

  const handleCancel = async (job: DirectDownloadJobResponse): Promise<void> => {
    setBusyId(job.id);
    try {
      await apiClient.engines.cancelDirectDownload({ id: job.id });
      message.success('已请求取消下载任务');
      await load(false);
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '取消下载任务失败，请稍后重试。'));
    } finally {
      setBusyId(undefined);
    }
  };

  const handleRetry = async (job: DirectDownloadJobResponse): Promise<void> => {
    setBusyId(job.id);
    try {
      await apiClient.engines.retryDirectDownload({ id: job.id });
      message.success('任务已重新排队');
      await load(false);
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '重试下载任务失败，请稍后重试。'));
    } finally {
      setBusyId(undefined);
    }
  };

  const columns: TableProps<DirectDownloadJobResponse>['columns'] = [
    {
      title: '任务',
      key: 'url',
      width: 260,
      render: (_, job) => (
        <div>
          <Typography.Text ellipsis style={{ display: 'block', maxWidth: 250 }}>
            {downloadJobUrl(job.request) ?? job.id}
          </Typography.Text>
          <Typography.Text type="secondary" style={{ fontSize: 12 }}>
            {formatDateTime(job.createdAt)} · 尝试 {job.attempts} 次
          </Typography.Text>
        </div>
      )
    },
    {
      title: '状态',
      dataIndex: 'status',
      width: 100,
      render: (value: string) => {
        const tag = downloadStatusTag(value);
        return <Tag color={tag.color}>{tag.label}</Tag>;
      }
    },
    {
      title: '引擎',
      dataIndex: 'engine',
      width: 90,
      render: (value: string | null | undefined) => value || '—'
    },
    {
      title: '协议',
      dataIndex: 'resolvedProtocol',
      width: 90,
      render: (value: string | null | undefined) => value || '—'
    },
    {
      title: '进度',
      dataIndex: 'progress',
      width: 230,
      render: (value: DirectDownloadJobResponse['progress'], job) => {
        const summary = summarizeDownloadProgress(value);
        return (
          <div>
            <Progress
              percent={summary.percent === undefined ? 0 : Math.round(summary.percent)}
              size="small"
              status={job.status === 'failed' ? 'exception' : job.status === 'completed' ? 'success' : undefined}
            />
            <Typography.Text type="secondary" style={{ fontSize: 12 }}>
              {summary.text}
            </Typography.Text>
          </div>
        );
      }
    },
    {
      title: '输出',
      dataIndex: 'outputPath',
      width: 220,
      ellipsis: true,
      render: (value: string | null | undefined) => value || '—'
    },
    {
      title: '错误',
      key: 'error',
      width: 220,
      ellipsis: true,
      render: (_, job) =>
        job.error ? (
          <Typography.Text type="danger">
            {job.errorCode ? `${job.errorCode}: ` : ''}
            {job.error}
          </Typography.Text>
        ) : (
          '—'
        )
    },
    {
      title: '操作',
      key: 'actions',
      width: 120,
      fixed: 'right',
      render: (_, job) => (
        <Space size={4}>
          {canCancelDownload(job.status) ? (
            <Button
              type="link"
              size="small"
              danger
              loading={busyId === job.id}
              onClick={() => void handleCancel(job)}
            >
              取消
            </Button>
          ) : null}
          {canRetryDownload(job.status) ? (
            <Button
              type="link"
              size="small"
              loading={busyId === job.id}
              onClick={() => void handleRetry(job)}
            >
              重试
            </Button>
          ) : null}
        </Space>
      )
    }
  ];

  return (
    <Card
      title="下载任务"
      style={{ marginTop: 16 }}
      extra={
        <Space>
          {hasActiveDownloads(items) ? (
            <Typography.Text type="secondary">存在进行中的任务，每 3 秒自动刷新</Typography.Text>
          ) : null}
          <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
            刷新
          </Button>
        </Space>
      }
    >
      <Table<DirectDownloadJobResponse>
        rowKey="id"
        size="small"
        loading={loading}
        dataSource={items}
        columns={columns}
        scroll={{ x: 1500 }}
        locale={{
          emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无下载任务" />
        }}
        pagination={{
          current: page,
          pageSize: size,
          total: hasMorePageTotal(page, size, items.length, hasMore),
          showSizeChanger: true,
          onChange: (nextPage, nextSize) => {
            setPage(nextSize === size ? nextPage : 1);
            setSize(nextSize);
          }
        }}
      />
    </Card>
  );
}
