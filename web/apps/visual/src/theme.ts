import { theme as antdTheme } from 'antd';
import type { ThemeConfig } from 'antd';

const fontFamily =
  '-apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", sans-serif';

export const themeConfig: ThemeConfig = {
  algorithm: antdTheme.darkAlgorithm,
  token: {
    colorPrimary: '#4fd1c5',
    colorInfo: '#38bdf8',
    colorSuccess: '#34d399',
    colorWarning: '#fbbf24',
    colorError: '#f87171',
    colorBgBase: '#060b13',
    colorBgLayout: '#060b13',
    colorBgContainer: '#0d1624',
    colorBorder: '#223047',
    colorBorderSecondary: '#1a2638',
    colorText: '#e8eef7',
    colorTextSecondary: '#a4b3c7',
    borderRadius: 12,
    fontFamily
  }
};
