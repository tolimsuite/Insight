import { Button, Form, Typography } from 'antd';
import type { ReactElement } from 'react';

import { defaultWorkflowStep } from '../model';
import type { WorkflowStepFormValues } from '../model';
import { WorkflowStepCard } from './workflow-step-card';

interface WorkflowStepsEditorProps {
  stepsName: (string | number)[];
}

export function WorkflowStepsEditor({ stepsName }: WorkflowStepsEditorProps): ReactElement {
  const form = Form.useFormInstance();
  const steps = Form.useWatch(stepsName, form) as WorkflowStepFormValues[] | undefined;
  const stepIds = (steps ?? [])
    .map((step) => (step?.id ?? '').trim())
    .filter((id) => id.length > 0);

  return (
    <Form.List name={stepsName}>
      {(fields, { add, remove, move }) => (
        <div>
          {fields.length === 0 ? (
            <Typography.Paragraph type="secondary">
              尚未添加步骤，点击下方按钮添加第一个后处理步骤。
            </Typography.Paragraph>
          ) : null}
          {fields.map((field, index) => (
            <WorkflowStepCard
              key={field.key}
              namePrefix={stepsName}
              fieldName={field.name}
              index={index}
              total={fields.length}
              stepIds={stepIds}
              onRemove={() => remove(field.name)}
              onMoveUp={() => move(field.name, field.name - 1)}
              onMoveDown={() => move(field.name, field.name + 1)}
            />
          ))}
          <Button type="dashed" block onClick={() => add(defaultWorkflowStep(stepIds))}>
            添加步骤
          </Button>
        </div>
      )}
    </Form.List>
  );
}
