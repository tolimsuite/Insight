import { ConfigProvider } from 'antd';
import type { ConfigProviderProps } from 'antd';
import { useLayoutEffect, useMemo } from 'react';
import type { ReactElement, ReactNode } from 'react';

import { getSiteThemeConfig, useThemeMode } from './theme';
import './tokens.css';
import './ui.css';

export interface SiteThemeProviderProps {
  children: ReactNode;
  locale?: ConfigProviderProps['locale'];
}

export function SiteThemeProvider({ children, locale }: SiteThemeProviderProps): ReactElement {
  const { resolved } = useThemeMode();
  const themeConfig = useMemo(() => getSiteThemeConfig(resolved), [resolved]);

  useLayoutEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = resolved;
    root.style.colorScheme = resolved;
    ConfigProvider.config({
      holderRender: (holderChildren) => (
        <ConfigProvider locale={locale} theme={themeConfig}>
          {holderChildren}
        </ConfigProvider>
      )
    });
    return () => {
      ConfigProvider.config({ holderRender: undefined });
    };
  }, [locale, resolved, themeConfig]);

  return (
    <ConfigProvider locale={locale} theme={themeConfig}>
      {children}
    </ConfigProvider>
  );
}
