import { PlusOutlined } from '@ant-design/icons';
import type { RecipeRequest, RecipeResponse } from '@insight/api-client';
import { App, Button, Card, Form, Input, Space, Typography } from 'antd';
import type { ReactElement } from 'react';
import { useEffect, useState } from 'react';

import {
  MAX_RECIPE_STAGES,
  defaultRecipeStageFormValues,
  nextAvailableRecipeStage,
  recipeFormToRequest,
  recipeToFormValues
} from '../model';
import type { RecipeFormValues, RecipeStageFormValues } from '../model';
import { RecipeStageCard } from './recipe-stage-card';

interface RecipeFormCardProps {
  recipe?: RecipeResponse;
  submitText: string;
  onBack: () => void;
  onDelete?: () => void;
  onSubmit: (request: RecipeRequest) => Promise<void>;
}

export function RecipeFormCard({
  recipe,
  submitText,
  onBack,
  onDelete,
  onSubmit
}: RecipeFormCardProps): ReactElement {
  const { message } = App.useApp();
  const [form] = Form.useForm<RecipeFormValues>();
  const [submitting, setSubmitting] = useState(false);
  const stages = Form.useWatch('stages', form) as RecipeStageFormValues[] | undefined;

  useEffect(() => {
    form.resetFields();
    form.setFieldsValue(recipeToFormValues(recipe));
  }, [form, recipe]);

  const handleFinish = async (values: RecipeFormValues): Promise<void> => {
    const built = recipeFormToRequest(values);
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
    <Card title="配方定义">
      <Form
        form={form}
        layout="vertical"
        disabled={submitting}
        onFinish={(values) => void handleFinish(values)}
      >
        <Form.Item
          name="name"
          label="配方名称"
          rules={[
            { required: true, whitespace: true, message: '请输入配方名称' },
            { max: 200, message: '配方名称不能超过 200 个字符' }
          ]}
        >
          <Input placeholder="例如 直播场次后处理" maxLength={200} />
        </Form.Item>
        <Form.Item name="description" label="描述（可选）">
          <Input.TextArea rows={2} maxLength={500} placeholder="说明该配方的用途" />
        </Form.Item>

        <Typography.Title level={5} style={{ marginTop: 8 }}>
          阶段
        </Typography.Title>
        <Typography.Paragraph type="secondary" style={{ marginTop: 0 }}>
          按触发阶段绑定工作流定义，最多可配置 {MAX_RECIPE_STAGES} 个阶段。
        </Typography.Paragraph>
        <Form.List name="stages">
          {(fields, { add, remove }) => (
            <div>
              {fields.map((field, index) => (
                <RecipeStageCard
                  key={field.key}
                  fieldName={field.name}
                  index={index}
                  total={fields.length}
                  onRemove={() => remove(field.name)}
                />
              ))}
              <Button
                type="dashed"
                block
                icon={<PlusOutlined />}
                disabled={fields.length >= MAX_RECIPE_STAGES}
                onClick={() => add(defaultRecipeStageFormValues(nextAvailableRecipeStage(stages)))}
              >
                添加阶段
              </Button>
            </div>
          )}
        </Form.List>

        <Space wrap style={{ marginTop: 16 }}>
          <Button onClick={onBack}>返回</Button>
          {onDelete ? (
            <Button danger onClick={onDelete}>
              删除配方
            </Button>
          ) : null}
          <Button type="primary" htmlType="submit" loading={submitting}>
            {submitText}
          </Button>
        </Space>
      </Form>
    </Card>
  );
}
