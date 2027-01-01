import type { StepRunResponse, WorkflowTaskDetailResponse } from '@insight/api-client';
import { formatDateTime } from '@insight/site-utils';
import { Descriptions, Empty, Progress, Table, Tag, Typography } from 'antd';
import type { TableProps } from 'antd';
import { Link } from '@umijs/max';
import type { ReactElement } from 'react';

import { isJsonObject } from '@/utils/json';

import {
  processorLabel,
  stageLabel,
  stepRunStatusTag,
  taskProgressPercent,
  taskProgressSummary,
  taskStatusTag
} from '../model';
import { WORKFLOW_ROUTES } from '../routes';

interface TaskDetailContentProps {
  detail: WorkflowTaskDetailResponse;
}

function manifestSummary(manifest: unknown): string {
  if (!isJsonObject(manifest)) {
    return '—';
  }
  const entries = Object.entries(manifest);
  if (entries.length === 0) {
    return '—';
  }
  return entries
    .map(([key, value]) => {
      if (typeof value === 'string') {
        return `${key}=${value}`;
      }
      if (typeof value === 'number' || typeof value === 'boolean' || value === null) {
        return `${key}=${String(value)}`;
      }
      return `${key}=${JSON.stringify(value)}`;
    })
    .join('，');
}

export function TaskDetailContent({ detail }: TaskDetailContentProps): ReactElement {
  const task = detail.task;
  const metadata = task.metadata ?? {};
  const hasMetadata = Object.values(metadata).some(
    (value) => value !== undefined && value !== null && value !== ''
  );

  const stepColumns: TableProps<StepRunResponse>['columns'] = [
    { title: '步骤', dataIndex: 'stepId', width: 140 },
    {
      title: '处理器',
      dataIndex: 'processor',
      width: 170,
      render: (value: string) => processorLabel(value)
    },
    {
      title: '状态',
      dataIndex: 'status',
      width: 100,
      render: (value: string) => {
        const tag = stepRunStatusTag(value);
        return <Tag color={tag.color}>{tag.label}</Tag>;
      }
    },
    { title: '尝试', dataIndex: 'attempt', width: 70 },
    {
      title: '进度',
      dataIndex: 'progress',
      render: (value: StepRunResponse['progress']) =>
        value?.percent !== null && value?.percent !== undefined
          ? `${Math.round(value.percent)}%${value.message ? ` · ${value.message}` : ''}`
          : value?.message || '—'
    },
    {
      title: '失败原因',
      dataIndex: 'failure',
      render: (value: string | null | undefined) => value || '—'
    }
  ];

  const statusTag = taskStatusTag(task.status);

  return (
    <>
      <Descriptions column={1} size="small" bordered>
        <Descriptions.Item label="任务 ID">
          <Typography.Text copyable>{task.id}</Typography.Text>
        </Descriptions.Item>
        <Descriptions.Item label="工作流">
          {task.workflowId ? (
            <Link to={WORKFLOW_ROUTES.workflowDetail(task.workflowId)}>{task.workflowName}</Link>
          ) : (
            task.workflowName
          )}
        </Descriptions.Item>
        <Descriptions.Item label="触发阶段">{stageLabel(task.stage)}</Descriptions.Item>
        <Descriptions.Item label="状态">
          <Tag color={statusTag.color}>{statusTag.label}</Tag>
        </Descriptions.Item>
        <Descriptions.Item label="进度">
          <div style={{ minWidth: 240 }}>
            <Progress
              percent={taskProgressPercent(task.progress)}
              size="small"
              status={task.status === 'failed' ? 'exception' : undefined}
            />
            <Typography.Text type="secondary">
              {taskProgressPercent(task.progress)}% · {taskProgressSummary(task.progress)}
            </Typography.Text>
          </div>
        </Descriptions.Item>
        <Descriptions.Item label="失败原因">{task.failure || '—'}</Descriptions.Item>
        <Descriptions.Item label="房间 ID">{task.roomId || '—'}</Descriptions.Item>
        <Descriptions.Item label="场次 ID">{task.liveSessionId || '—'}</Descriptions.Item>
        <Descriptions.Item label="分片 ID">{task.recordingSegmentId || '—'}</Descriptions.Item>
        <Descriptions.Item label="创建时间">{formatDateTime(task.createdAt)}</Descriptions.Item>
        <Descriptions.Item label="开始时间">{formatDateTime(task.startedAt)}</Descriptions.Item>
        <Descriptions.Item label="完成时间">{formatDateTime(task.completedAt)}</Descriptions.Item>
        <Descriptions.Item label="输入路径">
          <span style={{ whiteSpace: 'pre-wrap', wordBreak: 'break-all' }}>
            {task.inputs.length > 0 ? task.inputs.join('\n') : '—'}
          </span>
        </Descriptions.Item>
        <Descriptions.Item label="输出路径">
          <span style={{ whiteSpace: 'pre-wrap', wordBreak: 'break-all' }}>
            {task.outputs.length > 0 ? task.outputs.join('\n') : '—'}
          </span>
        </Descriptions.Item>
        {hasMetadata ? (
          <>
            {metadata.streamerId ? (
              <Descriptions.Item label="主播 ID">{metadata.streamerId}</Descriptions.Item>
            ) : null}
            {metadata.streamerName ? (
              <Descriptions.Item label="主播名称">{metadata.streamerName}</Descriptions.Item>
            ) : null}
            {metadata.sessionId ? (
              <Descriptions.Item label="元数据场次 ID">{metadata.sessionId}</Descriptions.Item>
            ) : null}
            {metadata.sessionTitle ? (
              <Descriptions.Item label="直播标题">{metadata.sessionTitle}</Descriptions.Item>
            ) : null}
            {metadata.platform ? (
              <Descriptions.Item label="平台标识">{metadata.platform}</Descriptions.Item>
            ) : null}
            {metadata.sessionStart ? (
              <Descriptions.Item label="场次开始时间">{metadata.sessionStart}</Descriptions.Item>
            ) : null}
            {metadata.recipeId ? (
              <Descriptions.Item label="配方 ID">{metadata.recipeId}</Descriptions.Item>
            ) : null}
            <Descriptions.Item label="配对清单">
              {manifestSummary(metadata.manifest)}
            </Descriptions.Item>
            {metadata.pairedOutputs && metadata.pairedOutputs.length > 0 ? (
              <Descriptions.Item label="配对输出">
                <span style={{ whiteSpace: 'pre-wrap', wordBreak: 'break-all' }}>
                  {metadata.pairedOutputs.join('\n')}
                </span>
              </Descriptions.Item>
            ) : null}
          </>
        ) : null}
      </Descriptions>

      <Typography.Title level={5} style={{ marginTop: 16 }}>
        步骤执行记录
      </Typography.Title>
      <Table<StepRunResponse>
        rowKey="id"
        size="small"
        pagination={false}
        dataSource={detail.steps}
        columns={stepColumns}
        scroll={{ x: 760 }}
        locale={{
          emptyText: <Empty image={Empty.PRESENTED_IMAGE_SIMPLE} description="暂无步骤记录" />
        }}
        expandable={{
          expandedRowRender: (step) => (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8, width: '100%' }}>
              <div>
                <Typography.Text strong>日志</Typography.Text>
                <pre style={{ margin: '4px 0 0', whiteSpace: 'pre-wrap', wordBreak: 'break-all' }}>
                  {step.logs || '—'}
                </pre>
              </div>
              {step.produced.length > 0 ? (
                <Typography.Text type="secondary">
                  产出：{step.produced.join('，')}
                </Typography.Text>
              ) : null}
              {step.skipped.length > 0 ? (
                <Typography.Text type="secondary">
                  跳过：{step.skipped.map((item) => `${item.path}（${item.reason}）`).join('；')}
                </Typography.Text>
              ) : null}
            </div>
          )
        }}
      />
    </>
  );
}
