import { App, Alert, Button, Card, Col, Form, Input, Row, Select, Space, Tag, Typography } from 'antd';
import type { ObjectStorageSettingsResponse } from '@insight/api-client';
import { formatDateTime, getApiErrorMessage } from '@insight/site-utils';
import { useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';

import {
  initialStorageFormValues,
  STORAGE_PROVIDER_OPTIONS,
  storageSettingsRequest
} from '../model';
import type { StorageFormValues, StorageProviderValue } from '../model';

interface StorageSettingsFormProps {
  settings: ObjectStorageSettingsResponse;
  onSaved: (settings: ObjectStorageSettingsResponse) => void;
}

export function StorageSettingsForm({ settings, onSaved }: StorageSettingsFormProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<StorageFormValues>();
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const provider = (Form.useWatch('provider', form) ?? settings.provider) as StorageProviderValue;
  const remote = provider !== 'filesystem';
  const credentialsRequired = remote && !settings.credentialsConfigured;
  const credentialPlaceholder = settings.credentialsConfigured
    ? '已配置，留空保持不变'
    : '请输入凭据';

  useEffect(() => {
    form.setFieldsValue(initialStorageFormValues(settings));
  }, [form, settings]);

  const candidate = async (): Promise<ReturnType<typeof storageSettingsRequest> | undefined> => {
    try {
      const values = await form.validateFields();
      return storageSettingsRequest(values);
    } catch {
      return undefined;
    }
  };

  const handleTest = async (): Promise<void> => {
    const request = await candidate();
    if (!request) {
      return;
    }
    setTesting(true);
    try {
      await apiClient.settings.testObjectStorageConnection({
        objectStorageSettingsRequest: request
      });
      message.success('连接测试成功，临时探针文件已删除。');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '连接测试失败，请检查配置。'));
    } finally {
      setTesting(false);
    }
  };

  const handleSave = async (): Promise<void> => {
    const request = await candidate();
    if (!request) {
      return;
    }
    setSaving(true);
    try {
      const response = await apiClient.settings.updateObjectStorageSettings({
        objectStorageSettingsRequest: request
      });
      message.success('对象存储设置已保存，新录制将使用新配置。');
      onSaved(response.data);
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存对象存储设置失败，请稍后重试。'));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Card
      title="对象存储"
      extra={
        <Space size={8} wrap>
          <Tag
            style={
              settings.source === 'database'
                ? {
                    color: 'var(--insight-accent-text)',
                    background: 'var(--insight-accent-soft)',
                    borderColor: 'var(--insight-accent-border)'
                  }
                : undefined
            }
          >
            {settings.source === 'database' ? '已保存配置' : '环境变量默认'}
          </Tag>
          {settings.updatedAt ? (
            <Typography.Text type="secondary">
              更新于 {formatDateTime(settings.updatedAt)}
            </Typography.Text>
          ) : null}
        </Space>
      }
    >
      <Typography.Paragraph type="secondary">
        配置用于录制分片的上传与回放。保存后新录制使用新配置，已有录像继续使用各自保存时的存储配置；
        提交凭据后不会再次回显。
      </Typography.Paragraph>
      {!settings.credentialKeyConfigured ? (
        <Alert
          type="info"
          showIcon
          style={{ marginBottom: 16 }}
          title="凭据加密密钥未配置，设置暂不可保存"
          description="请设置 INSIGHT_CREDENTIALS__MASTER_KEY（64 位十六进制）并重启服务。"
        />
      ) : null}
      <Form form={form} layout="vertical" onFinish={() => void handleSave()}>
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item
              name="provider"
              label="存储类型"
              rules={[{ required: true, message: '请选择存储类型' }]}
            >
              <Select options={STORAGE_PROVIDER_OPTIONS} />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item
              name="bucket"
              label="Bucket"
              rules={[
                { required: true, whitespace: true, message: '请输入 Bucket 名称' },
                { max: 128, message: 'Bucket 名称不能超过 128 个字符' }
              ]}
            >
              <Input placeholder="例如 insight-segments" maxLength={128} />
            </Form.Item>
          </Col>
        </Row>
        {provider === 'filesystem' ? (
          <Form.Item
            name="root"
            label="存储根目录"
            rules={[{ required: true, whitespace: true, message: '请输入文件系统存储根目录' }]}
            extra="相对路径以服务进程工作目录为基准。"
          >
            <Input placeholder="/data/recordings" />
          </Form.Item>
        ) : (
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item
                name="endpoint"
                label="Endpoint"
                rules={[{ required: true, whitespace: true, message: '请输入对象存储 Endpoint' }]}
              >
                <Input placeholder="https://oss-cn-hangzhou.aliyuncs.com" />
              </Form.Item>
            </Col>
            {provider === 's3' ? (
              <Col xs={24} md={12}>
                <Form.Item
                  name="region"
                  label="Region"
                  rules={[{ required: true, whitespace: true, message: '请输入 S3 Region' }]}
                >
                  <Input placeholder="us-east-1" maxLength={128} />
                </Form.Item>
              </Col>
            ) : null}
          </Row>
        )}
        {remote ? (
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item
                name="accessKeyId"
                label="Access Key ID"
                rules={credentialsRequired ? [{ required: true, message: '请输入 Access Key ID' }] : undefined}
              >
                <Input autoComplete="off" placeholder={credentialPlaceholder} />
              </Form.Item>
            </Col>
            <Col xs={24} md={12}>
              <Form.Item
                name="secretAccessKey"
                label="Secret Access Key"
                rules={credentialsRequired ? [{ required: true, message: '请输入 Secret Access Key' }] : undefined}
              >
                <Input.Password autoComplete="new-password" placeholder={credentialPlaceholder} />
              </Form.Item>
            </Col>
          </Row>
        ) : null}
        <Typography.Paragraph type="secondary" style={{ marginBottom: 16 }}>
          {remote
            ? settings.credentialsConfigured
              ? '已保存凭据；留空将保持当前 Access Key ID 与 Secret Access Key。'
              : '当前还没有已配置的访问凭据。'
            : '文件系统模式不使用访问凭据；切换到云存储时需要填写凭据。'}{' '}
          测试连接会写入、读取并删除一个临时探针文件。
        </Typography.Paragraph>
        <Space wrap>
          <Button
            type="primary"
            loading={saving}
            disabled={testing || !settings.credentialKeyConfigured}
            onClick={() => void handleSave()}
          >
            保存并用于新录制
          </Button>
          <Button loading={testing} disabled={saving} onClick={() => void handleTest()}>
            测试连接
          </Button>
        </Space>
      </Form>
    </Card>
  );
}
