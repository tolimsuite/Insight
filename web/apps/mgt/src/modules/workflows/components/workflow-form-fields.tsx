import { Card, Col, Form, Input, InputNumber, Row, Select, Typography } from 'antd';
import type { ReactElement } from 'react';

import { TRIGGER_STAGE_OPTIONS } from '../model';
import { RetryPolicyFields } from './processor-config-fields';
import { WorkflowStepsEditor } from './workflow-steps-editor';

interface WorkflowFormFieldsProps {
  namePrefix?: (string | number)[];
  hideTriggerStage?: boolean;
}

export function WorkflowFormFields({
  namePrefix = [],
  hideTriggerStage = false
}: WorkflowFormFieldsProps): ReactElement {
  const fieldPath = (key: string): (string | number)[] => [...namePrefix, key];
  const stepsName = fieldPath('steps');

  return (
    <>
      <Row gutter={16}>
        <Col xs={24} md={hideTriggerStage ? 24 : 12}>
          <Form.Item
            name={fieldPath('name')}
            label="工作流名称"
            rules={[
              { required: true, whitespace: true, message: '请输入工作流名称' },
              { max: 200, message: '工作流名称不能超过 200 个字符' }
            ]}
          >
            <Input placeholder="例如 分片转封装" maxLength={200} />
          </Form.Item>
        </Col>
        {!hideTriggerStage ? (
          <Col xs={24} md={12}>
            <Form.Item
              name={fieldPath('triggerStage')}
              label="触发阶段"
              rules={[{ required: true, message: '请选择触发阶段' }]}
            >
              <Select options={TRIGGER_STAGE_OPTIONS} />
            </Form.Item>
          </Col>
        ) : null}
      </Row>
      <Form.Item name={fieldPath('description')} label="描述（可选）">
        <Input.TextArea rows={2} maxLength={500} placeholder="说明该工作流的用途" />
      </Form.Item>

      <Card size="small" title="工作流设置" style={{ marginBottom: 16 }}>
        <Row gutter={16}>
          <Col xs={24} md={8}>
            <Form.Item
              name={[...namePrefix, 'settings', 'maxConcurrency']}
              label="最大并发步骤数"
              extra="1–32"
              rules={[
                { required: true, message: '请输入最大并发步骤数' },
                { type: 'number', min: 1, max: 32, message: '请输入 1 到 32 之间的整数' }
              ]}
            >
              <InputNumber min={1} max={32} precision={0} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col xs={24} md={8}>
            <Form.Item
              name={[...namePrefix, 'settings', 'timeoutSecs']}
              label="默认步骤超时（秒）"
              extra="留空表示不限制。"
            >
              <InputNumber min={1} precision={0} style={{ width: '100%' }} placeholder="不限制" />
            </Form.Item>
          </Col>
        </Row>
        <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
          默认重试策略
        </Typography.Text>
        <RetryPolicyFields namePrefix={[...namePrefix, 'settings', 'retry']} />
      </Card>

      <Typography.Title level={5} style={{ marginTop: 8 }}>
        步骤
      </Typography.Title>
      <WorkflowStepsEditor stepsName={stepsName} />
    </>
  );
}
