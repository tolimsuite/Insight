import type { ProblemDetails } from '@insight/api-client';

interface ErrorResponse {
  response?: {
    data?: Partial<ProblemDetails>;
    status?: number;
  };
}

function errorResponse(error: unknown): ErrorResponse['response'] | undefined {
  if (typeof error !== 'object' || error === null) {
    return undefined;
  }
  return (error as ErrorResponse).response;
}

export function getApiErrorMessage(error: unknown, fallback = '请求失败，请稍后重试。'): string {
  const response = errorResponse(error);
  const data = response?.data;
  if (data && typeof data.detail === 'string' && data.detail.trim().length > 0) {
    return data.detail;
  }
  if (data && typeof data.title === 'string' && data.title.trim().length > 0) {
    return data.title;
  }
  if (response?.status === 401) {
    return '登录已失效，请重新登录。';
  }
  if (error instanceof Error && error.message.length > 0) {
    return error.message;
  }
  return fallback;
}

export function isApiErrorCode(error: unknown, code: string): boolean {
  return errorResponse(error)?.data?.code === code;
}
