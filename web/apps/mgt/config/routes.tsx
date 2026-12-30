import React from 'react';
import {
  ApartmentOutlined,
  DashboardOutlined,
  DesktopOutlined,
  SettingOutlined,
  TeamOutlined,
  VideoCameraOutlined
} from '@ant-design/icons';
import type { ReactNode } from 'react';

export interface AppRoute {
  path?: string;
  component?: string;
  redirect?: string;
  name?: string;
  icon?: ReactNode;
  hideInMenu?: boolean;
  routes?: AppRoute[];
}

const routes: AppRoute[] = [
  { path: '/auth/callback/:audience', component: '@/modules/auth-callback' },
  {
    path: '/',
    component: '@/layouts/basic-layout',
    routes: [
      { path: '/', redirect: '/dashboard' },
      { path: '/dashboard', name: '运行总览', icon: <DashboardOutlined />, component: '@/modules/dashboard' },
      { path: '/rooms', name: '直播间', icon: <VideoCameraOutlined />, component: '@/modules/rooms' },
      { path: '/rooms/:id', hideInMenu: true, component: '@/modules/room-detail' },
      { path: '/endpoints', name: '终端管理', icon: <DesktopOutlined />, component: '@/modules/endpoints' },
      { path: '/endpoints/:id', hideInMenu: true, component: '@/modules/endpoint-detail' },
      { path: '/employees', name: '员工管理', icon: <TeamOutlined />, component: '@/modules/employees' },
      { path: '/operations', name: '事件运维', icon: <ApartmentOutlined />, component: '@/modules/operations' },
      { path: '/settings', name: '系统设置', icon: <SettingOutlined />, component: '@/modules/settings' }
    ]
  },
  { path: '*', component: '@/modules/error/not-found' }
];

export default routes;
