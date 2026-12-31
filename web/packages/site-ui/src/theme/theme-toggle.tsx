import { DesktopOutlined, MoonOutlined, SunOutlined } from '@ant-design/icons';
import { Button, Dropdown, Tooltip } from 'antd';
import type { MenuProps } from 'antd';
import type { ReactElement } from 'react';

import { useThemeMode } from './theme';
import type { ThemeMode } from './theme';

const MODE_LABEL: Record<ThemeMode, string> = {
  light: '浅色',
  dark: '深色',
  system: '跟随系统'
};

const MODE_ICON: Record<ThemeMode, ReactElement> = {
  light: <SunOutlined style={{ fontSize: 16 }} aria-hidden="true" />,
  dark: <MoonOutlined style={{ fontSize: 16 }} aria-hidden="true" />,
  system: <DesktopOutlined style={{ fontSize: 16 }} aria-hidden="true" />
};

export interface ThemeToggleProps {
  className?: string;
}

export function ThemeToggle({ className }: ThemeToggleProps): ReactElement {
  const { mode, setMode } = useThemeMode();
  const Icon = mode === 'light' ? SunOutlined : mode === 'dark' ? MoonOutlined : DesktopOutlined;
  const items: MenuProps['items'] = (['light', 'dark', 'system'] as const).map((option) => ({
    key: option,
    icon: MODE_ICON[option],
    label: MODE_LABEL[option]
  }));

  return (
    <Tooltip title="切换主题">
      <Dropdown
        trigger={['click']}
        menu={{
          items,
          selectable: true,
          selectedKeys: [mode],
          onClick: ({ key }) => {
            setMode(key as ThemeMode);
          }
        }}
      >
        <Button
          type="text"
          shape="circle"
          className={className}
          aria-label="切换主题"
          icon={<Icon style={{ fontSize: 18 }} aria-hidden="true" />}
        />
      </Dropdown>
    </Tooltip>
  );
}
