import type { WorkflowTaskDetailResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { Drawer, Empty, Skeleton } from 'antd';
import type { ReactElement } from 'react';
import { useCallback, useEffect, useState } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { TaskDetailContent } from './task-detail-content';

interface TaskDetailDrawerProps {
  open: boolean;
  taskId?: string;
  onClose: () => void;
}

export function TaskDetailDrawer({
  open,
  taskId,
  onClose
}: TaskDetailDrawerProps): ReactElement {
  const [detail, setDetail] = useState<WorkflowTaskDetailResponse>();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string>();

  const load = useCallback(async (): Promise<void> => {
    if (!taskId) {
      return;
    }
    setLoading(true);
    try {
      const response = await apiClient.workflows.getWorkflowTask({ id: taskId });
      setDetail(response.data);
      setError(undefined);
    } catch (reason) {
      setError(getApiErrorMessage(reason, '无法加载任务详情。'));
    } finally {
      setLoading(false);
    }
  }, [taskId]);

  useEffect(() => {
    if (!open) {
      return;
    }
    setDetail(undefined);
    void load();
  }, [load, open]);

  useErrorNotification({
    key: 'mgt-workflow-task-detail-error',
    title: '任务详情加载失败',
    error,
    onRetry: () => void load()
  });

  return (
    <Drawer open={open} onClose={onClose} title="任务详情" width={820}>
      {loading && !detail ? (
        <Skeleton active paragraph={{ rows: 8 }} />
      ) : detail ? (
        <TaskDetailContent detail={detail} />
      ) : (
        <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无任务详情" />
      )}
    </Drawer>
  );
}
