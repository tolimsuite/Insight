import type {
  ConfigTemplateRequest,
  ConfigTemplateResponse,
  PlatformAccountResponse,
  RecordingScheduleResponse,
  SavedProxyResponse
} from '@insight/api-client';
import { PLATFORM_OPTIONS } from '@/utils/platforms';
import { App, Form, Input, Modal, Select } from 'antd';
import { useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { templateFormToRequest, templateFormValues } from '../model';
import type { TemplateFormValues } from '../model';
import { ConfigPatchFields } from './config-patch-fields';

interface TemplateFormModalProps {
  open: boolean;
  template?: ConfigTemplateResponse;
  accounts: PlatformAccountResponse[];
  schedules: RecordingScheduleResponse[];
  proxies: SavedProxyResponse[];
  onCancel: () => void;
  onSubmit: (request: ConfigTemplateRequest) => Promise<void>;
}

export function TemplateFormModal({
  open,
  template,
  accounts,
  schedules,
  proxies,
  onCancel,
  onSubmit
}: TemplateFormModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<TemplateFormValues>();
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue(templateFormValues(template));
  }, [form, open, template]);

  const handleFinish = async (values: TemplateFormValues): Promise<void> => {
    const built = templateFormToRequest(values);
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
      title={template ? '编辑配置模板' : '新建配置模板'}
      okText={template ? '保存修改' : '创建模板'}
      cancelText="取消"
      width={880}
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
        <Form.Item
          name="name"
          label="模板名称"
          rules={[
            { required: true, whitespace: true, message: '请输入模板名称' },
            { max: 200, message: '模板名称不能超过 200 个字符' }
          ]}
        >
          <Input placeholder="例如 默认录制模板" maxLength={200} />
        </Form.Item>
        <Form.Item name="platform" label="平台限制" extra="留空表示对所有平台生效。">
          <Select
            allowClear
            showSearch
            optionFilterProp="label"
            placeholder="不限平台"
            options={PLATFORM_OPTIONS}
          />
        </Form.Item>
        <ConfigPatchFields accounts={accounts} schedules={schedules} proxies={proxies} />
      </Form>
    </Modal>
  );
}
