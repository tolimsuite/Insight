import type { CreateWorkflowTaskRequest, WorkflowResponse } from '@insight/api-client';
import { PLATFORM_OPTIONS } from '@/utils/platforms';
import {
  App,
  AutoComplete,
  Card,
  Col,
  Form,
  Input,
  Modal,
  Row,
  Select,
  Typography
} from 'antd';
import type { ReactElement } from 'react';
import { useEffect, useState } from 'react';

import { KeyValueFormList, StringListFormList } from '@/components/form-lists';

import { createTaskFormToRequest } from '../model';
import type { CreateTaskFormValues } from '../model';

interface CreateTaskModalProps {
  open: boolean;
  workflows: WorkflowResponse[];
  onCancel: () => void;
  onSubmit: (request: CreateWorkflowTaskRequest) => Promise<void>;
}

const DEFAULT_VALUES: CreateTaskFormValues = {
  workflowId: '',
  inputs: '',
  roomId: '',
  liveSessionId: '',
  recordingSegmentId: '',
  metadata: {
    streamerId: '',
    streamerName: '',
    sessionId: '',
    sessionTitle: '',
    platform: '',
    sessionStart: '',
    recipeId: '',
    manifest: [],
    pairedOutputs: []
  }
};

export function CreateTaskModal({
  open,
  workflows,
  onCancel,
  onSubmit
}: CreateTaskModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<CreateTaskFormValues>();
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue(DEFAULT_VALUES);
  }, [form, open]);

  const handleFinish = async (values: CreateTaskFormValues): Promise<void> => {
    const built = createTaskFormToRequest(values);
    if (!built.ok) {
      message.error(built.error);
      return;
    }
    setSubmitting(true);
    try {
      await onSubmit(built.value);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      title="新建工作流任务"
      okText="创建并排队"
      cancelText="取消"
      width={860}
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={() => {
        if (!submitting) {
          onCancel();
        }
      }}
      styles={{ body: { maxHeight: '72vh', overflowY: 'auto' } }}
      destroyOnHidden
    >
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        onFinish={(values) => void handleFinish(values)}
      >
        <Form.Item
          name="workflowId"
          label="工作流"
          rules={[{ required: true, message: '请选择工作流' }]}
        >
          <Select
            showSearch
            optionFilterProp="label"
            placeholder="选择要执行的工作流"
            options={workflows.map((workflow) => ({
              value: workflow.id,
              label: `${workflow.name}（${workflow.triggerStage}）`
            }))}
          />
        </Form.Item>
        <Form.Item name="inputs" label="输入文件路径（可选）" extra="每行一个路径。">
          <Input.TextArea rows={3} placeholder="/data/recordings/example.ts" />
        </Form.Item>
        <Row gutter={16}>
          <Col xs={24} md={8}>
            <Form.Item name="roomId" label="房间 ID（可选）">
              <Input placeholder="房间 UUID" />
            </Form.Item>
          </Col>
          <Col xs={24} md={8}>
            <Form.Item name="liveSessionId" label="直播场次 ID（可选）">
              <Input placeholder="场次 UUID" />
            </Form.Item>
          </Col>
          <Col xs={24} md={8}>
            <Form.Item name="recordingSegmentId" label="录制分片 ID（可选）">
              <Input placeholder="分片 UUID" />
            </Form.Item>
          </Col>
        </Row>

        <Typography.Title level={5} style={{ marginTop: 4 }}>
          任务元数据（可选）
        </Typography.Title>
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item name={['metadata', 'streamerId']} label="主播 ID">
              <Input placeholder="可选" />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item name={['metadata', 'streamerName']} label="主播名称">
              <Input placeholder="可选" />
            </Form.Item>
          </Col>
        </Row>
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item name={['metadata', 'sessionId']} label="场次 ID">
              <Input placeholder="可选" />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item name={['metadata', 'sessionTitle']} label="直播标题">
              <Input placeholder="可选" />
            </Form.Item>
          </Col>
        </Row>
        <Row gutter={16}>
          <Col xs={24} md={8}>
            <Form.Item name={['metadata', 'platform']} label="平台标识">
              <AutoComplete
                options={PLATFORM_OPTIONS}
                placeholder="例如 douyin"
                filterOption={(input, option) =>
                  String(option?.label ?? option?.value ?? '')
                    .toLowerCase()
                    .includes(input.toLowerCase())
                }
              />
            </Form.Item>
          </Col>
          <Col xs={24} md={8}>
            <Form.Item
              name={['metadata', 'sessionStart']}
              label="场次开始时间"
              extra="ISO 8601，例如 2026-01-01T00:00:00Z"
            >
              <Input placeholder="2026-01-01T00:00:00Z" />
            </Form.Item>
          </Col>
          <Col xs={24} md={8}>
            <Form.Item name={['metadata', 'recipeId']} label="配方 ID">
              <Input placeholder="可选" />
            </Form.Item>
          </Col>
        </Row>

        <Card size="small" title="配对清单与配对输出（可选）" style={{ marginBottom: 16 }}>
          <Form.Item label="会话配对清单（manifest）" style={{ marginBottom: 8 }}>
            <KeyValueFormList
              name={['metadata', 'manifest']}
              valueTypeEnabled
              addLabel="添加清单项"
              keyPlaceholder="键"
              valuePlaceholder="值"
              emptyText="未设置会话配对清单"
            />
          </Form.Item>
          <Form.Item label="配对阶段输出路径" style={{ marginBottom: 0 }}>
            <StringListFormList
              name={['metadata', 'pairedOutputs']}
              addLabel="添加配对输出路径"
              placeholder="/path/to/paired-output"
              emptyText="未设置配对输出路径"
            />
          </Form.Item>
        </Card>
      </Form>
    </Modal>
  );
}
