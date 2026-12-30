import { Table, Typography } from 'antd';
import type { ReactElement } from 'react';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function formatDetailValue(value: unknown): string {
  if (value === null || value === undefined) {
    return '—';
  }
  if (typeof value === 'string') {
    return value;
  }
  if (typeof value === 'number' || typeof value === 'boolean') {
    return String(value);
  }
  return JSON.stringify(value);
}

interface EventDetailsProps {
  details: object;
}

export function EventDetails({ details }: EventDetailsProps): ReactElement {
  const record = details as Record<string, unknown>;
  const processes = Array.isArray(record.processes) ? record.processes.filter(isRecord) : [];
  const processKeys = Array.from(new Set(processes.flatMap((item) => Object.keys(item))));

  return (
    <div>
      {processes.length > 0 && processKeys.length > 0 ? (
        <div style={{ marginBottom: 12 }}>
          <Typography.Text strong>进程列表</Typography.Text>
          <Table<Record<string, unknown>>
            rowKey={(_, index) => String(index ?? 0)}
            size="small"
            pagination={false}
            dataSource={processes}
            scroll={{ x: 'max-content' }}
            columns={processKeys.map((key) => ({
              title: key,
              dataIndex: key,
              key,
              render: (value: unknown) => formatDetailValue(value)
            }))}
          />
        </div>
      ) : null}
      <pre style={{ margin: 0, whiteSpace: 'pre-wrap', wordBreak: 'break-all' }}>
        {JSON.stringify(details, null, 2)}
      </pre>
    </div>
  );
}
