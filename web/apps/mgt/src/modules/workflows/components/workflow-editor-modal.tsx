import type { WorkflowRequest, WorkflowResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { App, Button, Form, Modal, Space, Typography } from 'antd';
import type { ReactElement } from 'react';
import { useEffect, useState } from 'react';

import { apiClient } from '@/requests';

import { workflowFormToRequest, workflowToFormValues } from '../model';
import type { WorkflowFormValues } from '../model';
import { WorkflowFormFields } from './workflow-form-fields';

interface WorkflowEditorModalProps {
  open: boolean;
  workflow?: WorkflowResponse;
  onCancel: () => void;
  onSubmit: (request: WorkflowRequest) => Promise<void>;
}

export function WorkflowEditorModal({
  open,
  workflow,
  onCancel,
  onSubmit
}: WorkflowEditorModalProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<WorkflowFormValues>();
  const [submitting, setSubmitting] = useState(false);
  const [validating, setValidating] = useState(false);

  useEffect(() => {
    if (!open) {
      return;
    }
    form.resetFields();
    form.setFieldsValue(workflowToFormValues(workflow));
  }, [form, open, workflow]);

  const currentRequest = async (): Promise<WorkflowRequest | undefined> => {
    let values: WorkflowFormValues;
    try {
      values = await form.validateFields();
    } catch {
      return undefined;
    }
    const built = workflowFormToRequest(values);
    if (!built.ok) {
      message.error(built.error);
      return undefined;
    }
    return built.value;
  };

  const handleValidate = async (): Promise<void> => {
    const request = await currentRequest();
    if (!request) {
      return;
    }
    setValidating(true);
    try {
      const response = await apiClient.workflows.validateWorkflow({ workflowRequest: request });
      if (response.data.valid) {
        message.success('工作流校验通过');
      } else {
        message.warning('工作流未通过校验');
      }
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '工作流校验失败，请检查配置。'));
    } finally {
      setValidating(false);
    }
  };

  const handleFinish = async (values: WorkflowFormValues): Promise<void> => {
    const built = workflowFormToRequest(values);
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
      title={workflow ? '编辑后处理工作流' : '新建后处理工作流'}
      okText={workflow ? '保存修改' : '创建工作流'}
      cancelText="取消"
      width={1040}
      confirmLoading={submitting}
      onOk={() => form.submit()}
      onCancel={() => {
        if (!submitting) {
          onCancel();
        }
      }}
      styles={{ body: { maxHeight: '72vh', overflowY: 'auto' } }}
      destroyOnHidden
    >
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        onFinish={(values) => void handleFinish(values)}
      >
        <WorkflowFormFields />
        <Space style={{ marginTop: 16 }}>
          <Button loading={validating} onClick={() => void handleValidate()}>
            校验工作流
          </Button>
          <Typography.Text type="secondary">校验只检查定义，不会保存到服务端。</Typography.Text>
        </Space>
      </Form>
    </Modal>
  );
}
