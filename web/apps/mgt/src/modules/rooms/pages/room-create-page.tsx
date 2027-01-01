import { ArrowLeftOutlined } from '@ant-design/icons';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App, Button, Card, Form, Space } from 'antd';
import { useNavigate } from '@umijs/max';
import { useState } from 'react';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';
import { RoomForm } from '../components/room-form';
import { DEFAULT_ROOM_FORM_VALUES, buildCreateRoomRequest } from '../model';
import type { RoomFormValues } from '../model';

export default function RoomCreatePage(): ReactElement {
  const { message } = App.useApp();
  const navigate = useNavigate();
  const [form] = Form.useForm<RoomFormValues>();
  const [submitting, setSubmitting] = useState(false);

  const handleFinish = async (values: RoomFormValues): Promise<void> => {
    setSubmitting(true);
    try {
      const response = await apiClient.rooms.createRoom({
        createRoomRequest: buildCreateRoomRequest(values)
      });
      message.success('直播间已创建');
      navigate(`/rooms/${response.data.id}`);
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '创建直播间失败，请稍后重试。'));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <PageContainer
      title="新增直播间"
      subTitle="填写平台与房间信息以开始监控"
      extra={
        <Button icon={<ArrowLeftOutlined />} onClick={() => navigate('/rooms')}>
          返回列表
        </Button>
      }
    >
      <Card>
        <RoomForm
          form={form}
          initialValues={DEFAULT_ROOM_FORM_VALUES}
          disabled={submitting}
          onFinish={handleFinish}
          footer={
            <Space>
              <Button onClick={() => navigate('/rooms')} disabled={submitting}>
                取消
              </Button>
              <Button type="primary" htmlType="submit" loading={submitting}>
                创建直播间
              </Button>
            </Space>
          }
        />
      </Card>
    </PageContainer>
  );
}
