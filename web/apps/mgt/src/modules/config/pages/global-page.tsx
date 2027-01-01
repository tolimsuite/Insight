import { PageContainer } from '@insight/site-ui';
import { Space } from 'antd';
import { Link } from '@umijs/max';
import type { ReactElement } from 'react';

import { ConfigBreadcrumb } from '../components/config-breadcrumb';
import { GlobalConfigPanel } from '../components/global-config-panel';

export default function ConfigGlobalPage(): ReactElement {
  return (
    <PageContainer
      title="全局配置"
      subTitle="管理默认录制、弹幕、并发与通知等全局配置，留空字段继承系统默认值"
      extra={
        <Space wrap>
          <Link to="/config/platforms">平台覆盖</Link>
          <Link to="/config/templates">配置模板</Link>
          <Link to="/config/effective">生效配置预览</Link>
        </Space>
      }
    >
      <ConfigBreadcrumb items={[{ title: '全局配置' }]} />
      <GlobalConfigPanel />
    </PageContainer>
  );
}
