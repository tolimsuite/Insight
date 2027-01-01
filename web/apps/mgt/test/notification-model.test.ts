import { describe, expect, test } from 'bun:test';
import type { NotificationChannelResponse } from '@insight/api-client';

import {
  channelFormToRequest,
  channelToFormValues,
  deliveryStatusTag,
  notificationPriorityLabel,
  priorityTagColor,
  subscriptionSummary
} from '../src/modules/notifications/model';

const webhookChannel: NotificationChannelResponse = {
  id: 'channel-1',
  name: '运维 Webhook',
  kind: 'webhook',
  enabled: true,
  minPriority: 5,
  language: 'auto',
  config: {
    type: 'webhook',
    urlConfigured: true,
    method: 'POST',
    headers: [{ name: 'X-Env' }],
    authType: 'bearer',
    authConfigured: true,
    timeoutSecs: 30,
    proxy: { kind: 'explicit' }
  },
  subscriptions: { categories: ['live'], eventKinds: ['recording_error'] },
  createdAt: '2026-12-31T00:00:00Z',
  updatedAt: '2026-12-31T00:00:00Z'
};

describe('notification channel form model', () => {
  test('creates a webhook channel request with headers and bearer auth', () => {
    const built = channelFormToRequest({
      ...channelToFormValues(),
      name: ' 告警群 ',
      minPriority: 7,
      language: 'zh-CN',
      categories: ['live', ' '],
      eventKinds: ['live_started'],
      webhookUrl: ' https://example.com/hook ',
      method: 'PUT',
      headers: [
        { name: ' Authorization ', value: ' token ' },
        { name: '', value: '' }
      ],
      webhookAuthType: 'bearer',
      bearerToken: ' bearer-token ',
      proxyKind: 'direct',
      timeoutSecs: 15
    });
    expect(built.ok).toBe(true);
    if (built.ok) {
      expect(built.value).toEqual({
        name: '告警群',
        enabled: true,
        minPriority: 7,
        language: 'zh-CN',
        config: {
          type: 'webhook',
          url: 'https://example.com/hook',
          method: 'PUT',
          headers: [{ name: 'Authorization', value: 'token' }],
          auth: { type: 'bearer', token: 'bearer-token' },
          timeoutSecs: 15,
          proxy: { kind: 'direct' }
        },
        subscriptions: { categories: ['live'], eventKinds: ['live_started'] }
      });
    }
  });

  test('editing a webhook preserves stored URL and auth when left blank', () => {
    const values = channelToFormValues(webhookChannel);
    expect(values.webhookUrl).toBe('');
    expect(values.webhookAuthType).toBe('keep');
    expect(values.proxyKind).toBe('explicit');
    expect(values.headers).toEqual([{ name: 'X-Env', value: '' }]);
    expect(values.categories).toEqual(['live']);

    const built = channelFormToRequest(values, webhookChannel);
    expect(built.ok).toBe(true);
    if (built.ok) {
      expect(built.value.config.type).toBe('webhook');
      if (built.value.config.type === 'webhook') {
        expect(built.value.config.url).toBeUndefined();
        expect(built.value.config.auth).toBeUndefined();
        expect(built.value.config.headers).toEqual([{ name: 'X-Env', value: undefined }]);
        expect(built.value.config.proxy).toEqual({ kind: 'explicit' });
      }
    }
  });

  test('builds email, feishu and dingtalk requests', () => {
    const email = channelFormToRequest({
      ...channelToFormValues(),
      name: '邮件',
      kind: 'email',
      host: 'smtp.example.com',
      port: 587,
      username: 'alerts',
      password: 'secret',
      from: 'alerts@example.com',
      to: 'a@example.com\nb@example.com',
      tls: 'starttls',
      timeoutSecs: 20
    });
    expect(email.ok).toBe(true);
    if (email.ok && email.value.config.type === 'email') {
      expect(email.value.config.to).toEqual(['a@example.com', 'b@example.com']);
      expect(email.value.config.password).toBe('secret');
      expect(email.value.config.port).toBe(587);
    }

    const feishu = channelFormToRequest({
      ...channelToFormValues(),
      name: '飞书',
      kind: 'feishu',
      feishuWebhookUrl: 'https://open.feishu.cn/hook',
      feishuSecret: 'sign',
      proxyKind: 'inherit',
      timeoutSecs: 30
    });
    expect(feishu.ok).toBe(true);
    if (feishu.ok && feishu.value.config.type === 'feishu') {
      expect(feishu.value.config.webhookUrl).toBe('https://open.feishu.cn/hook');
      expect(feishu.value.config.secret).toBe('sign');
      expect(feishu.value.config.proxy).toEqual({ kind: 'inherit' });
    }

    const dingtalk = channelFormToRequest({
      ...channelToFormValues(),
      name: '钉钉',
      kind: 'dingtalk',
      dingtalkWebhookUrl: 'https://oapi.dingtalk.com/robot/send',
      dingtalkFormat: 'action_card',
      dingtalkKeyword: ' Insight ',
      proxyKind: 'explicit',
      proxyUrl: 'http://127.0.0.1:7890',
      timeoutSecs: 30
    });
    expect(dingtalk.ok).toBe(true);
    if (dingtalk.ok && dingtalk.value.config.type === 'dingtalk') {
      expect(dingtalk.value.config.format).toBe('action_card');
      expect(dingtalk.value.config.keyword).toBe('Insight');
      expect(dingtalk.value.config.proxy).toEqual({
        kind: 'explicit',
        url: 'http://127.0.0.1:7890'
      });
    }
  });

  test('validates required fields, timeouts and explicit proxy URL', () => {
    expect(channelFormToRequest({ ...channelToFormValues(), name: ' ' }).ok).toBe(false);
    expect(
      channelFormToRequest({ ...channelToFormValues(), name: 'A', webhookUrl: '' }).ok
    ).toBe(false);
    expect(
      channelFormToRequest({
        ...channelToFormValues(),
        name: 'A',
        webhookUrl: 'https://example.com',
        timeoutSecs: 0
      }).ok
    ).toBe(false);
    expect(
      channelFormToRequest({
        ...channelToFormValues(),
        name: 'A',
        kind: 'feishu',
        feishuWebhookUrl: 'https://example.com',
        proxyKind: 'explicit',
        proxyUrl: ''
      }).ok
    ).toBe(false);
    expect(
      channelFormToRequest({
        ...channelToFormValues(),
        name: 'A',
        minPriority: 11,
        webhookUrl: 'https://example.com'
      }).ok
    ).toBe(false);
  });

  test('formats subscriptions, priorities and delivery statuses', () => {
    expect(subscriptionSummary({ categories: [], eventKinds: [] })).toBe('未订阅');
    expect(subscriptionSummary({ categories: ['live'], eventKinds: ['a', 'b'] })).toBe(
      '分类 1 · 事件 2'
    );
    expect(notificationPriorityLabel(2)).toBe('低');
    expect(notificationPriorityLabel(5)).toBe('普通');
    expect(notificationPriorityLabel(8)).toBe('高');
    expect(notificationPriorityLabel(10)).toBe('紧急');
    expect(priorityTagColor(10)).toBe('red');
    expect(deliveryStatusTag('delivered')).toEqual({ label: '已投递', color: 'success' });
    expect(deliveryStatusTag('unknown').label).toBe('unknown');
  });
});
