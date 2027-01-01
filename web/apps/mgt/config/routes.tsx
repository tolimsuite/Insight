import { DashboardOutlined, SettingOutlined } from '@ant-design/icons';
import React from 'react';
import type { ReactNode } from 'react';

export interface AppRoute {
  path?: string;
  component?: string;
  redirect?: string;
  name?: string;
  icon?: ReactNode;
  menuGroup?: string;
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
      {
        path: '/dashboard',
        name: '运行总览',
        icon: <DashboardOutlined />,
        component: '@/modules/dashboard'
      },

      {
        path: '/rooms',
        name: '直播间',
        menuGroup: '直播与录制',
        component: '@/modules/rooms'
      },
      { path: '/rooms/new', hideInMenu: true, component: '@/modules/rooms/pages/room-create-page' },
      { path: '/rooms/:id/edit', hideInMenu: true, component: '@/modules/rooms/pages/room-edit-page' },
      { path: '/rooms/:id', hideInMenu: true, component: '@/modules/room-detail' },
      {
        path: '/downloads',
        name: '链接下载',
        menuGroup: '直播与录制',
        component: '@/modules/downloads'
      },

      { path: '/config', redirect: '/config/global' },
      {
        path: '/config/global',
        name: '全局配置',
        menuGroup: '配置中心',
        component: '@/modules/config/pages/global-page'
      },
      {
        path: '/config/platforms',
        name: '平台配置',
        menuGroup: '配置中心',
        component: '@/modules/config/pages/platforms-page'
      },
      {
        path: '/config/platforms/:platform',
        hideInMenu: true,
        component: '@/modules/config/pages/platform-detail-page'
      },
      {
        path: '/config/templates',
        name: '配置模板',
        menuGroup: '配置中心',
        component: '@/modules/config/pages/templates-page'
      },
      {
        path: '/config/rooms',
        name: '房间覆盖',
        menuGroup: '配置中心',
        component: '@/modules/config/pages/rooms-page'
      },
      {
        path: '/config/templates/create',
        hideInMenu: true,
        component: '@/modules/config/pages/template-create-page'
      },
      {
        path: '/config/templates/:id',
        hideInMenu: true,
        component: '@/modules/config/pages/template-detail-page'
      },
      {
        path: '/config/schedules',
        name: '录制时段',
        menuGroup: '配置中心',
        component: '@/modules/config/pages/schedules-page'
      },
      {
        path: '/config/proxies',
        name: '代理',
        menuGroup: '配置中心',
        component: '@/modules/config/pages/proxies-page'
      },
      {
        path: '/config/accounts',
        name: '平台账号',
        menuGroup: '配置中心',
        component: '@/modules/config/pages/accounts-page'
      },
      {
        path: '/config/engines',
        name: '录制引擎',
        menuGroup: '配置中心',
        component: '@/modules/engines/pages/engines-page'
      },
      {
        path: '/config/engines/create',
        hideInMenu: true,
        component: '@/modules/engines/pages/engine-create-page'
      },
      {
        path: '/config/engines/:id',
        hideInMenu: true,
        component: '@/modules/engines/pages/engine-detail-page'
      },
      {
        path: '/config/effective',
        name: '生效配置',
        menuGroup: '配置中心',
        component: '@/modules/config/pages/effective-page'
      },
      { path: '/engines', redirect: '/config/engines' },

      {
        path: '/workflows',
        name: '工作流',
        menuGroup: '后处理',
        component: '@/modules/workflows/pages/workflows-page'
      },
      {
        path: '/workflows/create',
        hideInMenu: true,
        component: '@/modules/workflows/pages/workflow-create-page'
      },
      {
        path: '/workflows/:id',
        hideInMenu: true,
        component: '@/modules/workflows/pages/workflow-detail-page'
      },
      {
        path: '/workflow-presets',
        name: '操作预设',
        menuGroup: '后处理',
        component: '@/modules/workflows/pages/workflow-presets-page'
      },
      {
        path: '/workflow-presets/create',
        hideInMenu: true,
        component: '@/modules/workflows/pages/preset-create-page'
      },
      {
        path: '/workflow-presets/:id',
        hideInMenu: true,
        component: '@/modules/workflows/pages/preset-detail-page'
      },
      {
        path: '/workflow-recipes',
        name: '配方',
        menuGroup: '后处理',
        component: '@/modules/workflows/pages/workflow-recipes-page'
      },
      {
        path: '/workflow-recipes/create',
        hideInMenu: true,
        component: '@/modules/workflows/pages/recipe-create-page'
      },
      {
        path: '/workflow-recipes/:id',
        hideInMenu: true,
        component: '@/modules/workflows/pages/recipe-detail-page'
      },
      {
        path: '/workflow-tasks',
        name: '处理任务',
        menuGroup: '后处理',
        component: '@/modules/workflows/pages/workflow-tasks-page'
      },
      {
        path: '/workflow-tasks/:id',
        hideInMenu: true,
        component: '@/modules/workflows/pages/workflow-task-detail-page'
      },

      { path: '/notifications', redirect: '/notifications/channels' },
      {
        path: '/notifications/channels',
        name: '通知渠道',
        menuGroup: '通知中心',
        component: '@/modules/notifications/pages/channels-page'
      },
      {
        path: '/notifications/events',
        name: '事件日志',
        menuGroup: '通知中心',
        component: '@/modules/notifications/pages/events-page'
      },
      {
        path: '/notifications/deliveries',
        name: '投递记录',
        menuGroup: '通知中心',
        component: '@/modules/notifications/pages/deliveries-page'
      },

      {
        path: '/endpoints',
        name: '终端管理',
        menuGroup: '终端与运维',
        component: '@/modules/endpoints'
      },
      { path: '/endpoints/:id', hideInMenu: true, component: '@/modules/endpoint-detail' },
      {
        path: '/employees',
        name: '员工管理',
        menuGroup: '终端与运维',
        component: '@/modules/employees'
      },
      {
        path: '/operations',
        name: '事件运维',
        menuGroup: '终端与运维',
        component: '@/modules/operations'
      },
      {
        path: '/system/health',
        name: '系统健康',
        menuGroup: '终端与运维',
        component: '@/modules/system/pages/health-page'
      },
      {
        path: '/settings',
        name: '系统设置',
        icon: <SettingOutlined />,
        component: '@/modules/settings'
      }
    ]
  },
  { path: '*', component: '@/modules/error/not-found' }
];

export default routes;
