import { ReloadOutlined } from '@ant-design/icons';
import type { EndpointDeviceResponse, EndpointSummaryResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import {
  Button,
  Card,
  Col,
  Empty,
  Input,
  Row,
  Select,
  Statistic,
  Table,
  Tag,
  Tooltip,
  Typography,
  theme
} from 'antd';
import type { TableProps } from 'antd';
import { Link } from '@umijs/max';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { BindDeviceModal } from '@/components/bind-device-modal';
import { useErrorNotification } from '@/components/use-error-notification';
import { useVisibleInterval } from '@/hooks/use-visible-interval';
import { apiClient } from '@/requests';
import { bindingSummary, deviceStatusLabel } from '@/utils/endpoints';

import { BINDING_FILTER_OPTIONS } from './model';
import type { BindingFilterValue } from './model';

export default function EndpointsPage(): ReactElement {
  const { token } = theme.useToken();
  const [summary, setSummary] = useState<EndpointSummaryResponse>();
  const [summaryLoading, setSummaryLoading] = useState(true);
  const [summaryError, setSummaryError] = useState<string>();
  const [devices, setDevices] = useState<EndpointDeviceResponse[]>([]);
  const [total, setTotal] = useState(0);
  const [listLoading, setListLoading] = useState(true);
  const [listError, setListError] = useState<string>();
  const [page, setPage] = useState(1);
  const [size, setSize] = useState(20);
  const [search, setSearch] = useState('');
  const [bindingKind, setBindingKind] = useState<BindingFilterValue>('all');
  const [bindingDevice, setBindingDevice] = useState<EndpointDeviceResponse>();
  const summarySeq = useRef(0);
  const listSeq = useRef(0);

  const loadSummary = useCallback(async (showSpinner = true): Promise<void> => {
    const seq = ++summarySeq.current;
    if (showSpinner) {
      setSummaryLoading(true);
    }
    try {
      const response = await apiClient.endpoints.getEndpointSummary();
      if (seq !== summarySeq.current) {
        return;
      }
      setSummary(response.data);
      setSummaryError(undefined);
    } catch (reason) {
      if (seq !== summarySeq.current) {
        return;
      }
      setSummaryError(getApiErrorMessage(reason, '无法加载终端汇总数据。'));
    } finally {
      if (seq === summarySeq.current) {
        setSummaryLoading(false);
      }
    }
  }, []);

  const loadList = useCallback(
    async (showSpinner = true): Promise<void> => {
      const seq = ++listSeq.current;
      if (showSpinner) {
        setListLoading(true);
      }
      try {
        const response = await apiClient.endpoints.listEndpointDevices({
          page,
          size,
          bindingKind: bindingKind === 'all' ? undefined : bindingKind,
          search: search.trim() || undefined
        });
        if (seq !== listSeq.current) {
          return;
        }
        setDevices(response.data.items);
        setTotal(response.data.total);
        setListError(undefined);
      } catch (reason) {
        if (seq !== listSeq.current) {
          return;
        }
        setListError(getApiErrorMessage(reason, '无法加载终端列表。'));
      } finally {
        if (seq === listSeq.current) {
          setListLoading(false);
        }
      }
    },
    [bindingKind, page, search, size]
  );

  useEffect(() => {
    void loadSummary();
  }, [loadSummary]);

  useEffect(() => {
    void loadList();
  }, [loadList]);

  useVisibleInterval(() => {
    void loadSummary(false);
  }, 5_000);

  useErrorNotification({
    key: 'mgt-endpoints-summary-error',
    title: '终端汇总加载失败',
    error: summaryError,
    onRetry: () => void loadSummary()
  });
  useErrorNotification({
    key: 'mgt-endpoints-list-error',
    title: '终端列表加载失败',
    error: listError,
    onRetry: () => void loadList()
  });

  const refreshAll = (): void => {
    void loadSummary();
    void loadList();
  };

  const summaryCards = [
    {
      key: 'total',
      title: '终端总数',
      value: summary?.total ?? '—',
      suffix: '台'
    },
    {
      key: 'online',
      title: '在线',
      value: summary?.online ?? '—',
      suffix: '台',
      color: summary && summary.online > 0 ? token.colorSuccess : undefined
    },
    {
      key: 'offline',
      title: '离线',
      value: summary?.offline ?? '—',
      suffix: '台'
    },
    {
      key: 'dlp',
      title: '24 小时 DLP 告警',
      value: summary?.dlpAlertsLast24h ?? '—',
      suffix: '条',
      color: summary && summary.dlpAlertsLast24h > 0 ? token.colorError : undefined
    },
    {
      key: 'commands',
      title: '待下发指令',
      value: summary?.pendingCommands ?? '—',
      suffix: '条'
    }
  ];

  const columns: TableProps<EndpointDeviceResponse>['columns'] = [
    {
      title: '设备编号',
      dataIndex: 'deviceCode',
      width: 130,
      render: (value: string) => <Typography.Text strong>{value}</Typography.Text>
    },
    {
      title: '终端编号',
      dataIndex: 'deviceNumber',
      width: 130,
      render: (value: string | null | undefined) => value?.trim() || '—'
    },
    {
      title: '名称',
      key: 'name',
      width: 160,
      render: (_, device) => (
        <div>
          <div>{device.name?.trim() || '—'}</div>
          {device.hostname ? (
            <Typography.Text type="secondary" style={{ fontSize: 12 }}>
              {device.hostname}
            </Typography.Text>
          ) : null}
        </div>
      )
    },
    {
      title: '绑定',
      key: 'binding',
      width: 210,
      render: (_, device) => {
        const summaryInfo = bindingSummary(device.binding);
        return (
          <div>
            <div>
              <Tag color={summaryInfo.kindColor}>{summaryInfo.kindLabel}</Tag>
              {summaryInfo.kind === 'unbound' ? null : <span>{summaryInfo.primary}</span>}
            </div>
            {summaryInfo.secondary ? (
              <Typography.Text type="secondary" style={{ fontSize: 12 }}>
                {summaryInfo.secondary}
              </Typography.Text>
            ) : null}
          </div>
        );
      }
    },
    {
      title: '系统',
      key: 'os',
      width: 180,
      render: (_, device) => (
        <div>
          <div>{`${device.os || '—'}${device.osVersion ? ` ${device.osVersion}` : ''}`}</div>
          <Typography.Text type="secondary" style={{ fontSize: 12 }}>
            {device.arch || '—'}
          </Typography.Text>
        </div>
      )
    },
    {
      title: '状态',
      key: 'status',
      width: 130,
      render: (_, device) => (
        <div>
          <Tag color={device.online ? 'success' : 'default'}>
            {device.online ? '在线' : '离线'}
          </Tag>
          <Typography.Text type="secondary" style={{ fontSize: 12 }}>
            {deviceStatusLabel(device.status)}
          </Typography.Text>
        </div>
      )
    },
    {
      title: '当前应用',
      key: 'currentApp',
      width: 230,
      render: (_, device) => {
        const text = [device.currentApp, device.currentWindow].filter(Boolean).join(' · ');
        if (!text) {
          return '—';
        }
        return (
          <Tooltip title={text}>
            <span
              style={{
                display: 'block',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap'
              }}
            >
              {text}
            </span>
          </Tooltip>
        );
      }
    },
    {
      title: '最近心跳',
      dataIndex: 'lastSeenAt',
      width: 170,
      render: (value: string | null | undefined) => formatDateTime(value)
    },
    {
      title: '操作',
      key: 'actions',
      width: 140,
      fixed: 'right',
      render: (_, device) => (
        <span style={{ display: 'inline-flex', gap: 4 }}>
          <Link to={`/endpoints/${device.id}`}>查看详情</Link>
          <Button type="link" size="small" onClick={() => setBindingDevice(device)}>
            绑定
          </Button>
        </span>
      )
    }
  ];

  return (
    <PageContainer
      title="终端管理"
      subTitle="管理已接入的员工终端设备与绑定关系"
      extra={
        <Button
          icon={<ReloadOutlined />}
          loading={listLoading || summaryLoading}
          onClick={refreshAll}
        >
          刷新
        </Button>
      }
    >
      <Row gutter={[16, 16]}>
        {summaryCards.map((item) => (
          <Col key={item.key} flex="1 1 170px">
            <Card loading={summary === undefined && summaryLoading}>
              <Statistic
                title={item.title}
                value={item.value}
                suffix={item.suffix}
                styles={item.color ? { content: { color: item.color } } : undefined}
              />
            </Card>
          </Col>
        ))}
      </Row>

      <Card style={{ marginTop: 16 }}>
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
          <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 12 }}>
            <Input.Search
              allowClear
              placeholder="搜索设备编号、终端编号、名称、员工或直播间"
              style={{ width: 'min(360px, 100%)' }}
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
            <Select
              value={bindingKind}
              options={BINDING_FILTER_OPTIONS}
              style={{ width: 140 }}
              onChange={(value) => {
                setBindingKind(value);
                setPage(1);
              }}
            />
          </div>
          <Button icon={<ReloadOutlined />} loading={listLoading} onClick={() => void loadList()}>
            刷新列表
          </Button>
        </div>
        <Table<EndpointDeviceResponse>
          rowKey="id"
          loading={listLoading}
          columns={columns}
          dataSource={devices}
          scroll={{ x: 1420 }}
          locale={{
            emptyText: (
              <Empty
                image={Empty.PRESENTED_IMAGE_SIMPLE}
                description={
                  search || bindingKind !== 'all'
                    ? '没有符合条件的终端设备'
                    : '还没有终端设备接入。'
                }
              />
            )
          }}
          pagination={{
            current: page,
            pageSize: size,
            total,
            showSizeChanger: true,
            showTotal: (value) => `共 ${value} 台终端`,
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

      {bindingDevice ? (
        <BindDeviceModal
          open
          device={bindingDevice}
          onCancel={() => setBindingDevice(undefined)}
          onSuccess={() => {
            setBindingDevice(undefined);
            void loadList(false);
            void loadSummary(false);
          }}
        />
      ) : null}
    </PageContainer>
  );
}
