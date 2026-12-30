import { getApiErrorMessage } from '@insight/site-utils';
import { App, Form, Input, Modal } from 'antd';
import { useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { apiClient } from '@/requests';

interface MessageCommandModalProps {
  open: boolean;
  deviceId: string;
  onCancel: () => void;
  onCreated: () => void;
}

interface MessageFormValues {
  text: string;
}

export function MessageCommandModal({
  open,
  deviceId,
  onCancel,
  onCreated
}: MessageCommandModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<MessageFormValues>();
  const [submitting, setSubmitting] = useState(false);
  const wasOpen = useRef(false);

  useEffect(() => {
    if (open && !wasOpen.current) {
      form.resetFields();
    }
    wasOpen.current = open;
  }, [form, open]);

  const handleSubmit = async (values: MessageFormValues): Promise<void> => {
    setSubmitting(true);
    try {
      await apiClient.endpoints.createEndpointCommand({
        id: deviceId,
        createEndpointCommandRequest: {
          commandType: 'message',
          payload: { text: values.text.trim() }
        }
      });
      message.success('消息指令已提交');
      onCreated();
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '发送消息失败，请稍后重试。'));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Modal
      open={open}
      title="发送消息"
      okText="发送"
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
          name="text"
          label="消息内容"
          rules={[
            { required: true, whitespace: true, message: '请输入消息内容' },
            { max: 1000, message: '消息内容不能超过 1000 个字符' }
          ]}
        >
          <Input.TextArea
            rows={4}
            maxLength={1000}
            showCount
            placeholder="输入要发送到终端的消息（1-1000 字）"
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}
