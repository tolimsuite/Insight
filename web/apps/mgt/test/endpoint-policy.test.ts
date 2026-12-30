import { describe, expect, test } from 'bun:test';
import type { EndpointPolicyResponse } from '@insight/api-client';

import {
  policyFormToRequest,
  policyToFormValues
} from '../src/modules/endpoint-detail/model';

const policy: EndpointPolicyResponse = {
  captureEnabled: true,
  activityEnabled: true,
  activityIntervalSecs: 10,
  processTrackingEnabled: true,
  communicationTrackingEnabled: true,
  internetTrackingEnabled: true,
  domainPolicyEnabled: true,
  blockedDomains: ['ads.example.com', '*.tracking.example.com'],
  allowedDomains: ['example.com'],
  screenRecordingEnabled: false,
  recordingFrameIntervalSecs: 10,
  dlpEnabled: true,
  clipboardDlpEnabled: true,
  blockSensitiveClipboard: false,
  sensitiveExtensions: ['doc', 'pdf'],
  sensitiveKeywords: ['机密', '薪酬'],
  watchedDirectories: ['/Users/shared'],
  remoteAssistanceEnabled: true
};

describe('endpoint policy form model', () => {
  test('converts policy arrays to newline text and back to full request', () => {
    const formValues = policyToFormValues(policy);
    expect(formValues.sensitiveExtensions).toBe('doc\npdf');
    expect(formValues.sensitiveKeywords).toBe('机密\n薪酬');
    expect(formValues.watchedDirectories).toBe('/Users/shared');
    expect(formValues.domainPolicyEnabled).toBe(true);
    expect(formValues.blockedDomains).toBe('ads.example.com\n*.tracking.example.com');
    expect(formValues.allowedDomains).toBe('example.com');
    expect(formValues.activityIntervalSecs).toBe(10);
    expect(formValues.screenRecordingEnabled).toBe(false);

    const request = policyFormToRequest({
      ...formValues,
      activityEnabled: false,
      activityIntervalSecs: 30,
      domainPolicyEnabled: false,
      recordingFrameIntervalSecs: 5,
      screenRecordingEnabled: true,
      blockedDomains: ' ads.example.com, *.tracking.example.com\nexample.org\n\n',
      allowedDomains: 'example.com，ok.example.com, ',
      sensitiveExtensions: 'doc, DOCX\npdf',
      sensitiveKeywords: '机密，薪酬\n离职',
      watchedDirectories: '/Users/shared, /Volumes/team'
    });
    expect(request).toEqual({
      captureEnabled: true,
      activityEnabled: false,
      activityIntervalSecs: 30,
      processTrackingEnabled: true,
      communicationTrackingEnabled: true,
      internetTrackingEnabled: true,
      domainPolicyEnabled: false,
      blockedDomains: ['ads.example.com', '*.tracking.example.com', 'example.org'],
      allowedDomains: ['example.com', 'ok.example.com'],
      screenRecordingEnabled: true,
      recordingFrameIntervalSecs: 5,
      dlpEnabled: true,
      clipboardDlpEnabled: true,
      blockSensitiveClipboard: false,
      remoteAssistanceEnabled: true,
      sensitiveExtensions: ['doc', 'DOCX', 'pdf'],
      sensitiveKeywords: ['机密', '薪酬', '离职'],
      watchedDirectories: ['/Users/shared', '/Volumes/team']
    });
  });

  test('sends empty arrays when text areas are cleared', () => {
    const request = policyFormToRequest({
      ...policyToFormValues(policy),
      blockedDomains: '  ',
      allowedDomains: '',
      sensitiveExtensions: '  ',
      sensitiveKeywords: '',
      watchedDirectories: ''
    });
    expect(request.blockedDomains).toEqual([]);
    expect(request.allowedDomains).toEqual([]);
    expect(request.sensitiveExtensions).toEqual([]);
    expect(request.sensitiveKeywords).toEqual([]);
    expect(request.watchedDirectories).toEqual([]);
  });
});
