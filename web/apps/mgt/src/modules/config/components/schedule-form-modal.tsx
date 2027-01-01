import type {
  RecordingScheduleRequest,
  RecordingScheduleResponse
} from '@insight/api-client';
import { App, Button, Col, Form, Input, Modal, Row, Select, Switch } from 'antd';
import { useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import {
  WEEKDAY_OPTIONS,
  scheduleFormToRequest,
  scheduleToFormValues
} from '../model';
import type { ScheduleFormValues } from '../model';

interface ScheduleFormModalProps {
  open: boolean;
  schedule?: RecordingScheduleResponse;
  onCancel: () => void;
  onSubmit: (request: RecordingScheduleRequest) => Promise<void>;
}

const TIME_PATTERN = /^\d{2}:\d{2}(:\d{2})?$/;

export function ScheduleFormModal({
  open,
  schedule,
  onCancel,
  onSubmit
}: ScheduleFormModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<ScheduleFormValues>();
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue(scheduleToFormValues(schedule));
  }, [form, open, schedule]);

  const handleFinish = async (values: ScheduleFormValues): Promise<void> => {
    const name = values.name.trim();
    if (!name) {
      message.error('请输入时段名称');
      return;
    }
    setSubmitting(true);
    try {
      await onSubmit(scheduleFormToRequest(values));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      title={schedule ? '编辑录制时段' : '新建录制时段'}
      okText={schedule ? '保存修改' : '创建时段'}
      cancelText="取消"
      width={820}
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={() => {
        if (!submitting) {
          onCancel();
        }
      }}
      destroyOnHidden
    >
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        onFinish={(values) => void handleFinish(values)}
      >
        <Row gutter={16}>
          <Col xs={24} md={14}>
            <Form.Item
              name="name"
              label="时段名称"
              rules={[
                { required: true, whitespace: true, message: '请输入时段名称' },
                { max: 200, message: '名称不能超过 200 个字符' }
              ]}
            >
              <Input placeholder="例如 晚间直播时段" maxLength={200} />
            </Form.Item>
          </Col>
          <Col xs={24} md={10}>
            <Form.Item name="enabled" label="启用时段" valuePropName="checked">
              <Switch />
            </Form.Item>
          </Col>
        </Row>

        <Form.List name="weeklyWindows">
          {(fields, { add, remove }) => (
            <div style={{ marginBottom: 16 }}>
              <div style={{ marginBottom: 8 }}>每周时段窗口</div>
              {fields.length === 0 ? (
                <div style={{ marginBottom: 8, opacity: 0.65 }}>未设置每周窗口（不限时段）。</div>
              ) : null}
              {fields.map((field) => (
                <Row gutter={8} key={field.key} align="top" style={{ marginBottom: 8 }}>
                  <Col xs={24} md={8}>
                    <Form.Item
                      name={[field.name, 'daysOfWeek']}
                      rules={[{ required: true, message: '请选择星期' }]}
                      style={{ marginBottom: 8 }}
                    >
                      <Select
                        mode="multiple"
                        placeholder="选择星期"
                        options={WEEKDAY_OPTIONS}
                      />
                    </Form.Item>
                  </Col>
                  <Col xs={12} md={4}>
                    <Form.Item
                      name={[field.name, 'startTime']}
                      rules={[
                        { required: true, message: '开始时间必填' },
                        { pattern: TIME_PATTERN, message: '格式 HH:MM 或 HH:MM:SS' }
                      ]}
                      style={{ marginBottom: 8 }}
                    >
                      <Input placeholder="09:00" />
                    </Form.Item>
                  </Col>
                  <Col xs={12} md={4}>
                    <Form.Item
                      name={[field.name, 'endTime']}
                      rules={[
                        { required: true, message: '结束时间必填' },
                        { pattern: TIME_PATTERN, message: '格式 HH:MM 或 HH:MM:SS' }
                      ]}
                      style={{ marginBottom: 8 }}
                    >
                      <Input placeholder="18:00" />
                    </Form.Item>
                  </Col>
                  <Col xs={20} md={6}>
                    <Form.Item name={[field.name, 'timezone']} style={{ marginBottom: 8 }}>
                      <Input placeholder="时区（可选，如 Asia/Shanghai）" />
                    </Form.Item>
                  </Col>
                  <Col xs={4} md={2}>
                    <Button danger onClick={() => remove(field.name)}>
                      删除
                    </Button>
                  </Col>
                </Row>
              ))}
              <Button type="dashed" onClick={() => add({})} block>
                添加每周时段
              </Button>
            </div>
          )}
        </Form.List>

        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item
              name="cronExpression"
              label="Cron 表达式（可选）"
              extra="例如 0 0 4 * * *，留空表示不启用 Cron 过滤。"
            >
              <Input placeholder="0 0 4 * * *" />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item name="cronTimezone" label="Cron 时区（可选）">
              <Input placeholder="例如 Asia/Shanghai，留空使用服务端时区" />
            </Form.Item>
          </Col>
        </Row>

        <Form.Item
          name="categories"
          label="直播分类过滤（可选）"
          extra="留空允许所有分类；输入分类后按回车添加。"
        >
          <Select
            mode="tags"
            tokenSeparators={[',', '，']}
            placeholder="输入分类名称后回车"
            open={false}
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
