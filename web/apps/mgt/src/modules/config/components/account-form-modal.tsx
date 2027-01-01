import type {
  PlatformAccountRequest,
  PlatformAccountResponse,
  SavedProxyResponse
} from '@insight/api-client';
import { PLATFORM_OPTIONS } from '@/utils/platforms';
import { App, Checkbox, Col, Form, Input, InputNumber, Modal, Row, Select, Switch } from 'antd';
import { useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import {
  PROXY_ROUTE_MODE_OPTIONS,
  accountFormToRequest,
  accountToFormValues
} from '../model';
import type { AccountFormValues } from '../model';

interface AccountFormModalProps {
  open: boolean;
  account?: PlatformAccountResponse;
  proxies: SavedProxyResponse[];
  onCancel: () => void;
  onSubmit: (request: PlatformAccountRequest) => Promise<void>;
}

export function AccountFormModal({
  open,
  account,
  proxies,
  onCancel,
  onSubmit
}: AccountFormModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<AccountFormValues>();
  const [submitting, setSubmitting] = useState(false);
  const proxyRouteMode = Form.useWatch('proxyRouteMode', form);

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue(accountToFormValues(account));
  }, [form, open, account]);

  const handleFinish = async (values: AccountFormValues): Promise<void> => {
    const built = accountFormToRequest(values);
    if (!built.ok) {
      message.error(built.error);
      return;
    }
    setSubmitting(true);
    try {
      await onSubmit(built.value);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      title={account ? '编辑平台账号' : '新建平台账号'}
      okText={account ? '保存修改' : '创建账号'}
      cancelText="取消"
      width={760}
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
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item
              name="platform"
              label="平台"
              rules={[{ required: true, message: '请选择平台' }]}
            >
              <Select showSearch optionFilterProp="label" options={PLATFORM_OPTIONS} />
            </Form.Item>
          </Col>
          <Col xs={24} md={12}>
            <Form.Item
              name="name"
              label="账号名称"
              rules={[
                { required: true, whitespace: true, message: '请输入账号名称' },
                { max: 200, message: '账号名称不能超过 200 个字符' }
              ]}
            >
              <Input placeholder="例如 抖音主账号" maxLength={200} />
            </Form.Item>
          </Col>
        </Row>
        <Row gutter={16}>
          <Col xs={24} md={8}>
            <Form.Item name="enabled" label="启用账号" valuePropName="checked">
              <Switch />
            </Form.Item>
          </Col>
          <Col xs={24} md={8}>
            <Form.Item name="priority" label="优先级" extra="数值越大越优先">
              <InputNumber precision={0} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
        </Row>

        <Form.Item label="用途">
          <Row gutter={16}>
            <Col>
              <Form.Item name="usePurposeCheck" valuePropName="checked" noStyle>
                <Checkbox>开播检查 / 流地址</Checkbox>
              </Form.Item>
            </Col>
            <Col>
              <Form.Item name="usePurposeRecord" valuePropName="checked" noStyle>
                <Checkbox>录制与回放</Checkbox>
              </Form.Item>
            </Col>
            <Col>
              <Form.Item name="usePurposeDanmaku" valuePropName="checked" noStyle>
                <Checkbox>弹幕采集</Checkbox>
              </Form.Item>
            </Col>
          </Row>
        </Form.Item>

        <Form.Item
          name="proxyRouteMode"
          label="代理路由"
          rules={[{ required: true, message: '请选择代理路由' }]}
        >
          <Select options={PROXY_ROUTE_MODE_OPTIONS} />
        </Form.Item>
        {proxyRouteMode === 'saved' ? (
          <Form.Item
            name="proxyRouteSavedId"
            label="已保存代理"
            rules={[{ required: true, message: '请选择已保存代理' }]}
          >
            <Select
              showSearch
              optionFilterProp="label"
              placeholder="选择代理"
              options={proxies.map((proxy) => ({
                value: proxy.id,
                label: `${proxy.name}（${proxy.scheme}://${proxy.host}:${proxy.port}）`
              }))}
            />
          </Form.Item>
        ) : null}

        <Form.Item
          name="cookie"
          label="Cookie（只写）"
          extra="密钥不会回显；留空保持已有值，输入新值将覆盖。"
        >
          <Input.TextArea
            rows={2}
            autoComplete="off"
            placeholder={account?.hasCookie ? 'Cookie 已配置，留空保持不变' : 'Cookie（可选）'}
          />
        </Form.Item>
        <Form.Item name="token" label="Token（只写）">
          <Input.Password
            autoComplete="new-password"
            placeholder={account?.hasToken ? 'Token 已配置，留空保持不变' : 'Token（可选）'}
          />
        </Form.Item>
        <Form.Item name="refreshToken" label="刷新令牌（只写）">
          <Input.Password
            autoComplete="new-password"
            placeholder={
              account?.hasRefreshToken ? '刷新令牌已配置，留空保持不变' : '刷新令牌（可选）'
            }
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
