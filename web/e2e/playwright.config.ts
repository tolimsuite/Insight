import path from 'node:path';
import { fileURLToPath } from 'node:url';

import { defineConfig, devices } from '@playwright/test';

const configDir = path.dirname(fileURLToPath(import.meta.url));
const apiUrl = process.env.INSIGHT_E2E_API_URL ?? 'http://127.0.0.1:8080';
const visualUrl = process.env.INSIGHT_E2E_VISUAL_URL ?? 'http://localhost:4200';
const mgtUrl = process.env.INSIGHT_E2E_MGT_URL ?? 'http://localhost:4300/mgt';
const browserChannel = process.env.INSIGHT_E2E_BROWSER_CHANNEL;
const storageState = (name: string): string => path.join(configDir, 'tests/.auth', name);

export default defineConfig({
  testDir: './tests',
  outputDir: './test-results',
  timeout: 60_000,
  fullyParallel: false,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: {
    locale: 'zh-CN',
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure'
  },
  projects: [
    {
      name: 'api',
      testMatch: /api\.spec\.ts/,
      use: { baseURL: apiUrl }
    },
    {
      name: 'visual',
      testMatch: /visual\.spec\.ts/,
      use: {
        ...devices['Desktop Chrome'],
        ...(browserChannel ? { channel: browserChannel } : {}),
        baseURL: visualUrl,
        storageState: storageState('visual.json')
      }
    },
    {
      name: 'mgt',
      testMatch: /mgt\.spec\.ts/,
      use: {
        ...devices['Desktop Chrome'],
        ...(browserChannel ? { channel: browserChannel } : {}),
        baseURL: mgtUrl,
        storageState: storageState('mgt.json')
      }
    }
  ]
});
