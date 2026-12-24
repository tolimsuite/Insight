import type { ObjectStorageSettingsRequest, ObjectStorageSettingsResponse } from '@insight/api-client';

export type StorageProviderValue = 'filesystem' | 'oss' | 'cos' | 's3';

export interface StorageFormValues {
  provider: StorageProviderValue;
  bucket: string;
  root?: string;
  endpoint?: string;
  region?: string;
  accessKeyId?: string;
  secretAccessKey?: string;
}

export const STORAGE_PROVIDER_OPTIONS: { label: string; value: StorageProviderValue }[] = [
  { label: '本地文件系统', value: 'filesystem' },
  { label: '阿里云 OSS', value: 'oss' },
  { label: '腾讯云 COS', value: 'cos' },
  { label: 'S3 兼容（含七牛 Kodo）', value: 's3' }
];

export function isStorageProvider(value: string): value is StorageProviderValue {
  return STORAGE_PROVIDER_OPTIONS.some((option) => option.value === value);
}

export function initialStorageFormValues(settings: ObjectStorageSettingsResponse): StorageFormValues {
  return {
    provider: isStorageProvider(settings.provider) ? settings.provider : 'filesystem',
    bucket: settings.bucket,
    root: settings.root,
    endpoint: settings.endpoint,
    region: settings.region,
    accessKeyId: '',
    secretAccessKey: ''
  };
}

export function storageSettingsRequest(values: StorageFormValues): ObjectStorageSettingsRequest {
  const remote = values.provider !== 'filesystem';
  return {
    provider: values.provider,
    bucket: values.bucket.trim(),
    root: remote ? '' : (values.root ?? '').trim(),
    endpoint: remote ? (values.endpoint ?? '').trim() : '',
    region: values.provider === 's3' ? (values.region ?? '').trim() : '',
    accessKeyId: remote ? (values.accessKeyId?.trim() || null) : null,
    secretAccessKey: remote ? (values.secretAccessKey?.trim() || null) : null
  };
}
