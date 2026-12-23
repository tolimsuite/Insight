import type { ThemeConfig } from 'antd';

const fontFamily =
  '-apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", sans-serif';

export const themeConfig: ThemeConfig = {
  token: {
    colorPrimary: '#1f5bd8',
    colorInfo: '#1f5bd8',
    colorSuccess: '#15803d',
    colorWarning: '#b45309',
    colorError: '#dc2626',
    colorBgLayout: '#f4f7fb',
    colorBgContainer: '#ffffff',
    colorBorderSecondary: '#e6ebf5',
    borderRadius: 10,
    fontFamily
  }
};
