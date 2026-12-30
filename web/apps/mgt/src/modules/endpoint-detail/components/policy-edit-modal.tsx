import type { EndpointDeviceResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { App, Col, Form, Input, InputNumber, Modal, Row, Switch } from 'antd';
import { useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';
import { splitListInput } from '@/utils/endpoints';

import { POLICY_TOGGLE_FIELDS, policyFormToRequest, policyToFormValues } from '../model';
import type { PolicyFormValues } from '../model';

interface PolicyEditModalProps {
  open: boolean;
  device: EndpointDeviceResponse;
  onCancel: () => void;
  onSaved: (device: EndpointDeviceResponse) => void;
}

function validateList(maxEntries: number, maxLength: number, label: string) {
  return async (_: unknown, value: string | undefined): Promise<void> => {
    const items = splitListInput(value);
    if (items.length > maxEntries) {
      throw new Error(`${label}最多 ${maxEntries} 项`);
    }
    for (const item of items) {
      if (item.length > maxLength) {
        throw new Error(`${label}每项不能超过 ${maxLength} 个字符`);
      }
    }
  };
}

export function PolicyEditModal({
  open,
  device,
  onCancel,
  onSaved
}: PolicyEditModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<PolicyFormValues>();
  const [submitting, setSubmitting] = useState(false);
  const wasOpen = useRef(false);

  useEffect(() => {
    if (open && !wasOpen.current) {
      form.resetFields();
      form.setFieldsValue(policyToFormValues(device.policy));
    }
    wasOpen.current = open;
  }, [device, form, open]);

  const handleSubmit = async (values: PolicyFormValues): Promise<void> => {
    setSubmitting(true);
    try {
      const response = await apiClient.endpoints.updateEndpointPolicy({
        id: device.id,
        updateEndpointPolicyRequest: policyFormToRequest(values)
      });
      message.success('保护策略已更新');
      onSaved(response.data);
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存保护策略失败，请稍后重试。'));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      title="编辑保护策略"
      width={760}
      okText="保存策略"
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={() => {
        if (!submitting) {
          onCancel();
        }
      }}
      mask={{ closable: !submitting }}
      styles={{ body: { maxHeight: '68vh', overflowY: 'auto' } }}
      destroyOnHidden
    >
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        onFinish={(values) => void handleSubmit(values)}
      >
        <Row gutter={16}>
          {POLICY_TOGGLE_FIELDS.map((field) => (
            <Col xs={24} sm={12} key={field.name}>
              <Form.Item name={field.name} label={field.label} valuePropName="checked">
                <Switch checkedChildren="开启" unCheckedChildren="关闭" />
              </Form.Item>
            </Col>
          ))}
        </Row>
        <Row gutter={16}>
          <Col xs={24} sm={12}>
            <Form.Item
              name="activityIntervalSecs"
              label="活动采样间隔（秒）"
              rules={[
                { required: true, message: '请输入活动采样间隔' },
                { type: 'number', min: 5, max: 3600, message: '请输入 5-3600 之间的整数' }
              ]}
            >
              <InputNumber min={5} max={3600} precision={0} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col xs={24} sm={12}>
            <Form.Item
              name="recordingFrameIntervalSecs"
              label="录像帧间隔（秒）"
              rules={[
                { required: true, message: '请输入录像帧间隔' },
                { type: 'number', min: 2, max: 120, message: '请输入 2-120 之间的整数' }
              ]}
            >
              <InputNumber min={2} max={120} precision={0} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
        </Row>
        <Form.Item
          name="blockedDomains"
          label="阻止访问的域名"
          rules={[{ validator: validateList(256, 253, '阻止访问的域名') }]}
          extra="每行或逗号分隔，支持 example.com（含子域名）和 *.example.com（仅子域名）；最多 256 项。"
        >
          <Input.TextArea rows={3} placeholder="例如 example.com, *.ads.example.com" />
        </Form.Item>
        <Form.Item
          name="allowedDomains"
          label="允许域名（留空表示不启用白名单）"
          rules={[{ validator: validateList(256, 253, '允许域名') }]}
          extra="填写后仅允许匹配的域名访问；每行或逗号分隔，支持 example.com 和 *.example.com；最多 256 项。"
        >
          <Input.TextArea rows={3} placeholder="留空表示不启用白名单" />
        </Form.Item>
        <Form.Item
          name="sensitiveExtensions"
          label="敏感文件扩展名"
          rules={[{ validator: validateList(64, 16, '敏感文件扩展名') }]}
          extra="每行或逗号分隔；扩展名需小写且不带前导点，最多 64 项，每项 1-16 个字符。"
        >
          <Input.TextArea rows={3} placeholder="doc, docx, pdf, xlsx..." />
        </Form.Item>
        <Form.Item
          name="sensitiveKeywords"
          label="敏感关键词"
          rules={[{ validator: validateList(64, 128, '敏感关键词') }]}
          extra="每行或逗号分隔；最多 64 项，每项 1-128 个字符。"
        >
          <Input.TextArea rows={3} placeholder="每行一个关键词" />
        </Form.Item>
        <Form.Item
          name="watchedDirectories"
          label="监控目录"
          rules={[{ validator: validateList(16, 1024, '监控目录') }]}
          extra="每行或逗号分隔；留空使用平台默认目录，最多 16 项。"
        >
          <Input.TextArea rows={3} placeholder="例如 /Users/shared/Documents" />
        </Form.Item>
      </Form>
    </Modal>
  );
}
