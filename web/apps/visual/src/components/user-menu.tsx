import { DownOutlined, LogoutOutlined } from '@ant-design/icons';
import { getApiErrorMessage } from '@insight/site-utils';
import { useAuth } from '@insight/site-authentication/react';
import { App, Avatar, Dropdown, Tag } from 'antd';
import type { MenuProps } from 'antd';
import type { ReactElement } from 'react';

export interface UserMenuProps {
  compact?: boolean;
}

export function UserMenu({ compact = false }: UserMenuProps): ReactElement {
  const { message } = App.useApp();
  const { currentUser, logout } = useAuth();
  const name = currentUser?.username ?? currentUser?.subject ?? '管理员';

  const handleLogout = async (): Promise<void> => {
    try {
      await logout();
    } catch (error) {
      message.error(getApiErrorMessage(error, '退出登录失败，请稍后重试。'));
    }
  };

  const items: MenuProps['items'] = [
    {
      key: 'identity',
      disabled: true,
      label: (
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
          {name}
          <Tag style={{ marginInlineEnd: 0 }}>管理员</Tag>
        </span>
      )
    },
    { type: 'divider' },
    { key: 'logout', icon: <LogoutOutlined />, label: '退出登录' }
  ];

  return (
    <Dropdown
      trigger={['click']}
      menu={{
        items,
        onClick: ({ key }) => {
          if (key === 'logout') {
            void handleLogout();
          }
        }
      }}
    >
      <button
        type="button"
        className={compact ? 'insight-user-menu insight-user-menu-compact' : 'insight-user-menu'}
        aria-label={`${name} 的账号菜单`}
      >
        <Avatar size={24} className="insight-user-avatar">
          {name.substring(0, 1).toUpperCase()}
        </Avatar>
        {!compact && (
          <>
            <span className="insight-user-name">{name}</span>
            <DownOutlined className="insight-user-arrow" />
          </>
        )}
      </button>
    </Dropdown>
  );
}
