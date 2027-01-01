import type { WorkflowRequest, WorkflowResponse } from '@insight/api-client';
import { getApiErrorMessage } from '@insight/site-utils';
import { App, Button, Card, Form, Space, Typography } from 'antd';
import type { ReactElement } from 'react';
import { useEffect, useState } from 'react';

import { apiClient } from '@/requests';

import { workflowFormToRequest, workflowToFormValues } from '../model';
import type { WorkflowFormValues } from '../model';
import { WorkflowFormFields } from './workflow-form-fields';

interface WorkflowFormCardProps {
  workflow?: WorkflowResponse;
  submitText: string;
  onBack: () => void;
  onDelete?: () => void;
  onSubmit: (request: WorkflowRequest) => Promise<void>;
}

export function WorkflowFormCard({
  workflow,
  submitText,
  onBack,
  onDelete,
  onSubmit
}: WorkflowFormCardProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<WorkflowFormValues>();
  const [submitting, setSubmitting] = useState(false);
  const [validating, setValidating] = useState(false);

  useEffect(() => {
    form.resetFields();
    form.setFieldsValue(workflowToFormValues(workflow));
  }, [form, workflow]);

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
    <Card title="工作流定义">
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        onFinish={(values) => void handleFinish(values)}
      >
        <WorkflowFormFields />
        <Space wrap style={{ marginTop: 16 }}>
          <Button onClick={onBack}>返回</Button>
          {onDelete ? (
            <Button danger onClick={onDelete}>
              删除工作流
            </Button>
          ) : null}
          <Button loading={validating} onClick={() => void handleValidate()}>
            校验工作流
          </Button>
          <Button type="primary" htmlType="submit" loading={submitting}>
            {submitText}
          </Button>
          <Typography.Text type="secondary">
            校验只检查定义，不会保存到服务端。
          </Typography.Text>
        </Space>
      </Form>
    </Card>
  );
}
