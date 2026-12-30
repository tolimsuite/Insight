import type { EndpointDeviceResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { App, Form, Input, Modal } from 'antd';
import { useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';

interface DeviceEditModalProps {
  open: boolean;
  device: EndpointDeviceResponse;
  onCancel: () => void;
  onSaved: (device: EndpointDeviceResponse) => void;
}

interface DeviceEditFormValues {
  name?: string;
  deviceNumber?: string;
}

export function DeviceEditModal({
  open,
  device,
  onCancel,
  onSaved
}: DeviceEditModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<DeviceEditFormValues>();
  const [submitting, setSubmitting] = useState(false);
  const wasOpen = useRef(false);

  useEffect(() => {
    if (open && !wasOpen.current) {
      form.resetFields();
      form.setFieldsValue({
        name: device.name ?? '',
        deviceNumber: device.deviceNumber ?? ''
      });
    }
    wasOpen.current = open;
  }, [device, form, open]);

  const handleSubmit = async (values: DeviceEditFormValues): Promise<void> => {
    setSubmitting(true);
    try {
      const response = await apiClient.endpoints.updateEndpointDevice({
        id: device.id,
        updateEndpointDeviceRequest: {
          name: values.name?.trim() || null,
          deviceNumber: values.deviceNumber?.trim() || null
        }
      });
      message.success('设备信息已更新');
      onSaved(response.data);
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存设备信息失败，请稍后重试。'));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      title="编辑设备信息"
      okText="保存修改"
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={() => {
        if (!submitting) {
          onCancel();
        }
      }}
      mask={{ closable: !submitting }}
      destroyOnHidden
    >
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        onFinish={(values) => void handleSubmit(values)}
      >
        <Form.Item
          name="name"
          label="设备名称"
          rules={[{ max: 64, message: '设备名称不能超过 64 个字符' }]}
          extra="留空将清除显示名称。"
        >
          <Input placeholder="例如 前台收银机" maxLength={64} allowClear />
        </Form.Item>
        <Form.Item
          name="deviceNumber"
          label="终端编号"
          rules={[{ max: 64, message: '终端编号不能超过 64 个字符' }]}
          extra="终端编号全局唯一，留空将清除编号。"
        >
          <Input placeholder="例如 PC-001" maxLength={64} allowClear />
        </Form.Item>
      </Form>
    </Modal>
  );
}
