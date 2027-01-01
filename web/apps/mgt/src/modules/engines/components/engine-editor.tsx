import { SaveOutlined } from '@ant-design/icons';
import type { EngineConfigRequest, EngineConfigResponse } from '@insight/api-client';
import { App, Button, Form, Space } from 'antd';
import { useNavigate } from '@umijs/max';
import { useEffect } from 'react';
import type { ReactElement } from 'react';

import { engineConfigToFormValues, engineFormToRequest } from '../model';
import type { EngineFormValues } from '../model';
import { EngineFormFields } from './engine-form-fields';

interface EngineEditorProps {
  engineConfig?: EngineConfigResponse;
  saving: boolean;
  deleting?: boolean;
  submitText: string;
  backTo: string;
  onSave: (request: EngineConfigRequest) => Promise<void>;
  onDelete?: () => void;
}

export function EngineEditor({
  engineConfig,
  saving,
  deleting = false,
  submitText,
  backTo,
  onSave,
  onDelete
}: EngineEditorProps): ReactElement {
  const { message } = App.useApp();
  const navigate = useNavigate();
  const [form] = Form.useForm<EngineFormValues>();

  useEffect(() => {
    form.resetFields();
    form.setFieldsValue(engineConfigToFormValues(engineConfig));
  }, [engineConfig, form]);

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
    await onSave(built.value);
  };

  return (
    <Form
      form={form}
      layout="vertical"
      disabled={saving || deleting}
      onFinish={() => void handleFinish()}
    >
      <EngineFormFields />
      <Space style={{ marginTop: 16 }} wrap>
        <Button type="primary" htmlType="submit" icon={<SaveOutlined />} loading={saving}>
          {submitText}
        </Button>
        <Button disabled={saving || deleting} onClick={() => navigate(backTo)}>
          返回列表
        </Button>
        {onDelete ? (
          <Button danger disabled={saving} loading={deleting} onClick={onDelete}>
            删除档案
          </Button>
        ) : null}
      </Space>
    </Form>
  );
}
