import type { NotificationChannelRequest, NotificationChannelResponse } from '@insight/api-client';
import {
  App,
  Button,
  Col,
  Form,
  Input,
  InputNumber,
  Modal,
  Row,
  Select,
  Switch,
  Typography
} from 'antd';
import { useEffect, useState } from 'react';
import type { ReactElement } from 'react';

import {
  CATEGORY_OPTIONS,
  CHANNEL_KIND_OPTIONS,
  DINGTALK_FORMAT_OPTIONS,
  EMAIL_TLS_OPTIONS,
  EVENT_KIND_OPTIONS,
  LANGUAGE_OPTIONS,
  PROXY_KIND_OPTIONS,
  channelFormToRequest,
  channelToFormValues
} from '../model';
import type { ChannelFormValues, NotificationChannelKind } from '../model';

interface ChannelFormModalProps {
  open: boolean;
  channel?: NotificationChannelResponse;
  onCancel: () => void;
  onSubmit: (request: NotificationChannelRequest) => Promise<void>;
}

const TIMEOUT_INPUT_PROPS = { min: 1, precision: 0, style: { width: '100%' as const } };
const HEADER_VALUE_PLACEHOLDER = '值（编辑已有请求头时留空保持不变）';

export function ChannelFormModal({
  open,
  channel,
  onCancel,
  onSubmit
}: ChannelFormModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<ChannelFormValues>();
  const [submitting, setSubmitting] = useState(false);
  const kindValue = Form.useWatch('kind', form);
  const proxyKind = Form.useWatch('proxyKind', form) ?? 'inherit';
  const authType = Form.useWatch('webhookAuthType', form);
  const kind: NotificationChannelKind =
    kindValue ?? (channel?.kind as NotificationChannelKind | undefined) ?? 'webhook';

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue(channelToFormValues(channel));
  }, [form, open, channel]);

  const handleFinish = async (values: ChannelFormValues): Promise<void> => {
    const built = channelFormToRequest(values, channel);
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

  const webhookConfig = channel?.config.type === 'webhook' ? channel.config : undefined;
  const emailConfig = channel?.config.type === 'email' ? channel.config : undefined;
  const feishuConfig = channel?.config.type === 'feishu' ? channel.config : undefined;
  const dingtalkConfig = channel?.config.type === 'dingtalk' ? channel.config : undefined;
  const existingAuthConfigured = Boolean(webhookConfig?.authConfigured);
  const existingProxyExplicit =
    (webhookConfig && webhookConfig.proxy.kind === 'explicit') ||
    (feishuConfig && feishuConfig.proxy.kind === 'explicit') ||
    (dingtalkConfig && dingtalkConfig.proxy.kind === 'explicit');
  const authOptions = existingAuthConfigured
    ? [
        { label: '保持现有认证', value: 'keep' },
        { label: 'Bearer Token', value: 'bearer' },
        { label: 'Basic 认证', value: 'basic' },
        { label: '自定义认证 Header', value: 'header' }
      ]
    : [
        { label: '无认证', value: 'none' },
        { label: 'Bearer Token', value: 'bearer' },
        { label: 'Basic 认证', value: 'basic' },
        { label: '自定义认证 Header', value: 'header' }
      ];

  return (
    <Modal
      open={open}
      title={channel ? '编辑通知渠道' : '新建通知渠道'}
      okText={channel ? '保存修改' : '创建渠道'}
      cancelText="取消"
      width={860}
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
          <Col xs={24} md={10}>
            <Form.Item
              name="name"
              label="渠道名称"
              rules={[
                { required: true, whitespace: true, message: '请输入渠道名称' },
                { max: 200, message: '渠道名称不能超过 200 个字符' }
              ]}
            >
              <Input placeholder="例如 运维钉钉群" maxLength={200} />
            </Form.Item>
          </Col>
          <Col xs={24} md={7}>
            <Form.Item
              name="kind"
              label="渠道类型"
              rules={[{ required: true, message: '请选择渠道类型' }]}
              extra={channel ? '渠道类型创建后不可修改。' : undefined}
            >
              <Select options={CHANNEL_KIND_OPTIONS} disabled={Boolean(channel)} />
            </Form.Item>
          </Col>
          <Col xs={24} md={7}>
            <Form.Item name="enabled" label="启用渠道" valuePropName="checked">
              <Switch />
            </Form.Item>
          </Col>
        </Row>
        <Row gutter={16}>
          <Col xs={24} md={8}>
            <Form.Item
              name="minPriority"
              label="最低通知优先级"
              extra="0–10，低于阈值的通知不会发送。"
              rules={[{ required: true, message: '请输入最低优先级' }]}
            >
              <InputNumber min={0} max={10} precision={0} style={{ width: '100%' }} />
            </Form.Item>
          </Col>
          <Col xs={24} md={8}>
            <Form.Item name="language" label="渲染语言">
              <Select options={LANGUAGE_OPTIONS} />
            </Form.Item>
          </Col>
        </Row>

        {kind === 'webhook' ? (
          <>
            <Form.Item
              name="webhookUrl"
              label="Webhook URL"
              extra="URL 保存后不会回显。"
              rules={channel ? undefined : [{ required: true, whitespace: true, message: '请输入 Webhook URL' }]}
            >
              <Input
                placeholder={channel ? '已配置，留空保持不变' : 'https://example.com/hook'}
                autoComplete="off"
              />
            </Form.Item>
            <Row gutter={16}>
              <Col xs={24} md={12}>
                <Form.Item name="method" label="请求方法">
                  <Input placeholder="POST" />
                </Form.Item>
              </Col>
              <Col xs={24} md={12}>
                <Form.Item name="timeoutSecs" label="超时时间（秒）">
                  <InputNumber {...TIMEOUT_INPUT_PROPS} placeholder="默认 30" />
                </Form.Item>
              </Col>
            </Row>
            <Form.List name="headers">
              {(fields, { add, remove }) => (
                <div style={{ marginBottom: 16 }}>
                  <div style={{ marginBottom: 8 }}>附加请求头</div>
                  {fields.map((field) => (
                    <Row gutter={8} key={field.key} style={{ marginBottom: 8 }}>
                      <Col xs={24} md={9}>
                        <Form.Item
                          name={[field.name, 'name']}
                          rules={[{ required: true, whitespace: true, message: '请输入请求头名称' }]}
                          style={{ marginBottom: 0 }}
                        >
                          <Input placeholder="Header 名称" />
                        </Form.Item>
                      </Col>
                      <Col xs={20} md={13}>
                        <Form.Item name={[field.name, 'value']} style={{ marginBottom: 0 }}>
                          <Input placeholder={HEADER_VALUE_PLACEHOLDER} />
                        </Form.Item>
                      </Col>
                      <Col xs={4} md={2}>
                        <Button danger block onClick={() => remove(field.name)}>
                          删除
                        </Button>
                      </Col>
                    </Row>
                  ))}
                  <Button type="dashed" block onClick={() => add({ name: '', value: '' })}>
                    添加请求头
                  </Button>
                </div>
              )}
            </Form.List>
            <Form.Item
              name="webhookAuthType"
              label="认证方式"
              extra={
                webhookConfig?.authConfigured
                  ? `当前已配置认证（${webhookConfig.authType ?? '未知类型'}），选择“保持现有认证”可沿用已保存密钥。`
                  : undefined
              }
            >
              <Select options={authOptions} />
            </Form.Item>
            {authType === 'bearer' ? (
              <Form.Item name="bearerToken" label="Bearer Token（只写）">
                <Input.Password
                  autoComplete="new-password"
                  placeholder={
                    webhookConfig?.authType === 'bearer'
                      ? '已配置，留空保持不变'
                      : '输入 Bearer Token'
                  }
                />
              </Form.Item>
            ) : null}
            {authType === 'basic' ? (
              <Row gutter={16}>
                <Col xs={24} md={12}>
                  <Form.Item name="basicUsername" label="Basic 用户名">
                    <Input autoComplete="off" />
                  </Form.Item>
                </Col>
                <Col xs={24} md={12}>
                  <Form.Item name="basicPassword" label="Basic 密码（只写）">
                    <Input.Password
                      autoComplete="new-password"
                      placeholder={
                        webhookConfig?.authType === 'basic'
                          ? '已配置，留空保持不变'
                          : '输入 Basic 密码'
                      }
                    />
                  </Form.Item>
                </Col>
              </Row>
            ) : null}
            {authType === 'header' ? (
              <Row gutter={16}>
                <Col xs={24} md={10}>
                  <Form.Item name="authHeaderName" label="认证 Header 名称">
                    <Input placeholder="例如 X-Api-Key" />
                  </Form.Item>
                </Col>
                <Col xs={24} md={14}>
                  <Form.Item name="authHeaderValue" label="认证 Header 值（只写）">
                    <Input.Password autoComplete="new-password" />
                  </Form.Item>
                </Col>
              </Row>
            ) : null}
          </>
        ) : null}

        {kind === 'email' ? (
          <>
            <Row gutter={16}>
              <Col xs={24} md={10}>
                <Form.Item
                  name="host"
                  label="SMTP 主机"
                  rules={[{ required: true, whitespace: true, message: '请输入 SMTP 主机' }]}
                >
                  <Input placeholder="smtp.example.com" />
                </Form.Item>
              </Col>
              <Col xs={12} md={5}>
                <Form.Item name="port" label="端口">
                  <InputNumber min={1} max={65535} precision={0} style={{ width: '100%' }} />
                </Form.Item>
              </Col>
              <Col xs={12} md={9}>
                <Form.Item name="tls" label="TLS 模式">
                  <Select options={EMAIL_TLS_OPTIONS} />
                </Form.Item>
              </Col>
            </Row>
            <Row gutter={16}>
              <Col xs={24} md={12}>
                <Form.Item name="username" label="SMTP 用户名（可选）">
                  <Input autoComplete="off" />
                </Form.Item>
              </Col>
              <Col xs={24} md={12}>
                <Form.Item name="password" label="SMTP 密码（只写）">
                  <Input.Password
                    autoComplete="new-password"
                    placeholder={emailConfig?.passwordConfigured ? '已配置，留空保持不变' : '可选'}
                  />
                </Form.Item>
              </Col>
            </Row>
            <Row gutter={16}>
              <Col xs={24} md={10}>
                <Form.Item
                  name="from"
                  label="发件人"
                  rules={[{ required: true, whitespace: true, message: '请输入发件人邮箱' }]}
                >
                  <Input placeholder="alerts@example.com" />
                </Form.Item>
              </Col>
              <Col xs={24} md={6}>
                <Form.Item name="timeoutSecs" label="超时时间（秒）">
                  <InputNumber {...TIMEOUT_INPUT_PROPS} placeholder="默认 30" />
                </Form.Item>
              </Col>
            </Row>
            <Form.Item
              name="to"
              label="收件人"
              extra="每行一个邮箱，或用逗号分隔。"
              rules={[{ required: true, whitespace: true, message: '请填写收件人邮箱' }]}
            >
              <Input.TextArea rows={2} placeholder="ops@example.com" />
            </Form.Item>
          </>
        ) : null}

        {kind === 'feishu' ? (
          <>
            <Form.Item
              name="feishuWebhookUrl"
              label="飞书 Webhook URL"
              extra="URL 保存后不会回显。"
              rules={channel ? undefined : [{ required: true, whitespace: true, message: '请输入飞书 Webhook URL' }]}
            >
              <Input
                placeholder={channel ? '已配置，留空保持不变' : 'https://open.feishu.cn/open-apis/bot/v2/hook/...'}
                autoComplete="off"
              />
            </Form.Item>
            <Row gutter={16}>
              <Col xs={24} md={12}>
                <Form.Item name="feishuSecret" label="签名密钥（只写）">
                  <Input.Password
                    autoComplete="new-password"
                    placeholder={feishuConfig?.secretConfigured ? '已配置，留空保持不变' : '可选'}
                  />
                </Form.Item>
              </Col>
              <Col xs={24} md={12}>
                <Form.Item name="timeoutSecs" label="超时时间（秒）">
                  <InputNumber {...TIMEOUT_INPUT_PROPS} placeholder="默认 30" />
                </Form.Item>
              </Col>
            </Row>
          </>
        ) : null}

        {kind === 'dingtalk' ? (
          <>
            <Form.Item
              name="dingtalkWebhookUrl"
              label="钉钉 Webhook URL"
              extra="URL 保存后不会回显。"
              rules={channel ? undefined : [{ required: true, whitespace: true, message: '请输入钉钉 Webhook URL' }]}
            >
              <Input
                placeholder={channel ? '已配置，留空保持不变' : 'https://oapi.dingtalk.com/robot/send?access_token=...'}
                autoComplete="off"
              />
            </Form.Item>
            <Row gutter={16}>
              <Col xs={24} md={12}>
                <Form.Item name="dingtalkSecret" label="加签密钥（只写）">
                  <Input.Password
                    autoComplete="new-password"
                    placeholder={dingtalkConfig?.secretConfigured ? '已配置，留空保持不变' : '可选'}
                  />
                </Form.Item>
              </Col>
              <Col xs={24} md={6}>
                <Form.Item name="dingtalkFormat" label="消息格式">
                  <Select options={DINGTALK_FORMAT_OPTIONS} />
                </Form.Item>
              </Col>
              <Col xs={24} md={6}>
                <Form.Item name="timeoutSecs" label="超时（秒）">
                  <InputNumber {...TIMEOUT_INPUT_PROPS} placeholder="默认 30" />
                </Form.Item>
              </Col>
            </Row>
            <Form.Item name="dingtalkKeyword" label="安全关键词（可选）">
              <Input placeholder="钉钉机器人自定义关键词" />
            </Form.Item>
          </>
        ) : null}

        {kind !== 'email' ? (
          <>
            <Form.Item name="proxyKind" label="代理设置">
              <Select options={PROXY_KIND_OPTIONS} />
            </Form.Item>
            {proxyKind === 'explicit' ? (
              <Form.Item
                name="proxyUrl"
                label="代理 URL"
                rules={
                  existingProxyExplicit
                    ? undefined
                    : [{ required: true, whitespace: true, message: '请输入代理 URL' }]
                }
              >
                <Input.Password
                  autoComplete="off"
                  placeholder={
                    existingProxyExplicit ? '已配置，留空保持不变' : 'http://127.0.0.1:7890'
                  }
                />
              </Form.Item>
            ) : null}
          </>
        ) : null}

        <Typography.Title level={5} style={{ marginTop: 8 }}>
          事件订阅
        </Typography.Title>
        <Form.Item
          name="categories"
          label="订阅分类"
          extra="未选择任何分类或事件时，该渠道不会收到通知。"
        >
          <Select
            mode="multiple"
            allowClear
            placeholder="选择分类"
            options={CATEGORY_OPTIONS}
          />
        </Form.Item>
        <Form.Item
          name="eventKinds"
          label="订阅事件类型"
          extra="可输入自定义事件代码后回车；与订阅分类为“或”关系。"
        >
          <Select
            mode="tags"
            allowClear
            tokenSeparators={[',', '，']}
            placeholder="选择或输入事件类型"
            options={EVENT_KIND_OPTIONS}
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
