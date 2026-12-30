import type { EndpointPolicyResponse, UpdateEndpointPolicyRequest } from '@insight/api-client';

import { joinListInput, splitListInput } from '@/utils/endpoints';

export interface PolicyFormValues {
  captureEnabled: boolean;
  activityEnabled: boolean;
  activityIntervalSecs: number;
  processTrackingEnabled: boolean;
  communicationTrackingEnabled: boolean;
  internetTrackingEnabled: boolean;
  domainPolicyEnabled: boolean;
  blockedDomains: string;
  allowedDomains: string;
  screenRecordingEnabled: boolean;
  recordingFrameIntervalSecs: number;
  dlpEnabled: boolean;
  clipboardDlpEnabled: boolean;
  blockSensitiveClipboard: boolean;
  remoteAssistanceEnabled: boolean;
  sensitiveExtensions: string;
  sensitiveKeywords: string;
  watchedDirectories: string;
}

export type PolicyBooleanField =
  | 'captureEnabled'
  | 'activityEnabled'
  | 'processTrackingEnabled'
  | 'communicationTrackingEnabled'
  | 'internetTrackingEnabled'
  | 'domainPolicyEnabled'
  | 'screenRecordingEnabled'
  | 'dlpEnabled'
  | 'clipboardDlpEnabled'
  | 'blockSensitiveClipboard'
  | 'remoteAssistanceEnabled';

export const POLICY_TOGGLE_FIELDS: { name: PolicyBooleanField; label: string }[] = [
  { name: 'captureEnabled', label: '启用采集' },
  { name: 'activityEnabled', label: '活动采集' },
  { name: 'processTrackingEnabled', label: '进程跟踪' },
  { name: 'communicationTrackingEnabled', label: '沟通跟踪' },
  { name: 'internetTrackingEnabled', label: '上网跟踪' },
  { name: 'domainPolicyEnabled', label: '按域名阻断访问策略' },
  { name: 'screenRecordingEnabled', label: '屏幕录像' },
  { name: 'dlpEnabled', label: '数据防泄密（DLP）' },
  { name: 'clipboardDlpEnabled', label: '剪贴板防泄密' },
  { name: 'blockSensitiveClipboard', label: '拦截敏感剪贴板' },
  { name: 'remoteAssistanceEnabled', label: '远程协助' }
];

export function policyToFormValues(policy: EndpointPolicyResponse): PolicyFormValues {
  return {
    captureEnabled: policy.captureEnabled,
    activityEnabled: policy.activityEnabled,
    activityIntervalSecs: policy.activityIntervalSecs,
    processTrackingEnabled: policy.processTrackingEnabled,
    communicationTrackingEnabled: policy.communicationTrackingEnabled,
    internetTrackingEnabled: policy.internetTrackingEnabled,
    domainPolicyEnabled: policy.domainPolicyEnabled,
    blockedDomains: joinListInput(policy.blockedDomains),
    allowedDomains: joinListInput(policy.allowedDomains),
    screenRecordingEnabled: policy.screenRecordingEnabled,
    recordingFrameIntervalSecs: policy.recordingFrameIntervalSecs,
    dlpEnabled: policy.dlpEnabled,
    clipboardDlpEnabled: policy.clipboardDlpEnabled,
    blockSensitiveClipboard: policy.blockSensitiveClipboard,
    remoteAssistanceEnabled: policy.remoteAssistanceEnabled,
    sensitiveExtensions: joinListInput(policy.sensitiveExtensions),
    sensitiveKeywords: joinListInput(policy.sensitiveKeywords),
    watchedDirectories: joinListInput(policy.watchedDirectories)
  };
}

export function policyFormToRequest(values: PolicyFormValues): UpdateEndpointPolicyRequest {
  return {
    captureEnabled: values.captureEnabled,
    activityEnabled: values.activityEnabled,
    activityIntervalSecs: values.activityIntervalSecs,
    processTrackingEnabled: values.processTrackingEnabled,
    communicationTrackingEnabled: values.communicationTrackingEnabled,
    internetTrackingEnabled: values.internetTrackingEnabled,
    domainPolicyEnabled: values.domainPolicyEnabled,
    blockedDomains: splitListInput(values.blockedDomains),
    allowedDomains: splitListInput(values.allowedDomains),
    screenRecordingEnabled: values.screenRecordingEnabled,
    recordingFrameIntervalSecs: values.recordingFrameIntervalSecs,
    dlpEnabled: values.dlpEnabled,
    clipboardDlpEnabled: values.clipboardDlpEnabled,
    blockSensitiveClipboard: values.blockSensitiveClipboard,
    remoteAssistanceEnabled: values.remoteAssistanceEnabled,
    sensitiveExtensions: splitListInput(values.sensitiveExtensions),
    sensitiveKeywords: splitListInput(values.sensitiveKeywords),
    watchedDirectories: splitListInput(values.watchedDirectories)
  };
}

export type EventTabKind =
  | 'activity'
  | 'communication'
  | 'process'
  | 'network'
  | 'file'
  | 'dlp'
  | 'system';

export const EVENT_TAB_KINDS: EventTabKind[] = [
  'activity',
  'communication',
  'process',
  'network',
  'file',
  'dlp',
  'system'
];

export const EVENT_PAGE_SIZE = 50;
export const COMMAND_PAGE_SIZE = 10;
export const RECORDING_PAGE_SIZE = 100;
export const PLAYBACK_INTERVAL_MS = 500;
