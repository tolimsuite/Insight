export interface PlatformOption {
  value: string;
  label: string;
}

export const PLATFORM_OPTIONS: PlatformOption[] = [
  { value: 'bilibili', label: '哔哩哔哩' },
  { value: 'douyin', label: '抖音' },
  { value: 'douyu', label: '斗鱼' },
  { value: 'huya', label: '虎牙' },
  { value: 'twitch', label: 'Twitch' },
  { value: 'tiktok', label: 'TikTok' },
  { value: 'soop', label: 'SOOP' },
  { value: 'bigo', label: 'Bigo Live' },
  { value: 'acfun', label: 'AcFun' },
  { value: 'pandatv', label: 'PandaTV' },
  { value: 'picarto', label: 'Picarto' },
  { value: 'redbook', label: '小红书' },
  { value: 'twitcasting', label: 'TwitCasting' },
  { value: 'weibo', label: '微博' },
  { value: 'streamlink', label: 'Streamlink（其他站点）' }
];

export function platformLabel(value: string): string {
  return PLATFORM_OPTIONS.find((option) => option.value === value)?.label ?? value;
}
