import { defineConfig } from '@umijs/max';

import routes from './routes';

const API_PROXY_TARGET = process.env.INSIGHT_API_PROXY_TARGET ?? 'http://127.0.0.1:8080';

export default defineConfig({
  title: '洞悉 Insight',
  base: '/mgt',
  publicPath: '/mgt/',
  hash: true,
  esbuildMinifyIIFE: true,
  // Workspace packages are consumed as source; MFSU's dependency cache goes stale on their edits.
  mfsu: false,
  antd: {},
  routes,
  proxy: {
    '/apis': {
      target: API_PROXY_TARGET,
      changeOrigin: true,
      ws: true
    }
  },
  npmClient: 'npm'
});
