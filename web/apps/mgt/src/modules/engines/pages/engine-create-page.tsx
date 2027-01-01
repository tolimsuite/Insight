import { ArrowLeftOutlined } from '@ant-design/icons';
import type { EngineConfigRequest } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { App, Button, Card } from 'antd';
import { Link, useNavigate } from '@umijs/max';
import { useState } from 'react';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';

import { EngineBreadcrumb } from '../components/engine-breadcrumb';
import { EngineEditor } from '../components/engine-editor';

export default function EngineCreatePage(): ReactElement {
  const { message } = App.useApp();
  const navigate = useNavigate();
  const [saving, setSaving] = useState(false);

  const handleSave = async (request: EngineConfigRequest): Promise<void> => {
    setSaving(true);
    try {
      await apiClient.engines.createEngineConfig({ engineConfigRequest: request });
      message.success('引擎配置档案已创建');
      navigate('/config/engines');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存引擎配置失败，请稍后重试。'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <PageContainer
      title="新建引擎配置档案"
      subTitle="选择生效范围并配置引擎基础参数、修复管线、网络与 DRM/CDN 选项"
      extra={
        <Button icon={<ArrowLeftOutlined />}>
          <Link to="/config/engines">返回引擎列表</Link>
        </Button>
      }
    >
      <EngineBreadcrumb items={[{ title: '新建档案' }]} />
      <Card>
        <EngineEditor
          saving={saving}
          submitText="创建档案"
          backTo="/config/engines"
          onSave={handleSave}
        />
      </Card>
    </PageContainer>
  );
}
