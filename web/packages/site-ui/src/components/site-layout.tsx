import { DoubleLeftOutlined, DoubleRightOutlined, MenuOutlined } from '@ant-design/icons';
import { ProLayout } from '@ant-design/pro-components';
import type { MenuDataItem, ProLayoutProps } from '@ant-design/pro-components';
import { Tooltip } from 'antd';
import { useLayoutEffect, useRef, useState } from 'react';
import type { CSSProperties, ReactElement, ReactNode } from 'react';

import { ThemeToggle } from '../theme/theme-toggle';
import { AmbientGlow } from './ambient-glow';
import { PageTransition } from './page-transition';

const LAYOUT_TOKEN: NonNullable<ProLayoutProps['token']> = {
  bgLayout: 'transparent',
  colorPrimary: 'var(--insight-accent)',
  sider: {
    colorMenuBackground: 'transparent',
    menuHeight: 40,
    colorBgMenuItemCollapsedElevated: 'var(--insight-surface-raised)',
    colorMenuItemDivider: 'transparent',
    colorBgMenuItemHover: 'var(--insight-fill-subtle)',
    colorBgMenuItemActive: 'var(--insight-fill)',
    colorBgMenuItemSelected: 'var(--insight-accent-soft)',
    colorTextMenuSelected: 'var(--insight-accent-text)',
    colorTextMenuItemHover: 'var(--insight-text)',
    colorTextMenuActive: 'var(--insight-text)',
    colorTextMenu: 'var(--insight-text-secondary)',
    colorTextMenuSecondary: 'var(--insight-text-tertiary)',
    colorTextMenuTitle: 'var(--insight-text)',
    colorTextSubMenuSelected: 'var(--insight-accent-text)',
    colorTextCollapsedButton: 'var(--insight-text-tertiary)',
    colorTextCollapsedButtonHover: 'var(--insight-text)',
    colorBgCollapsedButton: 'transparent',
    paddingInlineLayoutMenu: 8,
    paddingBlockLayoutMenu: 8
  },
  header: {
    colorBgHeader: 'var(--insight-bg)',
    colorBgScrollHeader: 'var(--insight-glass)',
    colorHeaderTitle: 'var(--insight-text)',
    colorBgMenuItemHover: 'var(--insight-fill-subtle)',
    colorBgMenuElevated: 'var(--insight-surface)',
    colorBgMenuItemSelected: 'var(--insight-accent-soft)',
    colorTextMenuSelected: 'var(--insight-accent-text)',
    colorTextMenuActive: 'var(--insight-text)',
    colorTextMenu: 'var(--insight-text-secondary)',
    colorTextMenuSecondary: 'var(--insight-text-tertiary)',
    colorBgRightActionsItemHover: 'var(--insight-fill-subtle)',
    colorTextRightActionsItem: 'var(--insight-text-secondary)',
    heightLayoutHeader: 56
  },
  pageContainer: {
    colorBgPageContainer: 'transparent',
    colorBgPageContainerFixed: 'transparent',
    paddingInlinePageContainerContent: 24,
    paddingBlockPageContainerContent: 24
  }
};

export interface SiteLayoutProps {
  title: string;
  logoSrc: string;
  pathname: string;
  routes: MenuDataItem[];
  children: ReactNode;
  transitionKey?: string;
  fill?: boolean;
  userMenuRender?: (compact: boolean) => ReactNode;
  menuContentRender?: ProLayoutProps['menuContentRender'];
  menuItemRender?: ProLayoutProps['menuItemRender'];
  onMenuHeaderClick?: () => void;
  collapsed?: boolean;
  onCollapse?: (collapsed: boolean) => void;
}

export function SiteLayout({
  title,
  logoSrc,
  pathname,
  routes,
  children,
  transitionKey,
  fill = false,
  userMenuRender,
  menuContentRender,
  menuItemRender,
  onMenuHeaderClick,
  collapsed,
  onCollapse
}: SiteLayoutProps): ReactElement {
  const scrollAreaRef = useRef<HTMLDivElement | null>(null);
  const [scrollbarGutter, setScrollbarGutter] = useState(0);
  const activeTransitionKey = transitionKey ?? pathname;
  const collapseProps = collapsed === undefined ? {} : { collapsed, onCollapse };

  useLayoutEffect(() => {
    const area = scrollAreaRef.current;
    if (!area) {
      return undefined;
    }
    const syncGutter = (): void => {
      setScrollbarGutter(area.offsetWidth - area.clientWidth);
    };
    syncGutter();
    const observer = new ResizeObserver(syncGutter);
    observer.observe(area);
    window.addEventListener('resize', syncGutter);
    return () => {
      observer.disconnect();
      window.removeEventListener('resize', syncGutter);
    };
  }, []);

  useLayoutEffect(() => {
    if (scrollAreaRef.current) {
      scrollAreaRef.current.scrollTop = 0;
    }
  }, [pathname]);

  const viewportStyle = {
    '--insight-scrollbar-gutter': `${scrollbarGutter}px`
  } as CSSProperties;

  const logo = (
    <img
      alt=""
      aria-hidden="true"
      draggable={false}
      src={logoSrc}
      style={{ display: 'block', width: 32, height: 32, objectFit: 'contain' }}
    />
  );

  return (
    <>
      <AmbientGlow fixed />
      <ProLayout
        className="insight-pro-layout"
        layout="side"
        navTheme="light"
        title={title}
        logo={logo}
        fixSiderbar
        fixedHeader
        siderWidth={240}
        location={{ pathname }}
        route={{ routes }}
        footerRender={false}
        token={LAYOUT_TOKEN}
        contentStyle={{ padding: 0, background: 'transparent' }}
        menuHeaderRender={(_logo, _title, headerProps) => {
          const isCollapsed = Boolean(headerProps?.collapsed);
          const toggleLabel = isCollapsed ? '展开侧栏' : '收起侧栏';
          return (
            <div
              className={
                isCollapsed ? 'insight-sider-header insight-sider-header-collapsed' : 'insight-sider-header'
              }
            >
              {isCollapsed ? (
                <img alt={title} className="insight-brand-mark" src={logoSrc} />
              ) : (
                <span className="insight-sider-brand">
                  <img
                    alt=""
                    aria-hidden="true"
                    className="insight-sider-brand-logo"
                    height={32}
                    src={logoSrc}
                    width={32}
                  />
                  <span className="insight-sider-brand-name">{title}</span>
                </span>
              )}
              {!headerProps?.isMobile && (
                <Tooltip title={toggleLabel}>
                  <button
                    type="button"
                    className="insight-collapse-button"
                    aria-label={toggleLabel}
                    aria-expanded={!isCollapsed}
                    onClick={(event) => {
                      event.stopPropagation();
                      headerProps?.onCollapse?.(!isCollapsed);
                    }}
                  >
                    {isCollapsed ? (
                      <DoubleRightOutlined aria-hidden="true" style={{ fontSize: 16 }} />
                    ) : (
                      <DoubleLeftOutlined aria-hidden="true" style={{ fontSize: 16 }} />
                    )}
                  </button>
                </Tooltip>
              )}
            </div>
          );
        }}
        collapsedButtonRender={false}
        onMenuHeaderClick={onMenuHeaderClick}
        headerRender={(headerProps) => (
          <div className="insight-mobile-header">
            <button
              type="button"
              className="insight-mobile-menu-button"
              aria-label={headerProps.collapsed ? '展开侧栏' : '收起侧栏'}
              aria-expanded={!headerProps.collapsed}
              onClick={() => headerProps.onCollapse?.(!headerProps.collapsed)}
            >
              <MenuOutlined aria-hidden="true" />
            </button>
            <span className="insight-mobile-brand">
              <img
                alt=""
                aria-hidden="true"
                className="insight-mobile-brand-logo"
                height={28}
                src={logoSrc}
                width={28}
              />
              <span className="insight-mobile-brand-name">{title}</span>
            </span>
            <div className="insight-mobile-header-actions">
              <ThemeToggle />
              {userMenuRender?.(true)}
            </div>
          </div>
        )}
        menuFooterRender={(footerProps) => {
          const isCollapsed = Boolean(footerProps?.collapsed);
          return (
            <div
              className={
                isCollapsed
                  ? 'insight-sider-footer insight-sider-footer-collapsed'
                  : 'insight-sider-footer'
              }
            >
              <ThemeToggle />
              <div
                className={
                  isCollapsed ? 'insight-sider-user insight-sider-user-collapsed' : 'insight-sider-user'
                }
              >
                {userMenuRender?.(isCollapsed)}
              </div>
            </div>
          );
        }}
        menuContentRender={menuContentRender}
        menuItemRender={menuItemRender}
        {...collapseProps}
      >
        <div className="insight-viewport" style={viewportStyle}>
          <div aria-hidden="true" className="insight-workspace" />
          <div className="insight-scroll-area" ref={scrollAreaRef}>
            <PageTransition
              key={activeTransitionKey}
              className={
                fill
                  ? 'insight-layout-transition insight-layout-transition-fill'
                  : 'insight-layout-transition'
              }
              transitionKey={activeTransitionKey}
            >
              {children}
            </PageTransition>
          </div>
        </div>
      </ProLayout>
    </>
  );
}
