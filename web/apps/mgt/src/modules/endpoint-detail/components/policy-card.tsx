import { EditOutlined } from '@ant-design/icons';
import type { EndpointPolicyResponse } from '@insight/api-client';
import { Button, Card, Descriptions, Space, Tag, Typography } from 'antd';
import type { ReactElement, ReactNode } from 'react';

interface PolicyCardProps {
  policy: EndpointPolicyResponse;
  revision: number;
  onEdit: () => void;
}

function boolTag(enabled: boolean, enabledText = '开启', disabledText = '关闭'): ReactNode {
  return (
    <Tag color={enabled ? 'success' : 'default'}>
      {enabled ? enabledText : disabledText}
    </Tag>
  );
}

function listTags(values: string[], emptyText = '—'): ReactNode {
  if (values.length === 0) {
    return emptyText;
  }
  return (
    <span style={{ display: 'inline-flex', flexWrap: 'wrap', gap: 4 }}>
      {values.map((value, index) => (
        <Tag key={`${value}-${index}`} style={{ marginInlineEnd: 0 }}>
          {value}
        </Tag>
      ))}
    </span>
  );
}

export function PolicyCard({ policy, revision, onEdit }: PolicyCardProps): ReactElement {
  return (
    <Card
      title="保护策略"
      extra={
        <Space size={12}>
          <Typography.Text type="secondary">策略版本 v{revision}</Typography.Text>
          <Button icon={<EditOutlined />} onClick={onEdit}>
            编辑策略
          </Button>
        </Space>
      }
    >
      <Descriptions column={{ xs: 1, sm: 2, xl: 3 }} size="small" colon={false}>
        <Descriptions.Item label="采集开关">{boolTag(policy.captureEnabled)}</Descriptions.Item>
        <Descriptions.Item label="活动采集">
          {boolTag(policy.activityEnabled)}
          <Typography.Text type="secondary"> 每 {policy.activityIntervalSecs} 秒</Typography.Text>
        </Descriptions.Item>
        <Descriptions.Item label="进程跟踪">{boolTag(policy.processTrackingEnabled)}</Descriptions.Item>
        <Descriptions.Item label="沟通跟踪">
          {boolTag(policy.communicationTrackingEnabled)}
        </Descriptions.Item>
        <Descriptions.Item label="上网跟踪">
          {boolTag(policy.internetTrackingEnabled)}
        </Descriptions.Item>
        <Descriptions.Item label="按域名阻断访问策略">
          {boolTag(policy.domainPolicyEnabled)}
        </Descriptions.Item>
        <Descriptions.Item label="阻止访问的域名">
          {listTags(policy.blockedDomains)}
        </Descriptions.Item>
        <Descriptions.Item label="允许域名">
          {listTags(policy.allowedDomains, '未配置（不启用白名单）')}
        </Descriptions.Item>
        <Descriptions.Item label="屏幕录像">
          {boolTag(policy.screenRecordingEnabled)}
          <Typography.Text type="secondary">
            {' '}
            帧间隔 {policy.recordingFrameIntervalSecs} 秒
          </Typography.Text>
        </Descriptions.Item>
        <Descriptions.Item label="数据防泄密">
          {boolTag(policy.dlpEnabled)}
        </Descriptions.Item>
        <Descriptions.Item label="剪贴板防泄密">
          {boolTag(policy.clipboardDlpEnabled)}
        </Descriptions.Item>
        <Descriptions.Item label="拦截敏感剪贴板">
          {boolTag(policy.blockSensitiveClipboard)}
        </Descriptions.Item>
        <Descriptions.Item label="远程协助">
          {boolTag(policy.remoteAssistanceEnabled)}
        </Descriptions.Item>
        <Descriptions.Item label="敏感扩展名">
          {listTags(policy.sensitiveExtensions)}
        </Descriptions.Item>
        <Descriptions.Item label="敏感关键词">
          {listTags(policy.sensitiveKeywords)}
        </Descriptions.Item>
        <Descriptions.Item label="监控目录">
          {listTags(policy.watchedDirectories, '平台默认目录')}
        </Descriptions.Item>
      </Descriptions>
    </Card>
  );
}
