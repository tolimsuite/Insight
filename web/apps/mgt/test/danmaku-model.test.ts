import { describe, expect, test } from 'bun:test';

import {
  assOptionsFormToDto,
  danmakuKindColor,
  danmakuKindLabel,
  defaultAssOptionsFormValues,
  formatMilliYuan
} from '../src/modules/room-detail/danmaku-model';

describe('danmaku model helpers', () => {
  test('converts structured ASS options to the API DTO', () => {
    const defaults = assOptionsFormToDto(defaultAssOptionsFormValues());
    expect(defaults.ok).toBe(true);
    if (defaults.ok) {
      expect(defaults.value).toMatchObject({
        width: 1920,
        height: 1080,
        fontName: 'Microsoft YaHei',
        fontSize: 38,
        opacity: 180,
        scrollSpeed: 'bilibili_smooth',
        showMsgbox: true,
        saveBlocked: true,
        blacklistRules: []
      });
    }

    const custom = assOptionsFormToDto({
      ...defaultAssOptionsFormValues(),
      width: 1280,
      height: 720,
      fontName: ' 思源黑体 ',
      fontSize: 32,
      opacity: 200,
      scrollSpeed: 'constant_duration',
      showUsernames: true,
      blockTop: true,
      blacklistRules: [' 关键词 ', ' '],
      blacklistRegex: true
    });
    expect(custom.ok).toBe(true);
    if (custom.ok) {
      expect(custom.value).toMatchObject({
        width: 1280,
        height: 720,
        fontName: '思源黑体',
        fontSize: 32,
        opacity: 200,
        scrollSpeed: 'constant_duration',
        showUsernames: true,
        blockTop: true,
        blacklistRules: ['关键词'],
        blacklistRegex: true
      });
    }

    expect(
      assOptionsFormToDto({ ...defaultAssOptionsFormValues(), opacity: 0 }).ok
    ).toBe(false);
    expect(
      assOptionsFormToDto({ ...defaultAssOptionsFormValues(), scrollSpeed: 'fast' }).ok
    ).toBe(false);
    expect(
      assOptionsFormToDto({ ...defaultAssOptionsFormValues(), displayArea: 1.5 }).ok
    ).toBe(false);
    expect(
      assOptionsFormToDto({ ...defaultAssOptionsFormValues(), fontName: ' ' }).ok
    ).toBe(false);
    expect(
      assOptionsFormToDto({ ...defaultAssOptionsFormValues(), density: -2 }).ok
    ).toBe(false);
    expect(assOptionsFormToDto(undefined).ok).toBe(true);
  });

  test('formats milli-yuan and danmaku kinds', () => {
    expect(formatMilliYuan(1500)).toBe('¥1.50');
    expect(formatMilliYuan(null)).toBe('—');
    expect(danmakuKindLabel('superchat')).toBe('SuperChat');
    expect(danmakuKindLabel('custom')).toBe('custom');
    expect(danmakuKindColor('gift')).toBe('gold');
  });
});
