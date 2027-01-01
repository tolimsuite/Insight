import type { TriggerStageDto } from '@insight/api-client';
import { Button, Card, Form, Select } from 'antd';
import type { ReactElement } from 'react';

import { TRIGGER_STAGE_OPTIONS, stageLabel } from '../model';
import type { RecipeFormValues, RecipeStageFormValues } from '../model';
import { WorkflowFormFields } from './workflow-form-fields';

interface RecipeStageCardProps {
  fieldName: number;
  index: number;
  total: number;
  onRemove: () => void;
}

export function RecipeStageCard({
  fieldName,
  index,
  total,
  onRemove
}: RecipeStageCardProps): ReactElement {
  const form = Form.useFormInstance<RecipeFormValues>();
  const stages = Form.useWatch('stages', form) as RecipeStageFormValues[] | undefined;
  const currentStage = Form.useWatch(['stages', fieldName, 'stage'], form) as
    | TriggerStageDto
    | undefined;
  const usedElsewhere = new Set(
    (stages ?? [])
      .filter((_, stageIndex) => stageIndex !== fieldName)
      .map((entry) => entry?.stage)
      .filter(Boolean)
  );
  const options = TRIGGER_STAGE_OPTIONS.map((option) => ({
    ...option,
    disabled: usedElsewhere.has(option.value) && option.value !== currentStage
  }));

  return (
    <Card
      size="small"
      style={{ marginBottom: 12 }}
      title={`阶段 ${index + 1} · ${stageLabel(currentStage ?? 'segment')}`}
      extra={
        <Button type="link" size="small" danger disabled={total <= 1} onClick={onRemove}>
          删除阶段
        </Button>
      }
    >
      <Form.Item
        name={['stages', fieldName, 'stage']}
        label="触发阶段"
        rules={[{ required: true, message: '请选择触发阶段' }]}
      >
        <Select
          options={options}
          onChange={(nextStage: TriggerStageDto) => {
            form.setFieldValue(['stages', fieldName, 'workflow', 'triggerStage'], nextStage);
          }}
        />
      </Form.Item>
      <Card size="small" type="inner" title="阶段工作流定义">
        <WorkflowFormFields
          namePrefix={['stages', fieldName, 'workflow']}
          hideTriggerStage
        />
      </Card>
    </Card>
  );
}
