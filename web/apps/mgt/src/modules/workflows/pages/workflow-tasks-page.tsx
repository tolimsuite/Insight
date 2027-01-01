import { PageContainer } from '@insight/site-ui';
import type { ReactElement } from 'react';

import { TasksPanel } from '../components/tasks-panel';

export default function WorkflowTasksPage(): ReactElement {
  return (
    <PageContainer
      title="处理任务"
      subTitle="查看后处理任务的执行状态、进度与步骤记录"
    >
      <TasksPanel />
    </PageContainer>
  );
}
