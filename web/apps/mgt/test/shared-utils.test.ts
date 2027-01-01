import { describe, expect, test } from 'bun:test';

import {
  formatJson,
  parseJsonArray,
  parseJsonObject,
  splitLines,
  splitList
} from '../src/utils/json';
import { hasMorePageTotal } from '../src/utils/pagination';
import { platformLabel } from '../src/utils/platforms';

describe('json helpers', () => {
  test('parses JSON objects and rejects invalid or non-object input', () => {
    const ok = parseJsonObject('{ "a": 1 }');
    expect(ok).toEqual({ ok: true, value: { a: 1 } });
    expect(parseJsonObject('not json').ok).toBe(false);
    expect(parseJsonObject('[1, 2]').ok).toBe(false);
    expect(parseJsonObject('   ').ok).toBe(false);
    expect(parseJsonObject('   ', { allowEmpty: true })).toEqual({
      ok: true,
      value: undefined
    });
  });

  test('parses arrays and formats JSON safely', () => {
    expect(parseJsonArray('[{"id":"a"}]')).toEqual({ ok: true, value: [{ id: 'a' }] });
    expect(parseJsonArray('{"id":"a"}').ok).toBe(false);
    expect(formatJson({ a: 1 })).toBe('{\n  "a": 1\n}');
    expect(formatJson(undefined)).toBe('');
  });

  test('splits lines and comma-separated lists', () => {
    expect(splitLines(' a \n\n b \r\nc ')).toEqual(['a', 'b', 'c']);
    expect(splitList('a, b，c\n')).toEqual(['a', 'b', 'c']);
  });
});

describe('pagination helper', () => {
  test('computes totals for hasMore APIs', () => {
    expect(hasMorePageTotal(1, 20, 20, true)).toBe(21);
    expect(hasMorePageTotal(2, 20, 5, false)).toBe(25);
    expect(hasMorePageTotal(1, 20, 0, false)).toBe(0);
  });
});

describe('platform labels', () => {
  test('maps all platform codes and falls back to the raw code', () => {
    expect(platformLabel('douyin')).toBe('抖音');
    expect(platformLabel('streamlink')).toBe('Streamlink（其他站点）');
    expect(platformLabel('custom')).toBe('custom');
  });
});
