import { describe, expect, test } from 'bun:test';
import type { WorkflowTaskResponse } from '@insight/api-client';

import {
  createTaskFormToRequest,
  defaultWorkflowStep,
  hasActiveWorkflowTasks,
  isActiveTaskStatus,
  taskProgressPercent,
  taskProgressSummary,
  taskStatusTag,
  workflowFormToRequest,
  workflowToFormValues
} from '../src/modules/workflows/model';

describe('workflow form model', () => {
  test('builds a workflow request from structured steps and settings', () => {
    const built = workflowFormToRequest({
      name: ' 转封装 ',
      description: '  ',
      triggerStage: 'paired_segment',
      steps: [
        {
          id: 'remux',
          name: '转封装',
          processor: 'remux',
          config: {
            video_codec: 'h264',
            audio_codec: 'aac',
            format: 'mp4',
            crf: 23,
            preset: 'veryfast',
            hwaccel: 'nvenc',
            video_bitrate: '4000k',
            remove_input_on_success: true
          },
          dependsOn: [],
          retryEnabled: true,
          retry: {
            maxAttempts: 3,
            initialDelayMs: 500,
            maxDelayMs: 5000,
            multiplier: 2
          },
          timeoutSecs: 120,
          forwardToNextStage: true
        }
      ],
      settings: {
        maxConcurrency: 4,
        timeoutSecs: 300,
        retry: { maxAttempts: 2, initialDelayMs: 1000, maxDelayMs: 30000, multiplier: 1.5 }
      }
    });
    expect(built.ok).toBe(true);
    if (built.ok) {
      expect(built.value.name).toBe('转封装');
      expect(built.value.description).toBeNull();
      expect(built.value.steps).toEqual([
        {
          id: 'remux',
          name: '转封装',
          processor: 'remux',
          config: {
            video_codec: 'h264',
            audio_codec: 'aac',
            hwaccel: 'nvenc',
            remove_input_on_success: true,
            format: 'mp4',
            crf: 23,
            preset: 'veryfast',
            video_bitrate: '4000k'
          },
          dependsOn: [],
          retry: {
            maxAttempts: 3,
            initialDelayMs: 500,
            maxDelayMs: 5000,
            multiplier: 2
          },
          timeoutSecs: 120,
          forwardToNextStage: true
        }
      ]);
      expect(built.value.settings).toEqual({
        maxConcurrency: 4,
        timeoutSecs: 300,
        retry: { maxAttempts: 2, initialDelayMs: 1000, maxDelayMs: 30000, multiplier: 1.5 }
      });
    }

    const defaults = workflowToFormValues();
    expect(defaults.steps).toHaveLength(1);
    expect(defaults.steps[0].processor).toBe('remux');
    expect(defaults.settings.maxConcurrency).toBe(2);
    expect(defaults.settings.retry?.maxAttempts).toBe(1);
  });

  test('maps stored workflows to form values and preserves unknown config keys', () => {
    const values = workflowToFormValues({
      id: 'wf-1',
      name: '工作流',
      description: '描述',
      triggerStage: 'segment',
      steps: [
        {
          id: 'merge',
          name: '合并',
          processor: 'merge',
          config: {
            format: 'mp4',
            faststart: false,
            merge_chat: true
          },
          dependsOn: ['remux'],
          retry: { maxAttempts: 2, initialDelayMs: 100, maxDelayMs: 1000, multiplier: 2 },
          timeoutSecs: 60,
          forwardToNextStage: true
        }
      ],
      settings: {
        maxConcurrency: 3,
        timeoutSecs: null,
        retry: { maxAttempts: 1, initialDelayMs: 1000, maxDelayMs: 30000, multiplier: 2 }
      }
    });
    expect(values.steps[0]).toMatchObject({
      id: 'merge',
      name: '合并',
      processor: 'merge',
      dependsOn: ['remux'],
      retryEnabled: true,
      timeoutSecs: 60,
      forwardToNextStage: true,
      config: { format: 'mp4', faststart: false, overwrite: true },
      preservedConfig: { merge_chat: true }
    });
    expect(values.settings.maxConcurrency).toBe(3);
  });

  test('validates workflow structure, dependencies and settings', () => {
    expect(
      workflowFormToRequest({
        name: '',
        triggerStage: 'segment',
        steps: [],
        settings: {}
      }).ok
    ).toBe(false);

    const baseStep = defaultWorkflowStep([], 'remux', 'remux');
    expect(
      workflowFormToRequest({
        name: 'A',
        triggerStage: 'segment',
        steps: [baseStep, { ...baseStep, id: 'remux' }],
        settings: { maxConcurrency: 2 }
      }).ok
    ).toBe(false);

    expect(
      workflowFormToRequest({
        name: 'A',
        triggerStage: 'segment',
        steps: [{ ...baseStep, dependsOn: ['missing'] }],
        settings: { maxConcurrency: 2 }
      }).ok
    ).toBe(false);

    expect(
      workflowFormToRequest({
        name: 'A',
        triggerStage: 'segment',
        steps: [{ ...baseStep, dependsOn: ['remux'] }],
        settings: { maxConcurrency: 2 }
      }).ok
    ).toBe(false);

    expect(
      workflowFormToRequest({
        name: 'A',
        triggerStage: 'segment',
        steps: [
          {
            ...baseStep,
            processor: 'archive',
            config: { format: 'zip', compression_level: 12 }
          }
        ],
        settings: { maxConcurrency: 2 }
      }).ok
    ).toBe(false);

    expect(
      workflowFormToRequest({
        name: 'A',
        triggerStage: 'segment',
        steps: [
          {
            ...baseStep,
            processor: 'execute',
            config: { execute_mode: 'shell', command: '  ' }
          }
        ],
        settings: { maxConcurrency: 2 }
      }).ok
    ).toBe(false);

    expect(
      workflowFormToRequest({
        name: 'A',
        triggerStage: 'segment',
        steps: [baseStep],
        settings: { maxConcurrency: 0 }
      }).ok
    ).toBe(false);

    expect(
      workflowFormToRequest({
        name: 'A',
        triggerStage: 'segment',
        steps: [baseStep],
        settings: {
          maxConcurrency: 2,
          retry: { maxAttempts: 1, initialDelayMs: 1000, maxDelayMs: 500, multiplier: 2 }
        }
      }).ok
    ).toBe(false);
  });

  test('builds a workflow task request with structured metadata', () => {
    const built = createTaskFormToRequest({
      workflowId: ' wf-1 ',
      inputs: ' /a.ts\n\n/b.ts ',
      roomId: ' room-1 ',
      liveSessionId: '',
      recordingSegmentId: 'seg-1',
      metadata: {
        streamerName: ' 主播 ',
        platform: 'douyin',
        sessionTitle: '直播标题',
        sessionStart: '2026-01-01T00:00:00Z',
        manifest: [{ key: 'parts', valueType: 'number', value: 2 }],
        pairedOutputs: [' /a.ts']
      }
    });
    expect(built).toEqual({
      ok: true,
      value: {
        workflowId: 'wf-1',
        inputs: ['/a.ts', '/b.ts'],
        metadata: {
          streamerName: '主播',
          platform: 'douyin',
          sessionTitle: '直播标题',
          sessionStart: '2026-01-01T00:00:00Z',
          manifest: { parts: 2 },
          pairedOutputs: ['/a.ts']
        },
        roomId: 'room-1',
        liveSessionId: null,
        recordingSegmentId: 'seg-1'
      }
    });
    expect(createTaskFormToRequest({ workflowId: '' }).ok).toBe(false);
    expect(createTaskFormToRequest({ workflowId: 'wf-1' })).toEqual({
      ok: true,
      value: {
        workflowId: 'wf-1',
        inputs: [],
        metadata: {},
        roomId: null,
        liveSessionId: null,
        recordingSegmentId: null
      }
    });
    expect(
      createTaskFormToRequest({
        workflowId: 'wf-1',
        metadata: { manifest: [{ key: 'a', valueType: 'number', value: 'x' }] }
      }).ok
    ).toBe(false);
    expect(
      createTaskFormToRequest({
        workflowId: 'wf-1',
        metadata: { sessionStart: 'not-a-date' }
      }).ok
    ).toBe(false);
  });

  test('computes task progress and active status helpers', () => {
    expect(taskProgressPercent({ percent: 42.6 } as never)).toBe(43);
    expect(taskProgressPercent({ percent: 140 } as never)).toBe(100);
    expect(taskProgressPercent(undefined)).toBe(0);
    expect(
      taskProgressSummary({
        completedSteps: 1,
        totalSteps: 3,
        failedSteps: 1,
        skippedSteps: 0,
        runningSteps: 1,
        pendingSteps: 0,
        percent: 33
      })
    ).toBe('1/3 步完成 · 1 步失败');
    expect(taskStatusTag('running')).toEqual({ label: '运行中', color: 'processing' });
    expect(isActiveTaskStatus('pending')).toBe(true);
    expect(isActiveTaskStatus('succeeded')).toBe(false);
    expect(
      hasActiveWorkflowTasks([
        { status: 'succeeded' } as WorkflowTaskResponse,
        { status: 'running' } as WorkflowTaskResponse
      ])
    ).toBe(true);
    expect(hasActiveWorkflowTasks([{ status: 'failed' } as WorkflowTaskResponse])).toBe(false);
  });
});
