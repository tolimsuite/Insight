import type { RoomResponse } from '@insight/api-client';
import { Alert, Col, Form, Input, InputNumber, Row, Select, Switch } from 'antd';
import type { FormInstance } from 'antd';
import type { ReactElement, ReactNode } from 'react';

import { DEFAULT_ROOM_FORM_VALUES } from '../model';
import type { RoomFormValues } from '../model';
import { PLATFORM_OPTIONS, parseRoomUrl, platformLabel } from '../platforms';

export type { RoomFormValues } from '../model';

interface RoomFormProps {
  form: FormInstance<RoomFormValues>;
  room?: RoomResponse;
  initialValues?: RoomFormValues;
  disabled?: boolean;
  onFinish: (values: RoomFormValues) => void | Promise<void>;
  footer?: ReactNode;
}

export function RoomForm({
  form,
  room,
  initialValues,
  disabled,
  onFinish,
  footer
}: RoomFormProps): ReactElement {
  return (
    <Form
      form={form}
      layout="vertical"
      disabled={disabled}
      initialValues={initialValues ?? DEFAULT_ROOM_FORM_VALUES}
      onValuesChange={(changed: Partial<RoomFormValues>) => {
        if (room || typeof changed.roomUrl !== 'string') {
          return;
        }
        const parsed = parseRoomUrl(changed.roomUrl);
        if (!parsed) {
          return;
        }
        form.setFieldsValue({ platform: parsed.platform, platformRoomId: parsed.roomId });
      }}
      onFinish={(values) => void onFinish(values)}
    >
      {room && (
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 16 }}
          title={`${platformLabel(room.platform)} · 房间编号 ${room.platformRoomId}`}
          description="平台和房间编号创建后不能修改。"
        />
      )}
      {!room && (
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item name="platform" label="平台" rules={[{ required: true, message: '请选择平台' }]}>
              <Select options={PLATFORM_OPTIONS} showSearch optionFilterProp="label" />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item
              name="platformRoomId"
              label="平台房间编号"
              rules={[
                { required: true, whitespace: true, message: '请输入平台房间编号' },
                { max: 128, message: '平台房间编号不能超过 128 个字符' }
              ]}
              extra="粘贴支持的直播间链接后会自动识别平台并带入房间/频道标识"
            >
              <Input placeholder="例如 123456789 / channel_name" maxLength={128} />
            </Form.Item>
          </Col>
        </Row>
      )}
      <Form.Item
        name="displayName"
        label="显示名称（可选）"
        rules={[{ max: 200, message: '显示名称不能超过 200 个字符' }]}
      >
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
              const parsed = parseRoomUrl(value);
              if (
                parsed &&
                (parsed.platform !== form.getFieldValue('platform') ||
                  parsed.roomId !== form.getFieldValue('platformRoomId'))
              ) {
                throw new Error('平台房间编号需与直播间链接中自动识别的平台和房间号一致');
              }
            }
          }
        ]}
      >
        <Input placeholder="https://live.douyin.com/... / https://www.twitch.tv/..." />
      </Form.Item>
      <Row gutter={16}>
        <Col xs={24} md={12}>
          <Form.Item
            name="pollIntervalSecs"
            label="轮询间隔（秒）"
            rules={[{ required: true, message: '请输入轮询间隔' }]}
          >
            <InputNumber min={1} max={86_400} precision={0} style={{ width: '100%' }} />
          </Form.Item>
        </Col>
        <Col xs={24} md={12}>
          <Form.Item name="enabled" label="启用监控" valuePropName="checked">
            <Switch checkedChildren="开启" unCheckedChildren="停用" />
          </Form.Item>
        </Col>
      </Row>
      {footer}
    </Form>
  );
}
