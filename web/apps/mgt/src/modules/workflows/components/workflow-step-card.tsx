import {
  Button,
  Card,
  Col,
  Form,
  Input,
  InputNumber,
  Row,
  Select,
  Space,
  Switch,
  Typography
} from 'antd';
import type { ReactElement } from 'react';

import { HiddenFormValue } from '@/components/hidden-form-value';

import { PROCESSOR_OPTIONS } from '../model';
import type { WorkflowFormValues } from '../model';
import { defaultProcessorConfig } from '../processor-config';
import type { ProcessorKind } from '../processor-config';
import { ProcessorConfigFields, RetryPolicyFields } from './processor-config-fields';

interface WorkflowStepCardProps {
  namePrefix: (string | number)[];
  fieldName: number;
  index: number;
  total: number;
  stepIds: string[];
  onRemove: () => void;
  onMoveUp: () => void;
  onMoveDown: () => void;
}

export function WorkflowStepCard({
  namePrefix,
  fieldName,
  index,
  total,
  stepIds,
  onRemove,
  onMoveUp,
  onMoveDown
}: WorkflowStepCardProps): ReactElement {
  const form = Form.useFormInstance<WorkflowFormValues>();
  const fieldPath = (key: string): (string | number)[] => [...namePrefix, fieldName, key];
  const processorValue = Form.useWatch(fieldPath('processor'), form) as
    | ProcessorKind
    | undefined;
  const processor: ProcessorKind = processorValue ?? 'remux';
  const retryEnabled = Form.useWatch(fieldPath('retryEnabled'), form) as
    | boolean
    | undefined;
  const stepId = (Form.useWatch(fieldPath('id'), form) as string | undefined) ?? '';
  const stepName = (Form.useWatch(fieldPath('name'), form) as string | undefined) ?? '';
  const dependencyOptions = stepIds
    .filter((id) => id.length > 0 && id !== stepId.trim())
    .map((id) => ({ label: id, value: id }));

  return (
    <Card
      size="small"
      style={{ marginBottom: 12 }}
      title={`步骤 ${index + 1}${stepName || stepId ? ` · ${stepName || stepId}` : ''}`}
      extra={
        <Space size={4}>
          <Button type="link" size="small" disabled={index === 0} onClick={onMoveUp}>
            上移
          </Button>
          <Button type="link" size="small" disabled={index === total - 1} onClick={onMoveDown}>
            下移
          </Button>
          <Button type="link" size="small" danger onClick={onRemove}>
            删除
          </Button>
        </Space>
      }
    >
      <Form.Item name={fieldPath('preservedConfig')} hidden>
        <HiddenFormValue />
      </Form.Item>
      <Row gutter={16}>
        <Col xs={24} md={8}>
          <Form.Item
            name={fieldPath('id')}
            label="步骤 ID"
            rules={[
              { required: true, whitespace: true, message: '请输入步骤 ID' },
              { max: 128, message: '步骤 ID 不能超过 128 个字符' }
            ]}
          >
            <Input placeholder="例如 remux" maxLength={128} />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item name={fieldPath('name')} label="显示名称（可选）">
            <Input placeholder="例如 转封装为 MP4" />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item
            name={fieldPath('processor')}
            label="处理器"
            rules={[{ required: true, message: '请选择处理器' }]}
          >
            <Select
              options={PROCESSOR_OPTIONS}
              onChange={(nextProcessor: ProcessorKind) => {
                form.setFieldValue(fieldPath('config'), defaultProcessorConfig(nextProcessor));
                form.setFieldValue(fieldPath('preservedConfig'), undefined);
              }}
            />
          </Form.Item>
        </Col>
      </Row>
      <Row gutter={16}>
        <Col xs={24} md={8}>
          <Form.Item
            name={fieldPath('dependsOn')}
            label="依赖步骤"
            extra="留空表示使用工作流初始输入。"
          >
            <Select
              mode="multiple"
              allowClear
              placeholder={dependencyOptions.length > 0 ? '选择前置步骤' : '暂无可依赖的其他步骤'}
              options={dependencyOptions}
            />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item
            name={fieldPath('timeoutSecs')}
            label="步骤超时（秒）"
            extra="留空继承工作流默认超时。"
          >
            <InputNumber min={1} precision={0} style={{ width: '100%' }} placeholder="未覆盖" />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item
            name={fieldPath('forwardToNextStage')}
            label="输出转发到下一阶段"
            valuePropName="checked"
          >
            <Switch />
          </Form.Item>
        </Col>
      </Row>
      <Row gutter={16}>
        <Col xs={24} md={8}>
          <Form.Item
            name={fieldPath('retryEnabled')}
            label="覆盖重试策略"
            valuePropName="checked"
            extra="关闭时使用工作流默认重试策略。"
          >
            <Switch />
          </Form.Item>
        </Col>
      </Row>
      {retryEnabled ? (
        <RetryPolicyFields namePrefix={[...namePrefix, fieldName, 'retry']} />
      ) : null}
      <Typography.Title level={5} style={{ marginTop: 4 }}>
        处理器配置
      </Typography.Title>
      <ProcessorConfigFields
        processor={processor}
        configPrefix={[...namePrefix, fieldName, 'config']}
      />
    </Card>
  );
}
