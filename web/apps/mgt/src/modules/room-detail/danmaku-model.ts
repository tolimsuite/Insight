import type { DanmakuAssOptionsDto } from '@insight/api-client';

import type { JsonBuildResult } from '@/utils/json';

const KIND_LABELS: Record<string, string> = {
  chat: '聊天',
  gift: '礼物',
  superchat: 'SuperChat',
  guard: '上舰',
  enter: '进入'
};

const KIND_COLORS: Record<string, string> = {
  chat: 'default',
  gift: 'gold',
  superchat: 'orange',
  guard: 'purple',
  enter: 'blue'
};

export function danmakuKindLabel(kind: string): string {
  return KIND_LABELS[kind] ?? kind;
}

export function danmakuKindColor(kind: string): string {
  return KIND_COLORS[kind] ?? 'default';
}

export function formatMilliYuan(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return '—';
  }
  return new Intl.NumberFormat('zh-CN', {
    style: 'currency',
    currency: 'CNY',
    minimumFractionDigits: 2
  }).format(value / 1000);
}

export const ASS_SCROLL_SPEED_OPTIONS = [
  { label: 'B 站平滑（bilibili_smooth）', value: 'bilibili_smooth' },
  { label: '固定时长（constant_duration）', value: 'constant_duration' }
];

export interface AssOptionsFormValues {
  width?: number | null;
  height?: number | null;
  fontName?: string;
  fontSize?: number | null;
  opacity?: number | null;
  scrollTimeSecs?: number | null;
  fixTimeSecs?: number | null;
  scrollSpeed?: string;
  density?: number | null;
  displayArea?: number | null;
  scrollArea?: number | null;
  showUsernames?: boolean;
  showMsgbox?: boolean;
  giftMinPrice?: number | null;
  blockR2l?: boolean;
  blockL2r?: boolean;
  blockTop?: boolean;
  blockBottom?: boolean;
  blockSpecial?: boolean;
  blockColor?: boolean;
  blockRepeat?: boolean;
  blacklistRules?: string[];
  blacklistRegex?: boolean;
  saveBlocked?: boolean;
  writeUtf8Bom?: boolean;
}

export function defaultAssOptionsFormValues(): AssOptionsFormValues {
  return {
    width: 1920,
    height: 1080,
    fontName: 'Microsoft YaHei',
    fontSize: 38,
    opacity: 180,
    scrollTimeSecs: 12,
    fixTimeSecs: 5,
    scrollSpeed: 'bilibili_smooth',
    density: 0,
    displayArea: 1,
    scrollArea: 1,
    showUsernames: false,
    showMsgbox: true,
    giftMinPrice: 0,
    blockR2l: false,
    blockL2r: false,
    blockTop: false,
    blockBottom: false,
    blockSpecial: false,
    blockColor: false,
    blockRepeat: false,
    blacklistRules: [],
    blacklistRegex: false,
    saveBlocked: true,
    writeUtf8Bom: false
  };
}

function requireInteger(
  value: number | null | undefined,
  fallback: number,
  label: string,
  min: number,
  max?: number
): JsonBuildResult<number> {
  const resolved = value === undefined || value === null ? fallback : value;
  if (
    typeof resolved !== 'number' ||
    !Number.isInteger(resolved) ||
    resolved < min ||
    (max !== undefined && resolved > max)
  ) {
    const range = max === undefined ? `大于等于 ${min}` : `${min} 到 ${max}`;
    return { ok: false, error: `${label}必须是${range}的整数` };
  }
  return { ok: true, value: resolved };
}

function requireNumber(
  value: number | null | undefined,
  fallback: number,
  label: string,
  options: { min?: number; exclusiveMin?: boolean; max?: number } = {}
): JsonBuildResult<number> {
  const resolved = value === undefined || value === null ? fallback : value;
  const min = options.min ?? 0;
  const tooSmall = options.exclusiveMin ? resolved <= min : resolved < min;
  if (
    typeof resolved !== 'number' ||
    !Number.isFinite(resolved) ||
    tooSmall ||
    (options.max !== undefined && resolved > options.max)
  ) {
    return { ok: false, error: `${label}超出允许范围` };
  }
  return { ok: true, value: resolved };
}

export function assOptionsFormToDto(
  values: AssOptionsFormValues | undefined
): JsonBuildResult<DanmakuAssOptionsDto> {
  const form = values ?? defaultAssOptionsFormValues();
  const width = requireInteger(form.width, 1920, '画布宽度', 1, 100_000);
  if (!width.ok) return width;
  const height = requireInteger(form.height, 1080, '画布高度', 1, 100_000);
  if (!height.ok) return height;
  const fontName = (form.fontName ?? '').trim();
  if (!fontName) {
    return { ok: false, error: '字体名称不能为空' };
  }
  const fontSize = requireInteger(form.fontSize, 38, '字体大小', 1, 4096);
  if (!fontSize.ok) return fontSize;
  const opacity = requireInteger(form.opacity, 180, '不透明度', 1, 255);
  if (!opacity.ok) return opacity;
  const scrollTime = requireNumber(form.scrollTimeSecs, 12, '滚动时长', {
    min: 0,
    exclusiveMin: true
  });
  if (!scrollTime.ok) return scrollTime;
  const fixTime = requireNumber(form.fixTimeSecs, 5, '固定弹幕时长', {
    min: 0,
    exclusiveMin: true
  });
  if (!fixTime.ok) return fixTime;
  const scrollSpeed = form.scrollSpeed ?? 'bilibili_smooth';
  if (scrollSpeed !== 'bilibili_smooth' && scrollSpeed !== 'constant_duration') {
    return { ok: false, error: '滚动速度策略无效' };
  }
  const density = requireInteger(form.density, 0, '密度模式', -1);
  if (!density.ok) return density;
  const displayArea = requireNumber(form.displayArea, 1, '显示区域占比', {
    min: 0,
    exclusiveMin: true,
    max: 1
  });
  if (!displayArea.ok) return displayArea;
  const scrollArea = requireNumber(form.scrollArea, 1, '滚动区域占比', {
    min: 0,
    exclusiveMin: true,
    max: 1
  });
  if (!scrollArea.ok) return scrollArea;
  const giftMinPrice = requireNumber(form.giftMinPrice, 0, '礼物卡片最低金额', { min: 0 });
  if (!giftMinPrice.ok) return giftMinPrice;
  const blacklistRules = (form.blacklistRules ?? [])
    .map((rule) => rule.trim())
    .filter((rule) => rule.length > 0);
  return {
    ok: true,
    value: {
      width: width.value,
      height: height.value,
      fontName,
      fontSize: fontSize.value,
      opacity: opacity.value,
      scrollTimeSecs: scrollTime.value,
      fixTimeSecs: fixTime.value,
      scrollSpeed,
      density: density.value,
      displayArea: displayArea.value,
      scrollArea: scrollArea.value,
      showUsernames: form.showUsernames ?? false,
      showMsgbox: form.showMsgbox ?? true,
      giftMinPrice: giftMinPrice.value,
      blockR2l: form.blockR2l ?? false,
      blockL2r: form.blockL2r ?? false,
      blockTop: form.blockTop ?? false,
      blockBottom: form.blockBottom ?? false,
      blockSpecial: form.blockSpecial ?? false,
      blockColor: form.blockColor ?? false,
      blockRepeat: form.blockRepeat ?? false,
      blacklistRules,
      blacklistRegex: form.blacklistRegex ?? false,
      saveBlocked: form.saveBlocked ?? true,
      writeUtf8Bom: form.writeUtf8Bom ?? false
    }
  };
}
