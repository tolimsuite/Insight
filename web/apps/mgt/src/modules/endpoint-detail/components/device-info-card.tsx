import { EditOutlined } from '@ant-design/icons';
import type { EndpointDeviceResponse } from '@insight/api-client';
import { formatDateTime } from '@insight/site-utils';
import { Button, Card, Descriptions, Tag, Typography } from 'antd';
import type { ReactElement } from 'react';

import { deviceStatusLabel } from '@/utils/endpoints';

interface DeviceInfoCardProps {
  device: EndpointDeviceResponse;
  onEdit: () => void;
}

export function DeviceInfoCard({ device, onEdit }: DeviceInfoCardProps): ReactElement {
  const permissionEntries = Object.entries(device.permissions);
  const systemText = `${device.os || '—'}${device.osVersion ? ` ${device.osVersion}` : ''}${device.arch ? ` · ${device.arch}` : ''}`;

  return (
    <Card
      title="设备信息"
      extra={
        <Button icon={<EditOutlined />} onClick={onEdit}>
          编辑
        </Button>
      }
    >
      <Descriptions column={{ xs: 1, sm: 2 }} size="small" colon={false}>
        <Descriptions.Item label="设备名称">{device.name?.trim() || '—'}</Descriptions.Item>
        <Descriptions.Item label="终端编号">{device.deviceNumber?.trim() || '—'}</Descriptions.Item>
        <Descriptions.Item label="设备编号">{device.deviceCode}</Descriptions.Item>
        <Descriptions.Item label="主机名">{device.hostname || '—'}</Descriptions.Item>
        <Descriptions.Item label="设备 UID">
          <Typography.Text copyable style={{ wordBreak: 'break-all' }}>
            {device.deviceUid}
          </Typography.Text>
        </Descriptions.Item>
        <Descriptions.Item label="系统">{systemText}</Descriptions.Item>
        <Descriptions.Item label="本地 IP">{device.localIp || '—'}</Descriptions.Item>
        <Descriptions.Item label="在线状态">
          <Tag color={device.online ? 'success' : 'default'}>
            {device.online ? '在线' : '离线'}
          </Tag>
          <span>{deviceStatusLabel(device.status)}</span>
        </Descriptions.Item>
        <Descriptions.Item label="当前应用">{device.currentApp || '—'}</Descriptions.Item>
        <Descriptions.Item label="当前窗口">{device.currentWindow || '—'}</Descriptions.Item>
        <Descriptions.Item label="当前网址" span={2}>
          {device.currentUrl ? (
            <Typography.Text style={{ wordBreak: 'break-all' }}>{device.currentUrl}</Typography.Text>
          ) : (
            '—'
          )}
        </Descriptions.Item>
        <Descriptions.Item label="采集开关">
          <Tag color={device.captureEnabled ? 'success' : 'default'}>
            {device.captureEnabled ? '已开启' : '已关闭'}
          </Tag>
        </Descriptions.Item>
        <Descriptions.Item label="屏幕录制">
          <Tag color={device.screenRecording ? 'processing' : 'default'}>
            {device.screenRecording ? '录制中' : '未录制'}
          </Tag>
        </Descriptions.Item>
        <Descriptions.Item label="待上传缓存">{device.spoolPending} 条</Descriptions.Item>
        <Descriptions.Item label="Agent 版本">{device.agentVersion || '—'}</Descriptions.Item>
        <Descriptions.Item label="权限" span={2}>
          {permissionEntries.length === 0 ? (
            '—'
          ) : (
            <span style={{ display: 'inline-flex', flexWrap: 'wrap', gap: 4 }}>
              {permissionEntries.map(([key, value]) => (
                <Tag key={key}>{value ? `${key}: ${value}` : key}</Tag>
              ))}
            </span>
          )}
        </Descriptions.Item>
        <Descriptions.Item label="注册时间">{formatDateTime(device.enrolledAt)}</Descriptions.Item>
        <Descriptions.Item label="最近心跳">{formatDateTime(device.lastSeenAt)}</Descriptions.Item>
        <Descriptions.Item label="创建时间">{formatDateTime(device.createdAt)}</Descriptions.Item>
        <Descriptions.Item label="更新时间">{formatDateTime(device.updatedAt)}</Descriptions.Item>
        <Descriptions.Item label="设备 ID" span={2}>
          <Typography.Text copyable style={{ wordBreak: 'break-all' }}>
            {device.id}
          </Typography.Text>
        </Descriptions.Item>
      </Descriptions>
    </Card>
  );
}
