import type { ConfigTemplateResponse, EffectiveConfigResponse } from '@insight/api-client';
import { formatJson } from '@/utils/json';
import { PLATFORM_OPTIONS } from '@/utils/platforms';
import { getApiErrorMessage } from '@insight/site-utils';
import { Button, Card, Col, Empty, Form, Input, Row, Select, Skeleton } from 'antd';
import { useCallback, useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

interface EffectiveQueryValues {
  platform?: string;
  roomId?: string;
  templateId?: string;
}

export function EffectiveConfigPanel(): ReactElement {
  const [form] = Form.useForm<EffectiveQueryValues>();
  const [templates, setTemplates] = useState<ConfigTemplateResponse[]>([]);
  const [templatesError, setTemplatesError] = useState<string>();
  const [result, setResult] = useState<EffectiveConfigResponse>();
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const response = await apiClient.configuration.listConfigTemplates({
          page: 1,
          size: 100
        });
        if (!cancelled) {
          setTemplates(response.data.items);
          setTemplatesError(undefined);
        }
      } catch (reason) {
        if (!cancelled) {
          setTemplatesError(getApiErrorMessage(reason, '无法加载模板列表。'));
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  const resolve = useCallback(async (): Promise<void> => {
    let values: EffectiveQueryValues;
    try {
      values = await form.validateFields();
    } catch {
      return;
    }
    setLoading(true);
    try {
      const response = await apiClient.configuration.getEffectiveConfig({
        platform: values.platform || undefined,
        roomId: values.roomId?.trim() || undefined,
        templateId: values.templateId || undefined
      });
      setResult(response.data);
      setError(undefined);
    } catch (reason) {
      setError(getApiErrorMessage(reason, '无法解析生效配置。'));
    } finally {
      setLoading(false);
    }
  }, [form]);

  useErrorNotification({
    key: 'mgt-config-effective-error',
    title: '生效配置解析失败',
    error,
    onRetry: () => void resolve()
  });
  useErrorNotification({
    key: 'mgt-config-effective-templates-error',
    title: '模板选项加载失败',
    error: templatesError,
    type: 'warning'
  });

  return (
    <Card title="生效配置预览">
      <Form form={form} layout="vertical">
        <Row gutter={16}>
          <Col xs={24} md={6}>
            <Form.Item name="platform" label="平台">
              <Select
                allowClear
                showSearch
                optionFilterProp="label"
                placeholder="默认 douyin"
                options={PLATFORM_OPTIONS}
              />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name="roomId" label="房间 ID（可选）">
              <Input placeholder="房间 UUID" />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name="templateId" label="模板（可选）">
              <Select
                allowClear
                showSearch
                optionFilterProp="label"
                placeholder="直接叠加模板"
                options={templates.map((template) => ({
                  value: template.id,
                  label: template.name
                }))}
              />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item label=" ">
              <Button type="primary" loading={loading} onClick={() => void resolve()}>
                解析生效配置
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
            padding: 16,
            borderRadius: 8,
            overflow: 'auto',
            fontSize: 12,
            lineHeight: 1.5
          }}
        >
          {formatJson(result)}
        </pre>
      ) : (
        <Empty
          image={Empty.PRESENTED_IMAGE_SIMPLE}
          description="选择平台、房间或模板后点击解析，查看最终生效配置。"
        />
      )}
    </Card>
  );
}
