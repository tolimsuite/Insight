import { ArrowLeftOutlined } from '@ant-design/icons';
import type { RoomResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App, Button, Card, Empty, Form, Skeleton, Space } from 'antd';
import { useNavigate, useParams } from '@umijs/max';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';
import { RoomForm } from '../components/room-form';
import { buildUpdateRoomRequest, roomFormValues } from '../model';
import type { RoomFormValues } from '../model';

export default function RoomEditPage(): ReactElement {
  const { message } = App.useApp();
  const navigate = useNavigate();
  const params = useParams<{ id?: string }>();
  const id = params.id ?? '';
  const [form] = Form.useForm<RoomFormValues>();
  const [room, setRoom] = useState<RoomResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [submitting, setSubmitting] = useState(false);
  const requestSeq = useRef(0);

  const load = useCallback(async (): Promise<void> => {
    if (!id) {
      setError('缺少直播间 ID。');
      setLoading(false);
      return;
    }
    const seq = ++requestSeq.current;
    setLoading(true);
    try {
      const response = await apiClient.rooms.getRoom({ id });
      if (seq !== requestSeq.current) {
        return;
      }
      setRoom(response.data);
      setError(undefined);
    } catch (reason) {
      if (seq !== requestSeq.current) {
        return;
      }
      setError(getApiErrorMessage(reason, '无法加载直播间信息。'));
    } finally {
      if (seq === requestSeq.current) {
        setLoading(false);
      }
    }
  }, [id]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (room) {
      form.setFieldsValue(roomFormValues(room));
    }
  }, [form, room]);

  useErrorNotification({
    key: 'mgt-room-edit-error',
    title: '直播间加载失败',
    error,
    onRetry: () => void load()
  });

  const handleFinish = async (values: RoomFormValues): Promise<void> => {
    if (!room) {
      return;
    }
    setSubmitting(true);
    try {
      await apiClient.rooms.updateRoom({
        id: room.id,
        updateRoomRequest: buildUpdateRoomRequest(values)
      });
      message.success('直播间已更新');
      navigate(`/rooms/${room.id}`);
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存直播间失败，请稍后重试。'));
    } finally {
      setSubmitting(false);
    }
  };

  if (loading && !room) {
    return (
      <PageContainer title="编辑直播间">
        <Card>
          <Skeleton active paragraph={{ rows: 6 }} />
        </Card>
      </PageContainer>
    );
  }

  if (!room) {
    return (
      <PageContainer title="编辑直播间">
        <Card>
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={error ?? '未找到这个直播间。'}
          >
            <Button type="primary" onClick={() => navigate('/rooms')}>
              返回直播间列表
            </Button>
          </Empty>
        </Card>
      </PageContainer>
    );
  }

  return (
    <PageContainer
      title="编辑直播间"
      subTitle={room.displayName?.trim() || `房间 ${room.platformRoomId}`}
      extra={
        <Button icon={<ArrowLeftOutlined />} onClick={() => navigate('/rooms')}>
          返回列表
        </Button>
      }
    >
      <Card>
        <RoomForm
          form={form}
          room={room}
          initialValues={roomFormValues(room)}
          disabled={submitting}
          onFinish={handleFinish}
          footer={
            <Space>
              <Button onClick={() => navigate('/rooms')} disabled={submitting}>
                取消
              </Button>
              <Button type="primary" htmlType="submit" loading={submitting}>
                保存修改
              </Button>
            </Space>
          }
        />
      </Card>
    </PageContainer>
  );
}
