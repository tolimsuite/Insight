// @ts-expect-error bun:test is provided by the Bun runtime and not part of the app tsconfig.
import { describe, expect, test } from 'bun:test';
import type {
  OperationPresetResponse,
  RecipeResponse,
  WorkflowResponse
} from '@insight/api-client';

import {
  defaultRecipeStageFormValues,
  nextAvailableRecipeStage,
  presetFormToRequest,
  presetToFormValues,
  processorConfigSummary,
  recipeFormToRequest,
  recipeToFormValues,
  workflowUpdatedAt
} from './model';
import { WORKFLOW_ROUTES } from './routes';

const sampleWorkflow: WorkflowResponse = {
  id: 'workflow-1',
  name: '分片工作流',
  description: '描述',
  triggerStage: 'segment',
  steps: [
    {
      id: 'remux',
      name: '转封装',
      processor: 'remux',
      config: {
        video_codec: 'copy',
        audio_codec: 'copy',
        hwaccel: 'cpu',
        remove_input_on_success: false
      },
      dependsOn: [],
      retry: null,
      timeoutSecs: null,
      forwardToNextStage: false
    }
  ],
  settings: {
    maxConcurrency: 2,
    timeoutSecs: null,
    retry: { maxAttempts: 1, initialDelayMs: 1000, maxDelayMs: 30000, multiplier: 2 }
  }
};

describe('workflow page routes', () => {
  test('builds and encodes list, create, and detail paths', () => {
    expect(WORKFLOW_ROUTES.workflows).toBe('/workflows');
    expect(WORKFLOW_ROUTES.workflowCreate).toBe('/workflows/create');
    expect(WORKFLOW_ROUTES.workflowDetail('a/b c')).toBe('/workflows/a%2Fb%20c');
    expect(WORKFLOW_ROUTES.presets).toBe('/workflow-presets');
    expect(WORKFLOW_ROUTES.presetCreate).toBe('/workflow-presets/create');
    expect(WORKFLOW_ROUTES.presetDetail('p/1')).toBe('/workflow-presets/p%2F1');
    expect(WORKFLOW_ROUTES.recipes).toBe('/workflow-recipes');
    expect(WORKFLOW_ROUTES.recipeCreate).toBe('/workflow-recipes/create');
    expect(WORKFLOW_ROUTES.recipeDetail('r/1')).toBe('/workflow-recipes/r%2F1');
    expect(WORKFLOW_ROUTES.tasks).toBe('/workflow-tasks');
    expect(WORKFLOW_ROUTES.taskDetail('t/1')).toBe('/workflow-tasks/t%2F1');
  });
});

describe('workflow updatedAt helper', () => {
  test('reads updatedAt when the API provides it and tolerates its absence', () => {
    expect(workflowUpdatedAt(sampleWorkflow)).toBeUndefined();
    const withUpdatedAt = { ...sampleWorkflow, updatedAt: '2026-01-02T03:04:05Z' };
    expect(workflowUpdatedAt(withUpdatedAt)).toBe('2026-01-02T03:04:05Z');
  });
});

describe('operation preset form model', () => {
  test('summarizes processor config values readably', () => {
    expect(
      processorConfigSummary({ video_codec: 'copy', crf: 23, faststart: true })
    ).toBe('video_codec=copy · crf=23 · faststart=true');
    expect(processorConfigSummary({ a: 1, b: 2, c: 3, d: 4, e: 5 }, 4)).toBe(
      'a=1 · b=2 · c=3 · d=4 · +1'
    );
    expect(processorConfigSummary({ nested: { a: 1 }, list: [1, 2] })).toBe(
      'nested={…} · list=[2 项]'
    );
    expect(processorConfigSummary(null)).toBe('—');
    expect(processorConfigSummary({})).toBe('—');
  });

  test('maps presets to form values and back while preserving unknown config keys', () => {
    const preset: OperationPresetResponse = {
      id: 'preset-1',
      name: '转封装预设',
      description: '描述',
      processor: 'remux',
      config: { video_codec: 'h264', audio_codec: 'aac', custom_filter: 'sharp' },
      builtIn: true,
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-02T00:00:00Z'
    };
    const form = presetToFormValues(preset);
    expect(form).toMatchObject({
      name: '转封装预设',
      description: '描述',
      processor: 'remux',
      config: { video_codec: 'h264', audio_codec: 'aac', hwaccel: 'cpu' },
      preservedConfig: { custom_filter: 'sharp' }
    });

    const built = presetFormToRequest({ ...form, name: ' 新预设 ', description: '  ' });
    expect(built.ok).toBe(true);
    if (built.ok) {
      expect(built.value).toMatchObject({
        name: '新预设',
        description: null,
        processor: 'remux',
        config: {
          video_codec: 'h264',
          audio_codec: 'aac',
          hwaccel: 'cpu',
          remove_input_on_success: false,
          custom_filter: 'sharp'
        }
      });
    }
  });

  test('validates preset name, processor, and config', () => {
    expect(presetFormToRequest({ name: '  ', processor: 'remux' }).ok).toBe(false);
    expect(
      presetFormToRequest({ name: '预设', processor: 'unknown' as never }).ok
    ).toBe(false);
    const invalidConfig = presetFormToRequest({
      name: '预设',
      processor: 'archive',
      config: { format: 'zip', compression_level: 12 }
    });
    expect(invalidConfig.ok).toBe(false);
    if (!invalidConfig.ok) {
      expect(invalidConfig.error).toContain('处理器配置无效');
    }
  });
});

describe('recipe form model', () => {
  const sampleRecipe: RecipeResponse = {
    id: 'recipe-1',
    name: '直播配方',
    description: '描述',
    stages: [{ stage: 'segment', workflow: sampleWorkflow }],
    builtIn: false,
    createdAt: '2026-01-01T00:00:00Z',
    updatedAt: '2026-01-02T00:00:00Z'
  };

  test('maps recipes with embedded workflows to structured stage forms', () => {
    const form = recipeToFormValues(sampleRecipe);
    expect(form.name).toBe('直播配方');
    expect(form.stages).toHaveLength(1);
    expect(form.stages[0].stage).toBe('segment');
    expect(form.stages[0].workflow.name).toBe('分片工作流');
    expect(form.stages[0].workflow.triggerStage).toBe('segment');
    expect(form.stages[0].workflow.steps[0].processor).toBe('remux');

    const defaults = recipeToFormValues();
    expect(defaults.stages).toHaveLength(1);
    expect(defaults.stages[0].stage).toBe('segment');
  });

  test('builds recipe requests and forces workflow trigger stages to match stage entries', () => {
    const form = recipeToFormValues(sampleRecipe);
    form.stages[0].stage = 'paired_segment';
    const built = recipeFormToRequest(form);
    expect(built.ok).toBe(true);
    if (built.ok) {
      expect(built.value.name).toBe('直播配方');
      expect(built.value.description).toBe('描述');
      expect(built.value.stages).toHaveLength(1);
      expect(built.value.stages?.[0].stage).toBe('paired_segment');
      expect(built.value.stages?.[0].workflow?.triggerStage).toBe('paired_segment');
      expect(built.value.stages?.[0].workflow?.steps?.[0].id).toBe('remux');
    }
  });

  test('validates recipe name, stage count, uniqueness, and embedded workflow errors', () => {
    const stage = defaultRecipeStageFormValues('segment');
    const validStage = {
      ...stage,
      workflow: { ...stage.workflow, name: '阶段工作流' }
    };
    expect(recipeFormToRequest({ name: '', stages: [validStage] }).ok).toBe(false);
    expect(recipeFormToRequest({ name: '配方', stages: [] }).ok).toBe(false);
    expect(
      recipeFormToRequest({
        name: '配方',
        stages: [validStage, { ...validStage }, { ...validStage }, { ...validStage }]
      }).ok
    ).toBe(false);
    const duplicate = recipeFormToRequest({
      name: '配方',
      stages: [validStage, { ...validStage }]
    });
    expect(duplicate.ok).toBe(false);
    if (!duplicate.ok) {
      expect(duplicate.error).toContain('重复');
    }

    const invalidWorkflow = recipeFormToRequest({
      name: '配方',
      stages: [
        {
          stage: 'segment',
          workflow: { ...validStage.workflow, name: '   ' }
        }
      ]
    });
    expect(invalidWorkflow.ok).toBe(false);
    if (!invalidWorkflow.ok) {
      expect(invalidWorkflow.error).toContain('工作流配置无效');
    }
  });

  test('picks the next unused recipe stage', () => {
    expect(nextAvailableRecipeStage([])).toBe('segment');
    expect(
      nextAvailableRecipeStage([defaultRecipeStageFormValues('segment')])
    ).toBe('paired_segment');
    expect(
      nextAvailableRecipeStage([
        defaultRecipeStageFormValues('segment'),
        defaultRecipeStageFormValues('paired_segment')
      ])
    ).toBe('session_complete');
    expect(
      nextAvailableRecipeStage([
        defaultRecipeStageFormValues('segment'),
        defaultRecipeStageFormValues('paired_segment'),
        defaultRecipeStageFormValues('session_complete')
      ])
    ).toBe('segment');
  });
});
