import { ArrowLeftOutlined, ReloadOutlined } from '@ant-design/icons';
import type { EndpointDeviceResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { PageContainer } from '@insight/site-ui';
import { Button, Card, Col, Empty, Row, Skeleton, Tabs, Tag } from 'antd';
import { Link, useParams } from '@umijs/max';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { BindDeviceModal } from '@/components/bind-device-modal';
import { useErrorNotification } from '@/components/use-error-notification';
import { useVisibleInterval } from '@/hooks/use-visible-interval';
import { apiClient } from '@/requests';
import { deviceDisplayName, eventKindLabel } from '@/utils/endpoints';

import { BindingCard } from './components/binding-card';
import { CommandsCard } from './components/commands-card';
import { DeviceEditModal } from './components/device-edit-modal';
import { DeviceInfoCard } from './components/device-info-card';
import { EventsTab } from './components/events-tab';
import { PolicyCard } from './components/policy-card';
import { PolicyEditModal } from './components/policy-edit-modal';
import { RecordingsTab } from './components/recordings-tab';
import { EVENT_TAB_KINDS } from './model';

export default function EndpointDetailPage(): ReactElement {
  const params = useParams<{ id?: string }>();
  const id = params.id ?? '';
  const [device, setDevice] = useState<EndpointDeviceResponse>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [editOpen, setEditOpen] = useState(false);
  const [bindOpen, setBindOpen] = useState(false);
  const [policyOpen, setPolicyOpen] = useState(false);
  const requestSeq = useRef(0);

  const load = useCallback(
    async (showSpinner = true): Promise<void> => {
      if (!id) {
        setError('缺少终端 ID。');
        setLoading(false);
        return;
      }
      const seq = ++requestSeq.current;
      if (showSpinner) {
        setLoading(true);
      }
      try {
        const response = await apiClient.endpoints.getEndpointDevice({ id });
        if (seq !== requestSeq.current) {
          return;
        }
        setDevice(response.data);
        setError(undefined);
      } catch (reason) {
        if (seq !== requestSeq.current) {
          return;
        }
        setError(getApiErrorMessage(reason, '无法加载终端详情。'));
      } finally {
        if (seq === requestSeq.current) {
          setLoading(false);
        }
      }
    },
    [id]
  );

  useEffect(() => {
    void load();
  }, [load]);

  useVisibleInterval(
    () => {
      void load(false);
    },
    5_000,
    Boolean(id)
  );

  useErrorNotification({
    key: 'mgt-endpoint-detail-error',
    title: '终端详情加载失败',
    error,
    onRetry: () => void load()
  });

  const applyDevice = useCallback((next: EndpointDeviceResponse): void => {
    requestSeq.current += 1;
    setDevice(next);
    setError(undefined);
    setLoading(false);
  }, []);

  if (loading && !device) {
    return (
      <PageContainer title="终端详情">
        <Card>
          <Skeleton active paragraph={{ rows: 6 }} />
        </Card>
      </PageContainer>
    );
  }

  if (!device) {
    return (
      <PageContainer title="终端详情">
        <Card>
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={error ?? '未找到该终端设备。'}
          >
            <Link to="/endpoints">
              <Button type="primary">返回终端列表</Button>
            </Link>
          </Empty>
        </Card>
      </PageContainer>
    );
  }

  const onlineTag = (
    <Tag color={device.online ? 'success' : 'default'}>{device.online ? '在线' : '离线'}</Tag>
  );
  const subtitleParts = [
    `设备 ${device.deviceCode}`,
    device.deviceNumber?.trim() ? `终端编号 ${device.deviceNumber.trim()}` : '未设置终端编号',
    `最近心跳 ${formatDateTime(device.lastSeenAt)}`
  ];

  return (
    <PageContainer
      title={
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
          {deviceDisplayName(device)}
          {onlineTag}
        </span>
      }
      subTitle={subtitleParts.join(' · ')}
      extra={[
        <Button key="back" icon={<ArrowLeftOutlined />}>
          <Link to="/endpoints">返回列表</Link>
        </Button>,
        <Button key="refresh" icon={<ReloadOutlined />} loading={loading} onClick={() => void load()}>
          刷新
        </Button>
      ]}
    >
      <Row gutter={[16, 16]}>
        <Col xs={24} xl={14}>
          <DeviceInfoCard device={device} onEdit={() => setEditOpen(true)} />
        </Col>
        <Col xs={24} xl={10}>
          <BindingCard binding={device.binding} onEdit={() => setBindOpen(true)} />
        </Col>
      </Row>

      <div style={{ marginTop: 16 }}>
        <PolicyCard
          policy={device.policy}
          revision={device.policyRevision}
          onEdit={() => setPolicyOpen(true)}
        />
      </div>

      <div style={{ marginTop: 16 }}>
        <CommandsCard deviceId={device.id} />
      </div>

      <Card style={{ marginTop: 16 }}>
        <Tabs
          defaultActiveKey="recordings"
          items={[
            {
              key: 'recordings',
              label: '录像回放',
              children: <RecordingsTab deviceId={device.id} />
            },
            ...EVENT_TAB_KINDS.map((kind) => ({
              key: kind,
              label: eventKindLabel(kind),
              children: <EventsTab deviceId={device.id} kind={kind} />
            }))
          ]}
        />
      </Card>

      {editOpen ? (
        <DeviceEditModal
          open
          device={device}
          onCancel={() => setEditOpen(false)}
          onSaved={(next) => {
            applyDevice(next);
            setEditOpen(false);
          }}
        />
      ) : null}
      {bindOpen ? (
        <BindDeviceModal
          open
          device={device}
          onCancel={() => setBindOpen(false)}
          onSuccess={(next) => {
            applyDevice(next);
            setBindOpen(false);
          }}
        />
      ) : null}
      {policyOpen ? (
        <PolicyEditModal
          open
          device={device}
          onCancel={() => setPolicyOpen(false)}
          onSaved={(next) => {
            applyDevice(next);
            setPolicyOpen(false);
          }}
        />
      ) : null}
    </PageContainer>
  );
}
