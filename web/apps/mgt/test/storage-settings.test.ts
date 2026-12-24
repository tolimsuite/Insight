import { describe, expect, test } from 'bun:test';
import type { ObjectStorageSettingsResponse } from '@insight/api-client';

import { initialStorageFormValues, storageSettingsRequest } from '../src/modules/settings/model';

const settings: ObjectStorageSettingsResponse = {
  provider: 'filesystem',
  bucket: 'local',
  root: 'data/recordings',
  endpoint: '',
  region: '',
  credentialsConfigured: false,
  source: 'environment',
  credentialKeyConfigured: true
};

describe('storage settings form model', () => {
  test('starts with blank credential fields so secrets are never prefilled', () => {
    const values = initialStorageFormValues(settings);
    expect(values.provider).toBe('filesystem');
    expect(values.bucket).toBe('local');
    expect(values.accessKeyId).toBe('');
    expect(values.secretAccessKey).toBe('');
  });

  test('sends only the fields of the selected provider and null for blank credentials', () => {
    const request = storageSettingsRequest({
      provider: 's3',
      bucket: ' recorded ',
      root: 'ignored',
      endpoint: ' https://s3.example ',
      region: ' us-east-1 ',
      accessKeyId: '',
      secretAccessKey: '   '
    });
    expect(request).toEqual({
      provider: 's3',
      bucket: 'recorded',
      root: '',
      endpoint: 'https://s3.example',
      region: 'us-east-1',
      accessKeyId: null,
      secretAccessKey: null
    });
  });

  test('filesystem settings never forward remote endpoint or credentials', () => {
    const request = storageSettingsRequest({
      provider: 'filesystem',
      bucket: 'local',
      root: ' /data/recordings ',
      endpoint: 'https://left-over.example',
      region: 'us-east-1',
      accessKeyId: 'old-access',
      secretAccessKey: 'old-secret'
    });
    expect(request.root).toBe('/data/recordings');
    expect(request.endpoint).toBe('');
    expect(request.region).toBe('');
    expect(request.accessKeyId).toBeNull();
    expect(request.secretAccessKey).toBeNull();
  });
});
