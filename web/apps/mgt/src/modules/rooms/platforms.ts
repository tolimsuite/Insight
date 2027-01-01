export { PLATFORM_OPTIONS, platformLabel } from '@/utils/platforms';
export type { PlatformOption } from '@/utils/platforms';

export interface ParsedRoomUrl {
  platform: string;
  roomId: string;
}

function firstMatch(pathname: string, pattern: RegExp): string | undefined {
  return pathname.match(pattern)?.[1];
}

/**
 * Parse a room URL into a platform identifier and room/channel identifier.
 * Streamlink URLs are intentionally not auto-parsed: the user chooses the room id.
 */
export function parseRoomUrl(value: string): ParsedRoomUrl | undefined {
  let url: URL;
  try {
    url = new URL(value.trim());
  } catch {
    return undefined;
  }
  const host = url.hostname.toLowerCase().replace(/^www\./, '');
  const path = url.pathname.replace(/\/+$/, '');

  if (host === 'live.douyin.com') {
    const roomId = firstMatch(path, /^\/(\d+)$/);
    return roomId ? { platform: 'douyin', roomId } : undefined;
  }
  if (host === 'live.bilibili.com') {
    const roomId = firstMatch(path, /^\/(\d+)$/);
    return roomId ? { platform: 'bilibili', roomId } : undefined;
  }
  if (host === 'www.douyu.com' || host === 'douyu.com') {
    const roomId = firstMatch(path, /^\/(\d+)$/);
    return roomId ? { platform: 'douyu', roomId } : undefined;
  }
  if (host === 'huya.com') {
    const roomId = firstMatch(path, /^\/([^/]+)$/);
    return roomId ? { platform: 'huya', roomId } : undefined;
  }
  if (host === 'twitch.tv') {
    const roomId = firstMatch(path, /^\/([^/]+)$/);
    return roomId ? { platform: 'twitch', roomId } : undefined;
  }
  if (host === 'tiktok.com') {
    const roomId = firstMatch(path, /^\/@([^/]+)\/live$/);
    return roomId ? { platform: 'tiktok', roomId } : undefined;
  }
  if (host === 'play.sooplive.co.kr' || host === 'play.sooplive.com' || host === 'play.afreecatv.com') {
    const roomId = firstMatch(path, /^\/([^/]+)/);
    return roomId ? { platform: 'soop', roomId } : undefined;
  }
  if (host === 'bigo.tv') {
    const roomId = firstMatch(path, /^\/(?:[a-z]{2}\/)?(\d+)$/i);
    return roomId ? { platform: 'bigo', roomId } : undefined;
  }
  if (host === 'live.acfun.cn') {
    const roomId = firstMatch(path, /^\/live\/(\d+)$/);
    return roomId ? { platform: 'acfun', roomId } : undefined;
  }
  if (host === 'pandalive.co.kr') {
    const roomId = firstMatch(path, /^\/play\/([^/]+)$/);
    return roomId ? { platform: 'pandatv', roomId } : undefined;
  }
  if (host === 'picarto.tv') {
    const roomId = firstMatch(path, /^\/([^/]+)$/);
    return roomId ? { platform: 'picarto', roomId } : undefined;
  }
  if (host === 'xiaohongshu.com' || host === 'rednote.com') {
    const roomId = firstMatch(path, /^\/livestream\/([^/]+)$/);
    return roomId ? { platform: 'redbook', roomId } : undefined;
  }
  if (host === 'xhslink.com' || host === 'xhslink.cn') {
    const roomId = firstMatch(path, /^\/[moan]\/([^/]+)$/);
    return roomId ? { platform: 'redbook', roomId } : undefined;
  }
  if (host === 'twitcasting.tv') {
    const roomId = firstMatch(path, /^\/([^/]+)$/);
    return roomId ? { platform: 'twitcasting', roomId } : undefined;
  }
  if (host === 'weibo.com' || host === 'm.weibo.cn') {
    const roomId = firstMatch(path, /^\/u\/(\d+)$/) ?? firstMatch(path, /^\/l\/wblive\/p\/show\/([^/]+)$/);
    return roomId ? { platform: 'weibo', roomId } : undefined;
  }
  return undefined;
}
