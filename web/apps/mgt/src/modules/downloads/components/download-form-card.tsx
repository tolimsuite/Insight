import { DownloadOutlined } from '@ant-design/icons';
import { getApiErrorMessage } from '@insight/site-utils';
import { PLATFORM_OPTIONS } from '@/utils/platforms';
import { App, Button, Card, Col, Form, Input, InputNumber, Row, Select } from 'antd';
import { useState } from 'react';
import type { ReactElement } from 'react';

import { KeyValueFormList } from '@/components/form-lists';
import { apiClient } from '@/requests';

import {
  DEFAULT_DOWNLOAD_FORM_VALUES,
  ENGINE_OPTIONS,
  PROTOCOL_OPTIONS,
  RAW_MODE_OPTIONS,
  directDownloadFormToRequest
} from '../model';
import type { DirectDownloadFormValues } from '../model';

interface DownloadFormCardProps {
  onCreated: () => void;
}

export function DownloadFormCard({ onCreated }: DownloadFormCardProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<DirectDownloadFormValues>();
  const [submitting, setSubmitting] = useState(false);

  const handleFinish = async (values: DirectDownloadFormValues): Promise<void> => {
    const built = directDownloadFormToRequest(values);
    if (!built.ok) {
      message.error(built.error);
      return;
    }
    setSubmitting(true);
    try {
      const response = await apiClient.engines.createDirectDownload({
        directDownloadCreateRequest: built.value
      });
      message.success(`下载任务已创建（${response.data.id}）`);
      form.resetFields();
      onCreated();
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '创建下载任务失败，请稍后重试。'));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Card title="新建下载任务">
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        initialValues={DEFAULT_DOWNLOAD_FORM_VALUES}
        onFinish={(values) => void handleFinish(values)}
      >
        <Form.Item
          name="url"
          label="媒体链接"
          rules={[
            { required: true, whitespace: true, message: '请输入下载链接' },
            {
              pattern: /^https?:\/\//i,
              message: '请输入 http:// 或 https:// 开头的链接'
            }
          ]}
        >
          <Input placeholder="https://example.com/live/stream.m3u8" autoComplete="off" />
        </Form.Item>
        <Row gutter={16}>
          <Col xs={24} md={6}>
            <Form.Item name="protocol" label="协议">
              <Select allowClear placeholder="自动探测" options={PROTOCOL_OPTIONS} />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name="engine" label="引擎">
              <Select allowClear placeholder="跟随配置" options={ENGINE_OPTIONS} />
            </Form.Item>
          </Col>
          <Col xs={12} md={6}>
            <Form.Item name="maxRetries" label="最大重试次数">
              <InputNumber min={0} max={100} precision={0} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col xs={12} md={6}>
            <Form.Item name="rawMode" label="原始模式">
              <Select allowClear placeholder="跟随配置" options={RAW_MODE_OPTIONS} />
            </Form.Item>
          </Col>
        </Row>
        <Form.Item name="alternateUrls" label="备用链接（可选）" extra="每行一个备用 CDN 链接。">
          <Input.TextArea rows={2} placeholder="https://cdn2.example.com/stream.m3u8" />
        </Form.Item>
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item name="refreshUrl" label="刷新地址（可选）">
              <Input placeholder="链接过期时用于重新获取播放地址" />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name="streamer" label="主播名称（可选）">
              <Input placeholder="用于输出模板变量" />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name="title" label="直播标题（可选）">
              <Input placeholder="用于输出模板变量" />
            </Form.Item>
          </Col>
        </Row>
        <Row gutter={16}>
          <Col xs={24} md={6}>
            <Form.Item name="platform" label="平台标签（可选）">
              <Select allowClear showSearch optionFilterProp="label" options={PLATFORM_OPTIONS} />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name="template" label="命名模板（可选）">
              <Input placeholder="模板标识" />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name="outputTemplate" label="输出路径模板（可选）">
              <Input placeholder="{platform}/{streamer}/{title}" />
            </Form.Item>
          </Col>
          <Col xs={24} md={6}>
            <Form.Item name="proxy" label="代理 URL（可选）">
              <Input placeholder="http://127.0.0.1:7890" />
            </Form.Item>
          </Col>
        </Row>
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item label="请求头（可选）" style={{ marginBottom: 8 }}>
              <KeyValueFormList
                name="headers"
                addLabel="添加请求头"
                keyPlaceholder="Header 名称，如 Referer"
                valuePlaceholder="Header 值"
                emptyText="未设置自定义请求头"
              />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item name="cookies" label="Cookie（可选）">
              <Input.TextArea rows={3} placeholder="key=value; other=value" />
            </Form.Item>
          </Col>
        </Row>
        <Button type="primary" htmlType="submit" icon={<DownloadOutlined />} loading={submitting}>
          加入下载队列
        </Button>
      </Form>
    </Card>
  );
}
