import type { OperationPresetRequest, OperationPresetResponse } from '@insight/api-client';
import { App, Button, Card, Form, Input, Select, Space } from 'antd';
import type { ReactElement } from 'react';
import { useEffect, useState } from 'react';

import { HiddenFormValue } from '@/components/hidden-form-value';

import { PROCESSOR_OPTIONS, presetFormToRequest, presetToFormValues } from '../model';
import type { PresetFormValues } from '../model';
import { defaultProcessorConfig } from '../processor-config';
import type { ProcessorKind } from '../processor-config';
import { ProcessorConfigFields } from './processor-config-fields';

interface PresetFormCardProps {
  preset?: OperationPresetResponse;
  submitText: string;
  onBack: () => void;
  onDelete?: () => void;
  onSubmit: (request: OperationPresetRequest) => Promise<void>;
}

export function PresetFormCard({
  preset,
  submitText,
  onBack,
  onDelete,
  onSubmit
}: PresetFormCardProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<PresetFormValues>();
  const [submitting, setSubmitting] = useState(false);
  const processorValue = Form.useWatch('processor', form) as ProcessorKind | undefined;
  const processor: ProcessorKind = processorValue ?? 'remux';

  useEffect(() => {
    form.resetFields();
    form.setFieldsValue(presetToFormValues(preset));
  }, [form, preset]);

  const handleFinish = async (values: PresetFormValues): Promise<void> => {
    const built = presetFormToRequest(values);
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
    <Card title="操作预设">
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        onFinish={(values) => void handleFinish(values)}
      >
        <Form.Item name="preservedConfig" hidden>
          <HiddenFormValue />
        </Form.Item>
        <Form.Item
          name="name"
          label="预设名称"
          rules={[
            { required: true, whitespace: true, message: '请输入预设名称' },
            { max: 200, message: '预设名称不能超过 200 个字符' }
          ]}
        >
          <Input placeholder="例如 1080p 转封装" maxLength={200} />
        </Form.Item>
        <Form.Item name="description" label="描述（可选）">
          <Input.TextArea rows={2} maxLength={500} placeholder="说明该预设的用途" />
        </Form.Item>
        <Form.Item
          name="processor"
          label="处理器"
          rules={[{ required: true, message: '请选择处理器' }]}
        >
          <Select
            options={PROCESSOR_OPTIONS}
            onChange={(nextProcessor: ProcessorKind) => {
              form.setFieldValue('config', defaultProcessorConfig(nextProcessor));
              form.setFieldValue('preservedConfig', undefined);
            }}
          />
        </Form.Item>

        <Card size="small" title="处理器配置" style={{ marginBottom: 16 }}>
          <ProcessorConfigFields processor={processor} configPrefix={['config']} />
        </Card>

        <Space wrap>
          <Button onClick={onBack}>返回</Button>
          {onDelete ? (
            <Button danger onClick={onDelete}>
              删除预设
            </Button>
          ) : null}
          <Button type="primary" htmlType="submit" loading={submitting}>
            {submitText}
          </Button>
        </Space>
      </Form>
    </Card>
  );
}
