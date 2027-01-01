import type { SavedProxyRequest, SavedProxyResponse } from '@insight/api-client';
import { App, Form, Input, InputNumber, Modal, Select } from 'antd';
import { useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import { PROXY_SCHEME_OPTIONS, proxyFormToRequest, proxyToFormValues } from '../model';
import type { ProxyFormValues } from '../model';

interface ProxyFormModalProps {
  open: boolean;
  proxy?: SavedProxyResponse;
  onCancel: () => void;
  onSubmit: (request: SavedProxyRequest) => Promise<void>;
}

export function ProxyFormModal({
  open,
  proxy,
  onCancel,
  onSubmit
}: ProxyFormModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<ProxyFormValues>();
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue(proxyToFormValues(proxy));
  }, [form, open, proxy]);

  const handleFinish = async (values: ProxyFormValues): Promise<void> => {
    const username = values.username?.trim();
    const password = values.password?.trim();
    if (username && !password && !proxy?.hasPassword) {
      message.error('填写用户名时需要输入密码');
      return;
    }
    if (password && !username && !proxy?.username) {
      message.error('输入密码时需要填写用户名');
      return;
    }
    setSubmitting(true);
    try {
      await onSubmit(proxyFormToRequest(values));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      title={proxy ? '编辑代理' : '新建代理'}
      okText={proxy ? '保存修改' : '创建代理'}
      cancelText="取消"
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={() => {
        if (!submitting) {
          onCancel();
        }
      }}
      destroyOnHidden
    >
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        onFinish={(values) => void handleFinish(values)}
      >
        <Form.Item
          name="name"
          label="代理名称"
          rules={[
            { required: true, whitespace: true, message: '请输入代理名称' },
            { max: 128, message: '代理名称不能超过 128 个字符' }
          ]}
        >
          <Input placeholder="例如 上海出口" maxLength={128} />
        </Form.Item>
        <Form.Item
          name="scheme"
          label="协议"
          rules={[{ required: true, message: '请选择代理协议' }]}
        >
          <Select options={PROXY_SCHEME_OPTIONS} />
        </Form.Item>
        <Form.Item
          name="host"
          label="主机"
          rules={[
            { required: true, whitespace: true, message: '请输入代理主机' },
            { max: 255, message: '主机不能超过 255 个字符' }
          ]}
        >
          <Input placeholder="127.0.0.1（不含协议和路径）" maxLength={255} />
        </Form.Item>
        <Form.Item
          name="port"
          label="端口"
          rules={[{ required: true, message: '请输入端口' }]}
        >
          <InputNumber min={1} max={65535} precision={0} style={{ width: '100%' }} />
        </Form.Item>
        <Form.Item name="username" label="用户名（可选）">
          <Input autoComplete="off" placeholder="代理认证用户名" maxLength={256} />
        </Form.Item>
        <Form.Item
          name="password"
          label="密码（只写）"
          extra={
            proxy?.hasPassword
              ? '已保存密码，留空保持不变；输入新值将覆盖。'
              : '密码不会回显。'
          }
        >
          <Input.Password
            autoComplete="new-password"
            placeholder={proxy?.hasPassword ? '已配置，留空保持不变' : '代理认证密码'}
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
