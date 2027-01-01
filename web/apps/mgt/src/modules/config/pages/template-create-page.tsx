import { ArrowLeftOutlined } from '@ant-design/icons';
import type { ConfigTemplateRequest } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App, Button, Card } from 'antd';
import { Link, useNavigate } from '@umijs/max';
import { useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { ConfigBreadcrumb } from '../components/config-breadcrumb';
import { TemplateEditor } from '../components/template-editor';
import { useConfigFormOptions } from '../hooks/use-config-form-options';

export default function ConfigTemplateCreatePage(): ReactElement {
  const { message } = App.useApp();
  const navigate = useNavigate();
  const [saving, setSaving] = useState(false);
  const options = useConfigFormOptions();

  useErrorNotification({
    key: 'mgt-config-template-create-options-error',
    title: '配置选项加载失败',
    error: options.error,
    onRetry: () => void options.reload(),
    type: 'warning'
  });

  const handleSave = async (request: ConfigTemplateRequest): Promise<void> => {
    setSaving(true);
    try {
      await apiClient.configuration.createConfigTemplate({
        configTemplateRequest: request
      });
      message.success('配置模板已创建');
      navigate('/config/templates');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存配置模板失败，请稍后重试。'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <PageContainer
      title="新建配置模板"
      subTitle="填写模板名称、平台限制与配置补丁，留空字段表示继承下层配置"
      extra={
        <Button icon={<ArrowLeftOutlined />}>
          <Link to="/config/templates">返回模板列表</Link>
        </Button>
      }
    >
      <ConfigBreadcrumb
        items={[
          { title: '配置模板', to: '/config/templates' },
          { title: '新建模板' }
        ]}
      />
      <Card>
        <TemplateEditor
          accounts={options.accounts}
          schedules={options.schedules}
          proxies={options.proxies}
          saving={saving}
          submitText="创建模板"
          backTo="/config/templates"
          onSave={handleSave}
        />
      </Card>
    </PageContainer>
  );
}
