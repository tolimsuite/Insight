import { SaveOutlined } from '@ant-design/icons';
import type {
  ConfigTemplateRequest,
  ConfigTemplateResponse,
  PlatformAccountResponse,
  RecordingScheduleResponse,
  SavedProxyResponse
} from '@insight/api-client';
import { PLATFORM_OPTIONS } from '@/utils/platforms';
import { App, Button, Form, Input, Select, Space } from 'antd';
import { useNavigate } from '@umijs/max';
import { useEffect } from 'react';
import type { ReactElement } from 'react';

import { templateFormToRequest, templateFormValues } from '../model';
import type { TemplateFormValues } from '../model';
import { ConfigPatchFields } from './config-patch-fields';

interface TemplateEditorProps {
  template?: ConfigTemplateResponse;
  accounts: PlatformAccountResponse[];
  schedules: RecordingScheduleResponse[];
  proxies: SavedProxyResponse[];
  saving: boolean;
  deleting?: boolean;
  submitText: string;
  backTo: string;
  onSave: (request: ConfigTemplateRequest) => Promise<void>;
  onDelete?: () => void;
}

export function TemplateEditor({
  template,
  accounts,
  schedules,
  proxies,
  saving,
  deleting = false,
  submitText,
  backTo,
  onSave,
  onDelete
}: TemplateEditorProps): ReactElement {
  const { message } = App.useApp();
  const navigate = useNavigate();
  const [form] = Form.useForm<TemplateFormValues>();

  useEffect(() => {
    form.resetFields();
    form.setFieldsValue(templateFormValues(template));
  }, [form, template]);

  const handleFinish = async (values: TemplateFormValues): Promise<void> => {
    const built = templateFormToRequest(values);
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
      <Space style={{ marginTop: 16 }} wrap>
        <Button type="primary" htmlType="submit" icon={<SaveOutlined />} loading={saving}>
          {submitText}
        </Button>
        <Button disabled={saving || deleting} onClick={() => navigate(backTo)}>
          返回列表
        </Button>
        {onDelete ? (
          <Button danger disabled={saving} loading={deleting} onClick={onDelete}>
            删除模板
          </Button>
        ) : null}
      </Space>
    </Form>
  );
}
