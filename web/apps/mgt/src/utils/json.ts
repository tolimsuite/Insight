export type JsonParseResult =
  | { ok: true; value: unknown }
  | { ok: false; error: string };

export type JsonBuildResult<T> =
  | { ok: true; value: T }
  | { ok: false; error: string };

export interface JsonObjectParseOptions {
  allowEmpty?: boolean;
}

export type JsonObjectResult =
  | { ok: true; value: Record<string, unknown> | undefined }
  | { ok: false; error: string };

export function isJsonObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

export function parseJson(text: string | null | undefined): JsonParseResult {
  const trimmed = (text ?? '').trim();
  if (trimmed.length === 0) {
    return { ok: false, error: 'JSON 内容不能为空' };
  }
  try {
    return { ok: true, value: JSON.parse(trimmed) as unknown };
  } catch (error) {
    return {
      ok: false,
      error: error instanceof Error ? error.message : 'JSON 格式无效'
    };
  }
}

export function parseJsonObject(
  text: string | null | undefined,
  options: JsonObjectParseOptions = {}
): JsonObjectResult {
  const trimmed = (text ?? '').trim();
  if (trimmed.length === 0) {
    if (options.allowEmpty) {
      return { ok: true, value: undefined };
    }
    return { ok: false, error: 'JSON 对象不能为空' };
  }
  const parsed = parseJson(trimmed);
  if (!parsed.ok) {
    return parsed;
  }
  if (!isJsonObject(parsed.value)) {
    return { ok: false, error: '必须是 JSON 对象' };
  }
  return { ok: true, value: parsed.value };
}

export function parseJsonArray(text: string | null | undefined): JsonParseResult {
  const parsed = parseJson(text);
  if (!parsed.ok) {
    return parsed;
  }
  if (!Array.isArray(parsed.value)) {
    return { ok: false, error: '必须是 JSON 数组' };
  }
  return parsed;
}

export function formatJson(value: unknown): string {
  if (value === undefined) {
    return '';
  }
  try {
    return JSON.stringify(value, null, 2);
  } catch {
    return '';
  }
}

export function splitLines(value: string | null | undefined): string[] {
  return (value ?? '')
    .split(/[\n\r]+/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
}

export function splitList(value: string | null | undefined): string[] {
  return (value ?? '')
    .split(/[\n,，]+/)
    .map((item) => item.trim())
    .filter((item) => item.length > 0);
}
