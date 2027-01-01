import type { EngineConfigRequest, EngineConfigResponse } from '@insight/api-client';
import { App, Form, Modal } from 'antd';
import type { ReactElement } from 'react';
import { useEffect, useState } from 'react';

import { engineConfigToFormValues, engineFormToRequest } from '../model';
import type { EngineFormValues } from '../model';
import { EngineFormFields } from './engine-form-fields';

interface EngineFormModalProps {
  open: boolean;
  engineConfig?: EngineConfigResponse;
  onCancel: () => void;
  onSubmit: (request: EngineConfigRequest) => Promise<void>;
}

export function EngineFormModal({
  open,
  engineConfig,
  onCancel,
  onSubmit
}: EngineFormModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<EngineFormValues>();
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue(engineConfigToFormValues(engineConfig));
  }, [form, open, engineConfig]);

  const handleFinish = async (): Promise<void> => {
    let values: EngineFormValues;
    try {
      await form.validateFields();
    } catch {
      return;
    }
    values = form.getFieldsValue(true) as EngineFormValues;
    const built = engineFormToRequest(values);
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
      title={engineConfig ? '编辑引擎配置档案' : '新建引擎配置档案'}
      okText={engineConfig ? '保存修改' : '创建档案'}
      cancelText="取消"
      width={980}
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
        onFinish={() => void handleFinish()}
      >
        <EngineFormFields />
      </Form>
    </Modal>
  );
}
