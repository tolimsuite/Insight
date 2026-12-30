import { ReloadOutlined } from '@ant-design/icons';
import type { EmployeeListResponse, EmployeeResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { Button, Card, Empty, Input, Table, Tag, Tooltip, Typography } from 'antd';
import type { TableProps } from 'antd';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { employeeStatusTag } from './model';

export default function EmployeesPage(): ReactElement {
  const [data, setData] = useState<EmployeeListResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [search, setSearch] = useState('');
  const seqRef = useRef(0);

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      const seq = ++seqRef.current;
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.employees.listEmployees({
          page,
          size,
          search: search.trim() || undefined
        });
        if (seq !== seqRef.current) {
          return;
        }
        setData(response.data);
        setError(undefined);
      } catch (reason) {
        if (seq !== seqRef.current) {
          return;
        }
        setError(getApiErrorMessage(reason, '无法加载员工列表。'));
      } finally {
        if (seq === seqRef.current) {
          setLoading(false);
        }
      }
    },
    [page, search, size]
  );

  useEffect(() => {
    void load();
  }, [load]);

  useErrorNotification({
    key: 'mgt-employees-error',
    title: '员工列表加载失败',
    error,
    onRetry: () => void load()
  });

  const columns: TableProps<EmployeeResponse>['columns'] = [
    {
      title: '工号/用户名',
      dataIndex: 'employeeNumber',
      width: 170,
      render: (value: string, employee) => (
        <Tooltip title={`BrainID ID：${employee.brainidUserId}`}>
          <Typography.Text strong>{value}</Typography.Text>
        </Tooltip>
      )
    },
    {
      title: '姓名',
      dataIndex: 'name',
      width: 140
    },
    {
      title: '部门/组织',
      dataIndex: 'department',
      width: 180,
      render: (value: string | null | undefined) => value?.trim() || '—'
    },
    {
      title: '邮箱',
      dataIndex: 'email',
      width: 200,
      render: (value: string | null | undefined) => value?.trim() || '—'
    },
    {
      title: '手机',
      dataIndex: 'phone',
      width: 140,
      render: (value: string | null | undefined) => value?.trim() || '—'
    },
    {
      title: '状态',
      dataIndex: 'status',
      width: 100,
      render: (value: string | null | undefined) => {
        const tag = employeeStatusTag(value);
        return <Tag color={tag.color}>{tag.label}</Tag>;
      }
    },
    {
      title: '更新时间',
      dataIndex: 'updatedAt',
      width: 180,
      render: (value: string, employee) => (
        <Tooltip title={`创建时间：${formatDateTime(employee.createdAt)}`}>
          {formatDateTime(value)}
        </Tooltip>
      )
    }
  ];

  return (
    <PageContainer
      title="员工管理"
      subTitle="员工数据实时读取自 BrainID 用户目录，仅用于终端绑定"
    >
      <Card>
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            gap: 12,
            marginBottom: 16
          }}
        >
          <Input.Search
            allowClear
            placeholder="搜索工号、姓名或部门"
            style={{ width: 'min(320px, 100%)' }}
            onSearch={(value) => {
              setSearch(value.trim());
              setPage(1);
            }}
            onChange={(event) => {
              if (event.target.value === '') {
                setSearch('');
                setPage(1);
              }
            }}
          />
          <Button icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
            刷新
          </Button>
        </div>
        <Table<EmployeeResponse>
          rowKey="id"
          loading={loading}
          columns={columns}
          dataSource={data?.items ?? []}
          scroll={{ x: 1180 }}
          locale={{
            emptyText: (
              <Empty
                image={Empty.PRESENTED_IMAGE_SIMPLE}
                description={search ? '没有匹配的员工' : 'BrainID 用户目录中暂无员工'}
              />
            )
          }}
          pagination={{
            current: page,
            pageSize: size,
            total: data?.total ?? 0,
            showSizeChanger: true,
            showTotal: (value) => `共 ${value} 名员工`,
            onChange: (nextPage, nextSize) => {
              if (nextSize !== size) {
                setSize(nextSize);
                setPage(1);
              } else {
                setPage(nextPage);
              }
            }
          }}
        />
      </Card>
    </PageContainer>
  );
}
