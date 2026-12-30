import type { BindingResponse } from '@insight/api-client';
import { Button, Card, Descriptions, Tag, Typography } from 'antd';
import type { ReactElement } from 'react';

import { bindingSummary, platformLabel } from '@/utils/endpoints';

interface BindingCardProps {
  binding: BindingResponse;
  onEdit: () => void;
}

export function BindingCard({ binding, onEdit }: BindingCardProps): ReactElement {
  const summary = bindingSummary(binding);
  return (
    <Card
      title="绑定关系"
      extra={
        <Button onClick={onEdit}>
          {binding.kind === 'unbound' ? '绑定' : '修改绑定'}
        </Button>
      }
    >
      <Descriptions column={1} size="small" colon={false}>
        <Descriptions.Item label="绑定对象">
          <Tag color={summary.kindColor}>{summary.kindLabel}</Tag>
          {binding.kind === 'unbound' ? (
            <Typography.Text type="secondary">该终端尚未绑定员工或直播间</Typography.Text>
          ) : (
            <span>{summary.primary}</span>
          )}
        </Descriptions.Item>
        {binding.kind === 'employee' && binding.employee ? (
          <>
            <Descriptions.Item label="工号">{binding.employee.employeeNumber}</Descriptions.Item>
            <Descriptions.Item label="部门">
              {binding.employee.department?.trim() || '—'}
            </Descriptions.Item>
          </>
        ) : null}
        {binding.kind === 'room' && binding.room ? (
          <>
            <Descriptions.Item label="平台">
              {platformLabel(binding.room.platform)}
            </Descriptions.Item>
            <Descriptions.Item label="房间号">{binding.room.platformRoomId}</Descriptions.Item>
          </>
        ) : null}
      </Descriptions>
    </Card>
  );
}
