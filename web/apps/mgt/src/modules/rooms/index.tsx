import { PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type { RoomListResponse, RoomResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@ant-design/pro-components';
import { Alert, App, Button, Card, Empty, Input, Table, Tag, Typography } from 'antd';
import type { TableProps } from 'antd';
import { Link } from '@umijs/max';
import { useCallback, useEffect, useMemo, useState } from 'react';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';
import { RoomFormModal } from './components/room-form-modal';
import type { RoomFormValues } from './components/room-form-modal';

function roomName(room: RoomResponse): string {
  return room.displayName?.trim() || room.platformRoomId;
}

export default function RoomsPage(): ReactElement {
  const { message, modal } = App.useApp();
  const [data, setData] = useState<RoomListResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [query, setQuery] = useState('');
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<RoomResponse>();

  const load = useCallback(async (): Promise<void> => {
    setLoading(true);
    try {
      const response = await apiClient.rooms.listRooms({ page, size });
      setData(response.data);
      setError(undefined);
    } catch (reason) {
      setError(getApiErrorMessage(reason, '无法加载直播间列表。'));
    } finally {
      setLoading(false);
    }
  }, [page, size]);

  useEffect(() => {
    void load();
  }, [load]);

  const rooms = useMemo(() => {
    const keyword = query.trim().toLowerCase();
    if (!data || !keyword) {
      return data?.items ?? [];
    }
    return data.items.filter((room) =>
      [room.displayName, room.platformRoomId].some((value) => value?.toLowerCase().includes(keyword))
    );
  }, [data, query]);

  const openCreate = (): void => {
    setEditing(undefined);
    setModalOpen(true);
  };

  const openEdit = (room: RoomResponse): void => {
    setEditing(room);
    setModalOpen(true);
  };

  const closeModal = (): void => {
    setModalOpen(false);
    setEditing(undefined);
  };

  const handleSubmit = async (values: RoomFormValues): Promise<void> => {
    const payload = {
      displayName: values.displayName?.trim() || null,
      roomUrl: values.roomUrl?.trim() || null,
      enabled: values.enabled,
      pollIntervalSecs: values.pollIntervalSecs
    };
    try {
      if (editing) {
        await apiClient.rooms.updateRoom({
          id: editing.id,
          updateRoomRequest: payload
        });
        message.success('直播间已更新');
      } else {
        await apiClient.rooms.createRoom({
          createRoomRequest: {
            ...payload,
            platform: values.platform,
            platformRoomId: values.platformRoomId.trim()
          }
        });
        message.success('直播间已创建');
      }
      setModalOpen(false);
      setEditing(undefined);
      if (!editing && page !== 1) {
        setPage(1);
      } else {
        await load();
      }
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存直播间失败，请稍后重试。'));
    }
  };

  const handleDelete = (room: RoomResponse): void => {
    modal.confirm({
      title: `删除直播间“${roomName(room)}”？`,
      content: '删除后将停止该直播间的监控与采集。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        try {
          await apiClient.rooms.deleteRoom({ id: room.id });
          message.success('直播间已删除');
          if (page > 1 && data?.items.length === 1) {
            setPage(page - 1);
          } else {
            await load();
          }
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除直播间失败，请稍后重试。'));
        }
      }
    });
  };

  const columns: TableProps<RoomResponse>['columns'] = [
    {
      title: '直播间',
      key: 'name',
      width: 260,
      render: (_, room) => (
        <div>
          <Link to={`/rooms/${room.id}`}>{roomName(room)}</Link>
          <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
            房间 {room.platformRoomId}
          </Typography.Text>
        </div>
      )
    },
    {
      title: '平台',
      dataIndex: 'platform',
      width: 90,
      render: (platform: string) => <Tag>{platform === 'douyin' ? '抖音' : platform}</Tag>
    },
    {
      title: '监控状态',
      dataIndex: 'enabled',
      width: 110,
      render: (enabled: boolean) =>
        enabled ? <Tag color="success">已开启</Tag> : <Tag>已停用</Tag>
    },
    {
      title: '轮询间隔',
      dataIndex: 'pollIntervalSecs',
      width: 110,
      render: (seconds: number) => `${seconds} 秒`
    },
    {
      title: '更新时间',
      dataIndex: 'updatedAt',
      width: 180,
      render: (value: string) => formatDateTime(value)
    },
    {
      title: '操作',
      key: 'actions',
      width: 140,
      render: (_, room) => (
        <span style={{ display: 'inline-flex', gap: 4 }}>
          <Button type="link" size="small" onClick={() => openEdit(room)}>
            编辑
          </Button>
          <Button type="link" size="small" danger onClick={() => handleDelete(room)}>
            删除
          </Button>
        </span>
      )
    }
  ];

  return (
    <PageContainer
      title="直播间"
      subTitle="管理需要监控的抖音直播间"
      extra={
        <Button type="primary" icon={<PlusOutlined />} onClick={openCreate}>
          新增直播间
        </Button>
      }
    >
      {error && (
        <Alert
          showIcon
          type="error"
          title="直播间列表加载失败"
          description={error}
          style={{ marginBottom: 16 }}
          action={
            <Button size="small" onClick={() => void load()}>
              重试
            </Button>
          }
        />
      )}
      <Card>
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            gap: 12,
            marginBottom: 16
          }}
        >
          <Input.Search
            allowClear
            placeholder="在当前页搜索直播间"
            style={{ width: 'min(320px, 100%)' }}
            onSearch={setQuery}
            onChange={(event) => {
              if (event.target.value === '') {
                setQuery('');
              }
            }}
          />
          <Button icon={<ReloadOutlined />} onClick={() => void load()}>
            刷新
          </Button>
        </div>
        <Table<RoomResponse>
          rowKey="id"
          loading={loading}
          columns={columns}
          dataSource={rooms}
          scroll={{ x: 980 }}
          locale={{
            emptyText: (
              <Empty
                image={Empty.PRESENTED_IMAGE_SIMPLE}
                description={query ? '当前页没有匹配的直播间' : '还没有直播间，先新增一个。'}
              />
            )
          }}
          pagination={{
            current: page,
            pageSize: size,
            total: data?.total ?? 0,
            showSizeChanger: true,
            showTotal: (total) => `共 ${total} 个直播间`,
            onChange: (nextPage, nextSize) => {
              if (nextSize !== size) {
                setSize(nextSize);
                setPage(1);
              } else {
                setPage(nextPage);
              }
            }
          }}
        />
      </Card>
      <RoomFormModal
        open={modalOpen}
        room={editing}
        onCancel={closeModal}
        onSubmit={handleSubmit}
      />
    </PageContainer>
  );
}
