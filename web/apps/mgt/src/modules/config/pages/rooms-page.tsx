import { PageContainer } from '@insight/site-ui';
import type { ReactElement } from 'react';

import { ConfigBreadcrumb } from '../components/config-breadcrumb';
import { RoomOverridesPanel } from '../components/room-overrides-panel';

export default function ConfigRoomsPage(): ReactElement {
  return (
    <PageContainer
      title="房间覆盖"
      subTitle="按房间绑定模板并编辑房间级配置补丁"
    >
      <ConfigBreadcrumb items={[{ title: '房间覆盖' }]} />
      <RoomOverridesPanel />
    </PageContainer>
  );
}
