import { theme } from 'antd';
import type { ReactElement } from 'react';

import { useDanmakuSettings } from '../hooks/use-danmaku-settings';
import type { DanmakuHeatModel } from '../model';

interface DanmakuHeatBarProps {
  heat?: DanmakuHeatModel;
}

export function DanmakuHeatBar({ heat }: DanmakuHeatBarProps): ReactElement | null {
  const { token } = theme.useToken();
  const { showHeatBar } = useDanmakuSettings();

  if (!heat || !showHeatBar || heat.total === 0) {
    return null;
  }

  return (
    <div
      role="img"
      aria-label={`弹幕热度分布，共 ${heat.total} 条弹幕，单格峰值 ${heat.maxCount} 条`}
      title={`弹幕热度：${heat.total} 条 · 峰值 ${heat.maxCount} 条`}
      style={{
        display: 'flex',
        alignItems: 'flex-end',
        gap: 1,
        height: 10,
        marginBottom: 4,
        padding: '1px 2px',
        borderRadius: token.borderRadiusSM,
        background: token.colorFillTertiary,
        border: `1px solid ${token.colorBorderSecondary}`,
        overflow: 'hidden'
      }}
    >
      {heat.buckets.map((bucket, index) => (
        <span
          key={index}
          aria-hidden
          style={{
            flex: '1 1 0',
            minWidth: 0,
            height: bucket.count > 0 ? Math.max(1.5, bucket.intensity * 8) : 1,
            borderRadius: 1,
            background: bucket.count > 0 ? token.colorPrimary : 'transparent',
            opacity: bucket.count > 0 ? 0.25 + bucket.intensity * 0.75 : 0
          }}
        />
      ))}
    </div>
  );
}
