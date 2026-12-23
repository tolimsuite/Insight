import type { RoomResponse } from '@insight/api-client';
import { Alert, Form, Input, InputNumber, Modal, Select, Switch } from 'antd';
import { useEffect, useState } from 'react';
import type { ReactElement } from 'react';

export interface RoomFormValues {
  platform: string;
  platformRoomId: string;
  displayName?: string;
  roomUrl?: string;
  enabled: boolean;
  pollIntervalSecs: number;
}

interface RoomFormModalProps {
  open: boolean;
  room?: RoomResponse;
  onCancel: () => void;
  onSubmit: (values: RoomFormValues) => Promise<void>;
}

const DEFAULT_VALUES: RoomFormValues = {
  platform: 'douyin',
  platformRoomId: '',
  enabled: true,
  pollIntervalSecs: 30
};

function douyinRoomIdFromUrl(value: string): string | undefined {
  try {
    const url = new URL(value.trim());
    if (url.hostname !== 'live.douyin.com' && url.hostname !== 'www.live.douyin.com') {
      return undefined;
    }
    return url.pathname.match(/^\/(\d+)\/?$/)?.[1];
  } catch {
    return undefined;
  }
}

export function RoomFormModal({ open, room, onCancel, onSubmit }: RoomFormModalProps): ReactElement {
  const [form] = Form.useForm<RoomFormValues>();
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue(
      room
        ? {
            platform: room.platform,
            platformRoomId: room.platformRoomId,
            displayName: room.displayName ?? undefined,
            roomUrl: room.roomUrl ?? undefined,
            enabled: room.enabled,
            pollIntervalSecs: room.pollIntervalSecs
          }
        : DEFAULT_VALUES
    );
  }, [form, open, room]);

  const handleCancel = (): void => {
    if (!submitting) {
      onCancel();
    }
  };

  return (
    <Modal
      open={open}
      title={room ? '编辑直播间' : '新增直播间'}
      okText={room ? '保存修改' : '创建直播间'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={handleCancel}
      mask={{ closable: !submitting }}
      destroyOnHidden
    >
      {room && (
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 16 }}
          title={`抖音 · 房间编号 ${room.platformRoomId}`}
          description="平台和房间编号创建后不能修改。"
        />
      )}
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        onValuesChange={(changed: Partial<RoomFormValues>) => {
          if (room || typeof changed.roomUrl !== 'string') {
            return;
          }
          const parsed = douyinRoomIdFromUrl(changed.roomUrl);
          if (parsed) {
            form.setFieldValue('platformRoomId', parsed);
          }
        }}
        onFinish={async (values) => {
          setSubmitting(true);
          try {
            await onSubmit(values);
          } finally {
            setSubmitting(false);
          }
        }}
      >
        {!room && (
          <>
            <Form.Item name="platform" label="平台" rules={[{ required: true, message: '请选择平台' }]}>
              <Select options={[{ value: 'douyin', label: '抖音' }]} />
            </Form.Item>
            <Form.Item
              name="platformRoomId"
              label="平台房间编号"
              rules={[
                { required: true, whitespace: true, message: '请输入平台房间编号' },
                { max: 128, message: '平台房间编号不能超过 128 个字符' }
              ]}
              extra="填直播间链接后会自动带入抖音房间号"
            >
              <Input placeholder="例如 123456789" maxLength={128} />
            </Form.Item>
          </>
        )}
        <Form.Item name="displayName" label="显示名称（可选）" rules={[{ max: 200, message: '显示名称不能超过 200 个字符' }]}>
          <Input placeholder="例如 主播名称" maxLength={200} />
        </Form.Item>
        <Form.Item
          name="roomUrl"
          label="直播间链接（可选）"
          rules={[
            { max: 2048, message: '直播间链接不能超过 2048 个字符' },
            {
              validator: async (_, value: unknown) => {
                if (typeof value === 'string' && value.trim() && !/^https?:\/\//i.test(value.trim())) {
                  throw new Error('请输入以 http:// 或 https:// 开头的完整链接');
                }
                if (room || typeof value !== 'string') {
                  return;
                }
                const parsed = douyinRoomIdFromUrl(value);
                if (parsed && parsed !== form.getFieldValue('platformRoomId')) {
                  throw new Error('平台房间编号需与直播间链接中的抖音房间号一致');
                }
              }
            }
          ]}
        >
          <Input placeholder="https://live.douyin.com/..." />
        </Form.Item>
        <Form.Item
          name="pollIntervalSecs"
          label="轮询间隔（秒）"
          rules={[{ required: true, message: '请输入轮询间隔' }]}
        >
          <InputNumber min={1} max={86_400} precision={0} style={{ width: '100%' }} />
        </Form.Item>
        <Form.Item name="enabled" label="启用监控" valuePropName="checked">
          <Switch checkedChildren="开启" unCheckedChildren="停用" />
        </Form.Item>
      </Form>
    </Modal>
  );
}
