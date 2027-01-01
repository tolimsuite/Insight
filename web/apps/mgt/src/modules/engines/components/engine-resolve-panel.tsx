import type { ResolvedEngineConfigResponse } from '@insight/api-client';
import { formatJson } from '@/utils/json';
import { PLATFORM_OPTIONS } from '@/utils/platforms';
import { getApiErrorMessage } from '@insight/site-utils';
import { Button, Card, Col, Empty, Form, Input, Row, Select, Skeleton, Switch } from 'antd';
import { useCallback, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

interface ResolveFormValues {
  platform?: string;
  roomId?: string;
  template?: string;
  directDownload?: boolean;
}

export function EngineResolvePanel(): ReactElement {
  const [form] = Form.useForm<ResolveFormValues>();
  const [result, setResult] = useState<ResolvedEngineConfigResponse>();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string>();

  const resolve = useCallback(async (): Promise<void> => {
    let values: ResolveFormValues;
    try {
      values = await form.validateFields();
    } catch {
      return;
    }
    setLoading(true);
    try {
      const response = await apiClient.engines.resolveEngineConfig({
        platform: values.platform || undefined,
        roomId: values.roomId?.trim() || undefined,
        template: values.template?.trim() || undefined,
        directDownload: values.directDownload ?? false
      });
      setResult(response.data);
      setError(undefined);
    } catch (reason) {
      setError(getApiErrorMessage(reason, '无法解析引擎配置。'));
    } finally {
      setLoading(false);
    }
  }, [form]);

  useErrorNotification({
    key: 'mgt-engines-resolve-error',
    title: '引擎配置解析失败',
    error,
    onRetry: () => void resolve()
  });

  return (
    <Card title="解析引擎配置">
      <Form form={form} layout="vertical" initialValues={{ directDownload: false }}>
        <Row gutter={16}>
          <Col xs={24} md={6}>
            <Form.Item name="platform" label="平台">
              <Select
                allowClear
                showSearch
                optionFilterProp="label"
                placeholder="不限定平台"
                options={PLATFORM_OPTIONS}
              />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name="roomId" label="房间 ID">
              <Input placeholder="房间 UUID（可选）" />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name="template" label="模板标识">
              <Input placeholder="命名模板（可选）" />
            </Form.Item>
          </Col>
          <Col xs={24} md={3}>
            <Form.Item name="directDownload" label="直链下载" valuePropName="checked">
              <Switch />
            </Form.Item>
          </Col>
          <Col xs={24} md={3}>
            <Form.Item label=" ">
              <Button type="primary" loading={loading} onClick={() => void resolve()}>
                解析配置
              </Button>
            </Form.Item>
          </Col>
        </Row>
      </Form>
      {loading && !result ? (
        <Skeleton active paragraph={{ rows: 8 }} />
      ) : result ? (
        <pre
          style={{
            margin: 0,
            padding: 12,
            overflow: 'auto',
            fontSize: 12,
            lineHeight: 1.5
          }}
        >
          {formatJson(result.config)}
        </pre>
      ) : (
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description="按平台、房间、模板或直链下载范围解析最终生效的引擎配置。"
        />
      )}
    </Card>
  );
}
