import { describe, expect, it } from 'vitest';

import {
  SITE_CHART_PALETTE,
  SITE_CHART_RAMP,
  getSiteThemeConfig,
  normalizeThemeMode,
  resolveThemeMode
} from '../src/theme/theme';

describe('shared Insight theme', () => {
  it('normalizes unknown modes back to system', () => {
    expect(normalizeThemeMode('light')).toBe('light');
    expect(normalizeThemeMode('dark')).toBe('dark');
    expect(normalizeThemeMode('system')).toBe('system');
    expect(normalizeThemeMode('midnight')).toBe('system');
    expect(normalizeThemeMode(null)).toBe('system');
  });

  it('resolves the system mode from the dark preference', () => {
    expect(resolveThemeMode('system', false)).toBe('light');
    expect(resolveThemeMode('system', true)).toBe('dark');
    expect(resolveThemeMode('light', true)).toBe('light');
    expect(resolveThemeMode('dark', false)).toBe('dark');
  });

  it('keeps the BrainID orange palette and semantic surfaces', () => {
    const light = getSiteThemeConfig('light');
    expect(light.token?.colorPrimary).toBe('#ff7f16');
    expect(light.token?.colorBgLayout).toBe('#f9f8f4');
    expect(light.token?.colorBgContainer).toBe('#ffffff');
    expect(light.token?.borderRadius).toBe(10);
    expect(light.components?.Card?.bodyPadding).toBe(24);
    expect(light.components?.Button?.fontWeight).toBe(500);

    const dark = getSiteThemeConfig('dark');
    expect(dark.token?.colorPrimary).toBe('#ff9d4d');
    expect(dark.token?.colorBgLayout).toBe('#141414');
    expect(dark.token?.colorBgContainer).toBe('#1f1f1f');
    expect(dark.token?.colorPrimaryBg).toBe('#3d2b1c');
  });

  it('exposes chart palettes for both themes', () => {
    expect(SITE_CHART_PALETTE.light[0]).toBe('#f07a28');
    expect(SITE_CHART_PALETTE.dark[0]).toBe('#ff9d4d');
    expect(SITE_CHART_RAMP.light).toHaveLength(5);
    expect(SITE_CHART_RAMP.dark).toHaveLength(5);
  });
});
