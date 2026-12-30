import { ReloadOutlined } from '@ant-design/icons';
import type {
  EndpointEventListResponse,
  EndpointEventResponse
} from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { Button, Empty, Table, Tag, Tooltip, Typography } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';
import {
  eventDurationLabel,
  eventKindLabel,
  eventRemoteLabel,
  eventSeverityTag,
  eventSourceLabel
} from '@/utils/endpoints';

import { EVENT_PAGE_SIZE } from '../model';
import type { EventTabKind } from '../model';
import { EventDetails } from './event-details';

interface EventsTabProps {
  deviceId: string;
  kind: EventTabKind;
}

function EventContext({ event }: { event: EndpointEventResponse }): ReactElement {
  const items: { label: string; value: string }[] = [];
  const details = event.details as Record<string, unknown> | null | undefined;
  const sourceLabel = eventSourceLabel(details);
  if (sourceLabel) {
    items.push({ label: '来源', value: sourceLabel });
  }
  const durationLabel = eventDurationLabel(details);
  if (durationLabel) {
    items.push({ label: '停留时长', value: durationLabel });
  }
  const remoteLabel = eventRemoteLabel(details);
  if (remoteLabel) {
    items.push({ label: '远程地址', value: remoteLabel });
  }
  if (event.appName) {
    items.push({ label: '应用', value: event.appName });
  }
  if (event.windowTitle) {
    items.push({ label: '窗口', value: event.windowTitle });
  }
  if (event.processName) {
    items.push({
      label: '进程',
      value:
        event.pid !== null && event.pid !== undefined
          ? `${event.processName}（PID ${event.pid}）`
          : event.processName
    });
  }
  if (event.domain) {
    items.push({ label: '域名', value: event.domain });
  }
  if (event.url) {
    items.push({ label: '网址', value: event.url });
  }
  if (event.filePath) {
    items.push({ label: '文件', value: event.filePath });
  }
  if (items.length === 0) {
    return <>—</>;
  }
  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
      {items.map((item) => (
        <Typography.Text key={item.label} style={{ fontSize: 12, wordBreak: 'break-all' }}>
          <Typography.Text type="secondary">{item.label}：</Typography.Text>
          {item.value}
        </Typography.Text>
      ))}
    </div>
  );
}

export function EventsTab({ deviceId, kind }: EventsTabProps): ReactElement {
  const [data, setData] = useState<EndpointEventListResponse>();
  const [page, setPage] = useState(1);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const seqRef = useRef(0);

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      const seq = ++seqRef.current;
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.endpoints.listEndpointEvents({
          id: deviceId,
          kind,
          page,
          size: EVENT_PAGE_SIZE
        });
        if (seq !== seqRef.current) {
          return;
        }
        setData(response.data);
        setError(undefined);
      } catch (reason) {
        if (seq !== seqRef.current) {
          return;
        }
        setError(getApiErrorMessage(reason, `无法加载${eventKindLabel(kind)}事件。`));
      } finally {
        if (seq === seqRef.current) {
          setLoading(false);
        }
      }
    },
    [deviceId, kind, page]
  );

  useEffect(() => {
    void load();
  }, [load]);

  useErrorNotification({
    key: `mgt-endpoint-events-${kind}-error`,
    title: `${eventKindLabel(kind)}事件加载失败`,
    error,
    onRetry: () => void load()
  });

  const columns: TableProps<EndpointEventResponse>['columns'] = [
    {
      title: '时间',
      dataIndex: 'occurredAt',
      width: 180,
      render: (value: string) => formatDateTime(value)
    },
    {
      title: '严重级别',
      dataIndex: 'severity',
      width: 100,
      render: (value: string | null | undefined) => {
        const tag = eventSeverityTag(value);
        return <Tag color={tag.color}>{tag.label}</Tag>;
      }
    },
    {
      title: '摘要',
      dataIndex: 'summary',
      width: 280,
      ellipsis: { showTitle: false },
      render: (value: string) => (
        <Tooltip title={value}>
          <span>{value}</span>
        </Tooltip>
      )
    },
    {
      title: '上下文',
      key: 'context',
      width: 380,
      render: (_, event) => <EventContext event={event} />
    }
  ];

  return (
    <div>
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          flexWrap: 'wrap',
          gap: 12,
          marginBottom: 12
        }}
      >
        <Typography.Text type="secondary">
          按发生时间倒序显示，点击行首可查看事件详情
        </Typography.Text>
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      </div>
      <Table<EndpointEventResponse>
        rowKey="id"
        size="small"
        loading={loading}
        dataSource={data?.items ?? []}
        columns={columns}
        scroll={{ x: 980 }}
        locale={{
          emptyText: (
            <Empty
              image={Empty.PRESENTED_IMAGE_SIMPLE}
              description={`暂无${eventKindLabel(kind)}事件`}
            />
          )
        }}
        expandable={{
          expandedRowRender: (event) => <EventDetails details={event.details} />,
          rowExpandable: (event) =>
            Boolean(event.details) && Object.keys(event.details).length > 0
        }}
        pagination={{
          current: page,
          pageSize: EVENT_PAGE_SIZE,
          total: data?.total ?? 0,
          showSizeChanger: false,
          showTotal: (value) => `共 ${value} 条事件`,
          onChange: setPage
        }}
      />
    </div>
  );
}
