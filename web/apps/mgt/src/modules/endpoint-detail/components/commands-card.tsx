import {
  MessageOutlined,
  ReloadOutlined,
  StopOutlined,
  VideoCameraOutlined
} from '@ant-design/icons';
import type { CommandListResponse, CommandResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { App, Button, Card, Empty, Space, Table, Tag, Tooltip, Typography } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { useVisibleInterval } from '@/hooks/use-visible-interval';
import { apiClient } from '@/requests';
import {
  commandMessageText,
  commandResultSummary,
  commandStatusColor,
  commandStatusLabel,
  commandTypeLabel
} from '@/utils/endpoints';

import { COMMAND_PAGE_SIZE } from '../model';
import { MessageCommandModal } from './message-command-modal';

interface CommandsCardProps {
  deviceId: string;
}

type QuickCommandType = 'start_recording' | 'stop_recording';

export function CommandsCard({ deviceId }: CommandsCardProps): ReactElement {
  const { message } = App.useApp();
  const [data, setData] = useState<CommandListResponse>();
  const [page, setPage] = useState(1);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [actionLoading, setActionLoading] = useState<QuickCommandType>();
  const [messageModalOpen, setMessageModalOpen] = useState(false);
  const seqRef = useRef(0);

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      const seq = ++seqRef.current;
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.endpoints.listEndpointCommands({
          id: deviceId,
          page,
          size: COMMAND_PAGE_SIZE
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
        setError(getApiErrorMessage(reason, '无法加载指令记录。'));
      } finally {
        if (seq === seqRef.current) {
          setLoading(false);
        }
      }
    },
    [deviceId, page]
  );

  useEffect(() => {
    void load();
  }, [load]);

  useVisibleInterval(() => {
    void load(false);
  }, 5_000);

  useErrorNotification({
    key: 'mgt-endpoint-commands-error',
    title: '指令记录加载失败',
    error,
    onRetry: () => void load()
  });

  const sendQuickCommand = async (commandType: QuickCommandType): Promise<void> => {
    setActionLoading(commandType);
    try {
      await apiClient.endpoints.createEndpointCommand({
        id: deviceId,
        createEndpointCommandRequest: { commandType, payload: {} }
      });
      message.success('指令已提交');
      if (page !== 1) {
        setPage(1);
      } else {
        await load(false);
      }
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '提交指令失败，请稍后重试。'));
    } finally {
      setActionLoading(undefined);
    }
  };

  const columns: TableProps<CommandResponse>['columns'] = [
    {
      title: '类型',
      dataIndex: 'commandType',
      width: 180,
      render: (value: string, record) => (
        <div>
          <div>{commandTypeLabel(value)}</div>
          {value === 'message' ? (
            <Typography.Text type="secondary" style={{ fontSize: 12 }}>
              {commandMessageText(record.payload)}
            </Typography.Text>
          ) : null}
        </div>
      )
    },
    {
      title: '状态',
      dataIndex: 'status',
      width: 110,
      render: (value: string) => (
        <Tag color={commandStatusColor(value)}>{commandStatusLabel(value)}</Tag>
      )
    },
    {
      title: '创建时间',
      dataIndex: 'createdAt',
      width: 170,
      render: (value: string) => formatDateTime(value)
    },
    {
      title: '下发时间',
      dataIndex: 'deliveredAt',
      width: 170,
      render: (value: string | null | undefined) => formatDateTime(value)
    },
    {
      title: '完成时间',
      dataIndex: 'completedAt',
      width: 170,
      render: (value: string | null | undefined) => formatDateTime(value)
    },
    {
      title: '结果摘要',
      key: 'result',
      width: 240,
      render: (_, record) => {
        const summary = commandResultSummary(record.result);
        if (summary === '—') {
          return '—';
        }
        return (
          <Tooltip title={summary}>
            <span
              style={{
                display: 'inline-block',
                maxWidth: 220,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
                verticalAlign: 'bottom'
              }}
            >
              {summary}
            </span>
          </Tooltip>
        );
      }
    }
  ];

  return (
    <Card
      title="远程协助与指令"
      extra={
        <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      }
    >
      <Space wrap style={{ marginBottom: 16 }}>
        <Button
          icon={<MessageOutlined />}
          disabled={Boolean(actionLoading)}
          onClick={() => setMessageModalOpen(true)}
        >
          发送消息
        </Button>
        <Button
          icon={<VideoCameraOutlined />}
          loading={actionLoading === 'start_recording'}
          disabled={Boolean(actionLoading)}
          onClick={() => void sendQuickCommand('start_recording')}
        >
          开始录像
        </Button>
        <Button
          icon={<StopOutlined />}
          loading={actionLoading === 'stop_recording'}
          disabled={Boolean(actionLoading)}
          onClick={() => void sendQuickCommand('stop_recording')}
        >
          停止录像
        </Button>
      </Space>
      <Table<CommandResponse>
        rowKey="id"
        size="small"
        loading={loading}
        dataSource={data?.items ?? []}
        columns={columns}
        scroll={{ x: 1040 }}
        locale={{
          emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="还没有下发过指令" />
        }}
        pagination={{
          current: page,
          pageSize: COMMAND_PAGE_SIZE,
          total: data?.total ?? 0,
          showSizeChanger: false,
          showTotal: (value) => `共 ${value} 条指令`,
          onChange: setPage
        }}
      />
      {messageModalOpen ? (
        <MessageCommandModal
          open
          deviceId={deviceId}
          onCancel={() => setMessageModalOpen(false)}
          onCreated={() => {
            setMessageModalOpen(false);
            if (page !== 1) {
              setPage(1);
            } else {
              void load(false);
            }
          }}
        />
      ) : null}
    </Card>
  );
}
