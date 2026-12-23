import React from 'react';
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
    component: '@/layouts/app-shell',
    routes: [
      { path: '/', component: '@/modules/monitor-wall' },
      { path: '/rooms/:id', component: '@/modules/monitor-wall' }
    ]
  },
  { path: '*', component: '@/modules/error/not-found' }
];

export default routes;
