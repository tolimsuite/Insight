import type {
  CreateWorkflowTaskRequest,
  OperationPresetRequest,
  OperationPresetResponse,
  RecipeRequest,
  RecipeResponse,
  RetryPolicyDto,
  TaskMetadataDto,
  TaskProgressDto,
  TriggerStageDto,
  WorkflowRequest,
  WorkflowResponse,
  WorkflowStepDto,
  WorkflowTaskResponse
} from '@insight/api-client';

import { isJsonObject, splitLines } from '@/utils/json';
import type { JsonBuildResult } from '@/utils/json';

import {
  defaultProcessorConfig,
  processorConfigFromForm,
  processorConfigToForm
} from './processor-config';
import type { ProcessorConfigFormValues, ProcessorKind } from './processor-config';

export const TRIGGER_STAGE_OPTIONS: { label: string; value: TriggerStageDto }[] = [
  { label: '分片就绪（segment）', value: 'segment' },
  { label: '音画配对（paired_segment）', value: 'paired_segment' },
  { label: '场次结束（session_complete）', value: 'session_complete' }
];

export const TASK_STATUS_OPTIONS: { label: string; value: string }[] = [
  { label: '等待中', value: 'pending' },
  { label: '运行中', value: 'running' },
  { label: '成功', value: 'succeeded' },
  { label: '失败', value: 'failed' },
  { label: '已取消', value: 'cancelled' }
];

export const PROCESSOR_OPTIONS: { label: string; value: ProcessorKind }[] = [
  { label: '转封装 / 转码（remux）', value: 'remux' },
  { label: '分片合并（merge）', value: 'merge' },
  { label: '缩略图（thumbnail）', value: 'thumbnail' },
  { label: '提取音频（audio_extract）', value: 'audio_extract' },
  { label: '压缩归档（archive）', value: 'archive' },
  { label: '元数据写入（metadata）', value: 'metadata' },
  { label: '弹幕转 ASS（danmaku_to_ass）', value: 'danmaku_to_ass' },
  { label: 'ASS 烧录（ass_burnin）', value: 'ass_burnin' },
  { label: '复制 / 移动（copy_move）', value: 'copy_move' },
  { label: '生成 STRM（strm）', value: 'strm' },
  { label: '删除（delete）', value: 'delete' },
  { label: '执行命令（execute）', value: 'execute' }
];

export const PROCESSOR_KINDS: ProcessorKind[] = PROCESSOR_OPTIONS.map((item) => item.value);

export function stageLabel(stage: string): string {
  return TRIGGER_STAGE_OPTIONS.find((option) => option.value === stage)?.label ?? stage;
}

export function processorLabel(processor: string): string {
  return PROCESSOR_OPTIONS.find((option) => option.value === processor)?.label ?? processor;
}

export interface StatusTag {
  label: string;
  color: string;
}

export function taskStatusTag(status: string): StatusTag {
  switch (status) {
    case 'pending':
      return { label: '等待中', color: 'default' };
    case 'running':
      return { label: '运行中', color: 'processing' };
    case 'succeeded':
      return { label: '成功', color: 'success' };
    case 'failed':
      return { label: '失败', color: 'error' };
    case 'cancelled':
      return { label: '已取消', color: 'warning' };
    default:
      return { label: status || '未知', color: 'default' };
  }
}

export function stepRunStatusTag(status: string): StatusTag {
  switch (status) {
    case 'pending':
      return { label: '等待中', color: 'default' };
    case 'running':
      return { label: '运行中', color: 'processing' };
    case 'succeeded':
      return { label: '成功', color: 'success' };
    case 'failed':
      return { label: '失败', color: 'error' };
    case 'cancelled':
      return { label: '已取消', color: 'warning' };
    case 'skipped':
      return { label: '已跳过', color: 'default' };
    default:
      return { label: status || '未知', color: 'default' };
  }
}

export function taskProgressPercent(progress: TaskProgressDto | null | undefined): number {
  if (!progress || !Number.isFinite(progress.percent)) {
    return 0;
  }
  return Math.min(100, Math.max(0, Math.round(progress.percent)));
}

export function taskProgressSummary(progress: TaskProgressDto | null | undefined): string {
  if (!progress) {
    return '—';
  }
  return `${progress.completedSteps}/${progress.totalSteps} 步完成${
    progress.failedSteps > 0 ? ` · ${progress.failedSteps} 步失败` : ''
  }${progress.skippedSteps > 0 ? ` · ${progress.skippedSteps} 步跳过` : ''}`;
}

export function isActiveTaskStatus(status: string): boolean {
  return status === 'pending' || status === 'running';
}

export function hasActiveWorkflowTasks(tasks: WorkflowTaskResponse[]): boolean {
  return tasks.some((task) => isActiveTaskStatus(task.status));
}

export interface RetryPolicyFormValues {
  maxAttempts?: number | null;
  initialDelayMs?: number | null;
  maxDelayMs?: number | null;
  multiplier?: number | null;
}

export interface WorkflowStepFormValues {
  id: string;
  name?: string;
  processor: ProcessorKind;
  config?: ProcessorConfigFormValues;
  dependsOn?: string[];
  retryEnabled?: boolean;
  retry?: RetryPolicyFormValues;
  timeoutSecs?: number | null;
  forwardToNextStage?: boolean;
  preservedConfig?: Record<string, unknown>;
}

export interface WorkflowSettingsFormValues {
  maxConcurrency?: number | null;
  timeoutSecs?: number | null;
  retry?: RetryPolicyFormValues;
}

export interface WorkflowFormValues {
  name: string;
  description?: string;
  triggerStage: TriggerStageDto;
  steps: WorkflowStepFormValues[];
  settings: WorkflowSettingsFormValues;
}

export const DEFAULT_RETRY_POLICY: Required<RetryPolicyFormValues> = {
  maxAttempts: 1,
  initialDelayMs: 1000,
  maxDelayMs: 30000,
  multiplier: 2
};

export function retryPolicyToFormValues(
  policy: RetryPolicyDto | null | undefined
): Required<RetryPolicyFormValues> {
  return {
    maxAttempts: policy?.maxAttempts ?? DEFAULT_RETRY_POLICY.maxAttempts,
    initialDelayMs: policy?.initialDelayMs ?? DEFAULT_RETRY_POLICY.initialDelayMs,
    maxDelayMs: policy?.maxDelayMs ?? DEFAULT_RETRY_POLICY.maxDelayMs,
    multiplier: policy?.multiplier ?? DEFAULT_RETRY_POLICY.multiplier
  };
}

export function defaultWorkflowStep(
  existingIds: string[] = [],
  processor: ProcessorKind = 'remux',
  preferredId?: string,
  name?: string
): WorkflowStepFormValues {
  let id = preferredId?.trim() ?? '';
  if (!id || existingIds.includes(id)) {
    let counter = existingIds.length + 1;
    while (existingIds.includes(`step-${counter}`)) {
      counter += 1;
    }
    id = `step-${counter}`;
  }
  return {
    id,
    name: name ?? '',
    processor,
    config: defaultProcessorConfig(processor),
    dependsOn: [],
    retryEnabled: false,
    retry: { ...DEFAULT_RETRY_POLICY },
    timeoutSecs: null,
    forwardToNextStage: false
  };
}

export function defaultWorkflowFormValues(
  triggerStage: TriggerStageDto = 'segment',
  name = '',
  description = ''
): WorkflowFormValues {
  return {
    name,
    description,
    triggerStage,
    steps: [defaultWorkflowStep([], 'remux', 'remux', '转封装为 MP4')],
    settings: {
      maxConcurrency: 2,
      timeoutSecs: null,
      retry: { ...DEFAULT_RETRY_POLICY }
    }
  };
}

export function workflowUpdatedAt(workflow: WorkflowResponse): string | undefined {
  const value = (workflow as WorkflowResponse & { updatedAt?: unknown }).updatedAt;
  return typeof value === 'string' && value.trim().length > 0 ? value : undefined;
}

export function workflowToFormValues(workflow?: WorkflowResponse): WorkflowFormValues {
  if (!workflow) {
    return defaultWorkflowFormValues();
  }
  return {
    name: workflow.name,
    description: workflow.description ?? '',
    triggerStage: workflow.triggerStage,
    steps: workflow.steps.map((step) => {
      const processor = step.processor ?? 'remux';
      const converted = processorConfigToForm(processor, step.config);
      return {
        id: step.id ?? '',
        name: step.name ?? '',
        processor,
        config: converted.config,
        preservedConfig: converted.preservedConfig,
        dependsOn: step.dependsOn ?? [],
        retryEnabled: Boolean(step.retry),
        retry: retryPolicyToFormValues(step.retry),
        timeoutSecs: step.timeoutSecs ?? null,
        forwardToNextStage: step.forwardToNextStage ?? false
      };
    }),
    settings: {
      maxConcurrency: workflow.settings.maxConcurrency ?? 2,
      timeoutSecs: workflow.settings.timeoutSecs ?? null,
      retry: retryPolicyToFormValues(workflow.settings.retry)
    }
  };
}

function buildRetryPolicy(
  values: RetryPolicyFormValues | undefined,
  label: string
): JsonBuildResult<RetryPolicyDto> {
  const maxAttempts = values?.maxAttempts ?? DEFAULT_RETRY_POLICY.maxAttempts;
  if (
    typeof maxAttempts !== 'number' ||
    !Number.isInteger(maxAttempts) ||
    maxAttempts < 1 ||
    maxAttempts > 32
  ) {
    return { ok: false, error: `${label}最大尝试次数必须是 1 到 32 之间的整数` };
  }
  const initialDelayMs = values?.initialDelayMs ?? DEFAULT_RETRY_POLICY.initialDelayMs;
  if (
    typeof initialDelayMs !== 'number' ||
    !Number.isInteger(initialDelayMs) ||
    initialDelayMs < 0
  ) {
    return { ok: false, error: `${label}初始延迟必须是非负整数（毫秒）` };
  }
  const maxDelayMs = values?.maxDelayMs ?? DEFAULT_RETRY_POLICY.maxDelayMs;
  if (typeof maxDelayMs !== 'number' || !Number.isInteger(maxDelayMs) || maxDelayMs < 0) {
    return { ok: false, error: `${label}最大延迟必须是非负整数（毫秒）` };
  }
  if (maxDelayMs < initialDelayMs) {
    return { ok: false, error: `${label}最大延迟必须不小于初始延迟` };
  }
  const multiplier = values?.multiplier ?? DEFAULT_RETRY_POLICY.multiplier;
  if (
    typeof multiplier !== 'number' ||
    !Number.isFinite(multiplier) ||
    multiplier < 1 ||
    multiplier > 10
  ) {
    return { ok: false, error: `${label}退避倍率必须在 1 到 10 之间` };
  }
  return {
    ok: true,
    value: { maxAttempts, initialDelayMs, maxDelayMs, multiplier }
  };
}

export function workflowFormToRequest(
  values: WorkflowFormValues
): JsonBuildResult<WorkflowRequest> {
  const name = (values.name ?? '').trim();
  if (!name) {
    return { ok: false, error: '请输入工作流名称' };
  }
  if (name.length > 200) {
    return { ok: false, error: '工作流名称不能超过 200 个字符' };
  }
  const stepForms = values.steps ?? [];
  if (stepForms.length > 256) {
    return { ok: false, error: '工作流最多包含 256 个步骤' };
  }
  const ids = new Set<string>();
  for (const step of stepForms) {
    const id = (step.id ?? '').trim();
    if (!id) {
      return { ok: false, error: '步骤 ID 不能为空' };
    }
    if (id.length > 128) {
      return { ok: false, error: `步骤 ID“${id}”不能超过 128 个字符` };
    }
    if (ids.has(id)) {
      return { ok: false, error: `步骤 ID“${id}”重复` };
    }
    ids.add(id);
  }
  const steps: WorkflowStepDto[] = [];
  for (const step of stepForms) {
    const id = (step.id ?? '').trim();
    const processor = step.processor;
    if (!PROCESSOR_KINDS.includes(processor)) {
      return { ok: false, error: `步骤“${id}”的处理器类型无效` };
    }
    const dependsOn: string[] = [];
    const seenDependencies = new Set<string>();
    for (const dependencyRaw of step.dependsOn ?? []) {
      const dependency = dependencyRaw.trim();
      if (!dependency) {
        continue;
      }
      if (dependency === id) {
        return { ok: false, error: `步骤“${id}”不能依赖自身` };
      }
      if (!ids.has(dependency)) {
        return { ok: false, error: `步骤“${id}”依赖了不存在的步骤“${dependency}”` };
      }
      if (seenDependencies.has(dependency)) {
        return { ok: false, error: `步骤“${id}”重复依赖“${dependency}”` };
      }
      seenDependencies.add(dependency);
      dependsOn.push(dependency);
    }
    const configResult = processorConfigFromForm(processor, step.config, step.preservedConfig);
    if (!configResult.ok) {
      return { ok: false, error: `步骤“${id}”配置无效：${configResult.error}` };
    }
    let retry: RetryPolicyDto | null = null;
    if (step.retryEnabled) {
      const retryResult = buildRetryPolicy(step.retry, `步骤“${id}”重试策略：`);
      if (!retryResult.ok) {
        return retryResult;
      }
      retry = retryResult.value;
    }
    const timeoutSecs = step.timeoutSecs;
    if (
      timeoutSecs !== undefined &&
      timeoutSecs !== null &&
      (!Number.isInteger(timeoutSecs) || timeoutSecs < 1)
    ) {
      return { ok: false, error: `步骤“${id}”超时时间必须是大于 0 的整数` };
    }
    const stepName = step.name?.trim();
    steps.push({
      id,
      name: stepName || null,
      processor,
      config: configResult.value,
      dependsOn,
      retry,
      timeoutSecs: timeoutSecs ?? null,
      forwardToNextStage: step.forwardToNextStage ?? false
    });
  }

  const maxConcurrency = values.settings?.maxConcurrency ?? 2;
  if (
    typeof maxConcurrency !== 'number' ||
    !Number.isInteger(maxConcurrency) ||
    maxConcurrency < 1 ||
    maxConcurrency > 32
  ) {
    return { ok: false, error: '最大并发数必须是 1 到 32 之间的整数' };
  }
  const timeoutSecs = values.settings?.timeoutSecs;
  if (
    timeoutSecs !== undefined &&
    timeoutSecs !== null &&
    (!Number.isInteger(timeoutSecs) || timeoutSecs < 1)
  ) {
    return { ok: false, error: '工作流默认超时必须是大于 0 的整数' };
  }
  const retryResult = buildRetryPolicy(values.settings?.retry, '工作流重试策略：');
  if (!retryResult.ok) {
    return retryResult;
  }
  return {
    ok: true,
    value: {
      name,
      description: values.description?.trim() || null,
      triggerStage: values.triggerStage,
      steps,
      settings: {
        maxConcurrency,
        retry: retryResult.value,
        timeoutSecs: timeoutSecs ?? null
      }
    }
  };
}

function describeConfigValue(value: unknown): string {
  if (value === null) {
    return 'null';
  }
  if (typeof value === 'string') {
    return value.length > 32 ? `${value.slice(0, 32)}…` : value;
  }
  if (typeof value === 'number' || typeof value === 'boolean') {
    return String(value);
  }
  if (Array.isArray(value)) {
    return `[${value.length} 项]`;
  }
  return '{…}';
}

export function processorConfigSummary(config: unknown, maxEntries = 4): string {
  if (!isJsonObject(config)) {
    return '—';
  }
  const entries = Object.entries(config);
  if (entries.length === 0) {
    return '—';
  }
  const parts = entries
    .slice(0, maxEntries)
    .map(([key, value]) => `${key}=${describeConfigValue(value)}`);
  if (entries.length > maxEntries) {
    parts.push(`+${entries.length - maxEntries}`);
  }
  return parts.join(' · ');
}

export interface PresetFormValues {
  name: string;
  description?: string;
  processor: ProcessorKind;
  config?: ProcessorConfigFormValues;
  preservedConfig?: Record<string, unknown>;
}

export function presetToFormValues(preset?: OperationPresetResponse): PresetFormValues {
  if (!preset) {
    return {
      name: '',
      description: '',
      processor: 'remux',
      config: defaultProcessorConfig('remux')
    };
  }
  const processor = preset.processor ?? 'remux';
  const converted = processorConfigToForm(processor, preset.config);
  return {
    name: preset.name,
    description: preset.description ?? '',
    processor,
    config: converted.config,
    preservedConfig: converted.preservedConfig
  };
}

export function presetFormToRequest(
  values: PresetFormValues
): JsonBuildResult<OperationPresetRequest> {
  const name = (values.name ?? '').trim();
  if (!name) {
    return { ok: false, error: '请输入预设名称' };
  }
  if (name.length > 200) {
    return { ok: false, error: '预设名称不能超过 200 个字符' };
  }
  const processor = values.processor;
  if (!processor || !PROCESSOR_KINDS.includes(processor)) {
    return { ok: false, error: '请选择有效的处理器' };
  }
  const configResult = processorConfigFromForm(processor, values.config, values.preservedConfig);
  if (!configResult.ok) {
    return { ok: false, error: `处理器配置无效：${configResult.error}` };
  }
  return {
    ok: true,
    value: {
      name,
      description: values.description?.trim() || null,
      processor,
      config: configResult.value
    }
  };
}

export const MAX_RECIPE_STAGES = 3;

export interface RecipeStageFormValues {
  stage: TriggerStageDto;
  workflow: WorkflowFormValues;
}

export interface RecipeFormValues {
  name: string;
  description?: string;
  stages: RecipeStageFormValues[];
}

export function defaultRecipeStageFormValues(
  stage: TriggerStageDto = 'segment'
): RecipeStageFormValues {
  return {
    stage,
    workflow: defaultWorkflowFormValues(stage)
  };
}

export function nextAvailableRecipeStage(
  stages: RecipeStageFormValues[] | undefined
): TriggerStageDto {
  const used = new Set(
    (stages ?? [])
      .map((entry) => entry?.stage)
      .filter((stage): stage is TriggerStageDto => Boolean(stage))
  );
  return TRIGGER_STAGE_OPTIONS.find((option) => !used.has(option.value))?.value ?? 'segment';
}

export function recipeToFormValues(recipe?: RecipeResponse): RecipeFormValues {
  if (!recipe) {
    return {
      name: '',
      description: '',
      stages: [defaultRecipeStageFormValues('segment')]
    };
  }
  return {
    name: recipe.name,
    description: recipe.description ?? '',
    stages: recipe.stages.map((entry) => ({
      stage: entry.stage,
      workflow: {
        ...workflowToFormValues(entry.workflow),
        triggerStage: entry.stage
      }
    }))
  };
}

export function recipeFormToRequest(values: RecipeFormValues): JsonBuildResult<RecipeRequest> {
  const name = (values.name ?? '').trim();
  if (!name) {
    return { ok: false, error: '请输入配方名称' };
  }
  if (name.length > 200) {
    return { ok: false, error: '配方名称不能超过 200 个字符' };
  }
  const stageForms = values.stages ?? [];
  if (stageForms.length === 0) {
    return { ok: false, error: '配方至少需要包含一个阶段' };
  }
  if (stageForms.length > MAX_RECIPE_STAGES) {
    return { ok: false, error: `配方最多包含 ${MAX_RECIPE_STAGES} 个阶段` };
  }
  const seen = new Set<TriggerStageDto>();
  const stages: NonNullable<RecipeRequest['stages']> = [];
  for (const [index, entry] of stageForms.entries()) {
    const stage = entry?.stage;
    if (!stage || !TRIGGER_STAGE_OPTIONS.some((option) => option.value === stage)) {
      return { ok: false, error: `第 ${index + 1} 个阶段的触发阶段无效` };
    }
    if (seen.has(stage)) {
      return { ok: false, error: `阶段“${stageLabel(stage)}”重复` };
    }
    seen.add(stage);
    if (!entry.workflow) {
      return { ok: false, error: `阶段“${stageLabel(stage)}”缺少工作流定义` };
    }
    const workflow = workflowFormToRequest({ ...entry.workflow, triggerStage: stage });
    if (!workflow.ok) {
      return {
        ok: false,
        error: `阶段“${stageLabel(stage)}”的工作流配置无效：${workflow.error}`
      };
    }
    stages.push({ stage, workflow: workflow.value });
  }
  return {
    ok: true,
    value: {
      name,
      description: values.description?.trim() || null,
      stages
    }
  };
}

export interface TaskMetadataFormValues {
  streamerId?: string;
  streamerName?: string;
  sessionId?: string;
  sessionTitle?: string;
  platform?: string;
  sessionStart?: string;
  recipeId?: string;
  manifest?: {
    key?: string;
    valueType?: 'string' | 'number' | 'boolean' | 'null';
    value?: string | number | boolean | null;
  }[];
  pairedOutputs?: string[];
}

export interface CreateTaskFormValues {
  workflowId: string;
  inputs?: string;
  roomId?: string;
  liveSessionId?: string;
  recordingSegmentId?: string;
  metadata?: TaskMetadataFormValues;
}

function taskManifestFromForm(
  rows: TaskMetadataFormValues['manifest']
): JsonBuildResult<Record<string, unknown> | undefined> {
  const manifest: Record<string, unknown> = {};
  for (const row of rows ?? []) {
    const key = (row.key ?? '').trim();
    const valueType = row.valueType ?? 'string';
    const value = row.value;
    if (!key) {
      if (
        value === undefined ||
        value === null ||
        (typeof value === 'string' && value.length === 0)
      ) {
        continue;
      }
      return { ok: false, error: '会话配对清单的键不能为空' };
    }
    if (Object.prototype.hasOwnProperty.call(manifest, key)) {
      return { ok: false, error: `会话配对清单的键“${key}”重复` };
    }
    if (valueType === 'string') {
      manifest[key] = value === undefined || value === null ? '' : String(value);
    } else if (valueType === 'number') {
      const numeric =
        typeof value === 'number'
          ? value
          : typeof value === 'string' && value.trim().length > 0
            ? Number(value)
            : Number.NaN;
      if (!Number.isFinite(numeric)) {
        return { ok: false, error: `会话配对清单“${key}”必须是有效数字` };
      }
      manifest[key] = numeric;
    } else if (valueType === 'boolean') {
      if (typeof value === 'boolean') {
        manifest[key] = value;
      } else if (value === 'true' || value === 'false') {
        manifest[key] = value === 'true';
      } else {
        return { ok: false, error: `会话配对清单“${key}”必须是布尔值` };
      }
    } else {
      manifest[key] = null;
    }
  }
  return { ok: true, value: Object.keys(manifest).length > 0 ? manifest : undefined };
}

function taskMetadataFromForm(
  values: TaskMetadataFormValues | undefined
): JsonBuildResult<TaskMetadataDto> {
  const metadata: TaskMetadataDto = {};
  if (!values) {
    return { ok: true, value: metadata };
  }
  const streamerId = values.streamerId?.trim();
  if (streamerId) metadata.streamerId = streamerId;
  const streamerName = values.streamerName?.trim();
  if (streamerName) metadata.streamerName = streamerName;
  const sessionId = values.sessionId?.trim();
  if (sessionId) metadata.sessionId = sessionId;
  const sessionTitle = values.sessionTitle?.trim();
  if (sessionTitle) metadata.sessionTitle = sessionTitle;
  const platform = values.platform?.trim();
  if (platform) metadata.platform = platform;
  const sessionStart = values.sessionStart?.trim();
  if (sessionStart) {
    if (Number.isNaN(Date.parse(sessionStart))) {
      return {
        ok: false,
        error: '会话开始时间格式无效，请使用 ISO 8601 格式（例如 2026-01-01T00:00:00Z）'
      };
    }
    metadata.sessionStart = sessionStart;
  }
  const recipeId = values.recipeId?.trim();
  if (recipeId) metadata.recipeId = recipeId;
  const manifest = taskManifestFromForm(values.manifest);
  if (!manifest.ok) {
    return manifest;
  }
  if (manifest.value) {
    metadata.manifest = manifest.value;
  }
  const pairedOutputs = (values.pairedOutputs ?? [])
    .map((item) => item.trim())
    .filter((item) => item.length > 0);
  if (pairedOutputs.length > 0) {
    metadata.pairedOutputs = pairedOutputs;
  }
  return { ok: true, value: metadata };
}

export function createTaskFormToRequest(
  values: CreateTaskFormValues
): JsonBuildResult<CreateWorkflowTaskRequest> {
  const workflowId = (values.workflowId ?? '').trim();
  if (!workflowId) {
    return { ok: false, error: '请选择工作流' };
  }
  const metadata = taskMetadataFromForm(values.metadata);
  if (!metadata.ok) {
    return metadata;
  }
  const inputs = splitLines(values.inputs);
  return {
    ok: true,
    value: {
      workflowId,
      inputs,
      metadata: metadata.value,
      roomId: values.roomId?.trim() || null,
      liveSessionId: values.liveSessionId?.trim() || null,
      recordingSegmentId: values.recordingSegmentId?.trim() || null
    }
  };
}
