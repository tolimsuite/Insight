import {
  BilibiliOutlined,
  CameraOutlined,
  DesktopOutlined,
  FireOutlined,
  GlobalOutlined,
  HeartOutlined,
  PlayCircleOutlined,
  RocketOutlined,
  SmileOutlined,
  StarOutlined,
  TikTokOutlined,
  TwitchOutlined,
  TwitterOutlined,
  VideoCameraOutlined,
  WeiboOutlined
} from '@ant-design/icons';
import type { ReactElement, ReactNode } from 'react';
import { Avatar, Space, Typography, theme } from 'antd';

import { platformLabel } from '@/utils/platforms';

const PLATFORM_ICONS: Record<string, ReactNode> = {
  bilibili: <BilibiliOutlined />,
  douyin: <TikTokOutlined />,
  douyu: <VideoCameraOutlined />,
  huya: <FireOutlined />,
  twitch: <TwitchOutlined />,
  tiktok: <TikTokOutlined />,
  soop: <RocketOutlined />,
  bigo: <SmileOutlined />,
  acfun: <StarOutlined />,
  pandatv: <DesktopOutlined />,
  picarto: <CameraOutlined />,
  redbook: <HeartOutlined />,
  twitcasting: <TwitterOutlined />,
  weibo: <WeiboOutlined />,
  streamlink: <GlobalOutlined />
};

function platformIcon(platform: string): ReactNode {
  return PLATFORM_ICONS[platform] ?? <PlayCircleOutlined />;
}

interface PlatformBadgeProps {
  platform: string;
  size?: number;
  showCode?: boolean;
}

export function PlatformBadge({
  platform,
  size = 32,
  showCode = true
}: PlatformBadgeProps): ReactElement {
  const { token } = theme.useToken();
  return (
    <Space align="center" size={10}>
      <Avatar
        size={size}
        shape="square"
        icon={platformIcon(platform)}
        style={{ backgroundColor: token.colorPrimaryBg, color: token.colorPrimary }}
      />
      <div>
        <Typography.Text strong>{platformLabel(platform)}</Typography.Text>
        {showCode ? (
          <Typography.Text type="secondary" style={{ display: 'block', fontSize: 12 }}>
            {platform}
          </Typography.Text>
        ) : null}
      </div>
    </Space>
  );
}
