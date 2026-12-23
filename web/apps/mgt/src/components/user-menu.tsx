import { DownOutlined, LogoutOutlined, UserOutlined } from '@ant-design/icons';
import { getApiErrorMessage } from '@insight/site-utils';
import { useAuth } from '@insight/site-authentication/react';
import { App, Avatar, Button, Dropdown, Tag, theme } from 'antd';
import type { MenuProps } from 'antd';
import type { ReactElement } from 'react';

export function UserMenu(): ReactElement {
  const { token } = theme.useToken();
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
          <Tag color="blue" style={{ marginInlineEnd: 0 }}>
            管理员
          </Tag>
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
      <Button type="text" aria-label="账号菜单" style={{ height: 44, paddingInline: 8 }}>
        <Avatar size={28} icon={<UserOutlined />} style={{ background: token.colorPrimary }} />
        <span style={{ maxWidth: 140, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
          {name}
        </span>
        <DownOutlined style={{ fontSize: 10, color: token.colorTextTertiary }} />
      </Button>
    </Dropdown>
  );
}
