import type {
  NotificationChannelConfigDto,
  NotificationChannelRequest,
  NotificationChannelResponse,
  NotificationProxyConfigDto,
  NotificationSubscriptionsDto,
  WebhookAuthDto
} from '@insight/api-client';

import { splitList } from '@/utils/json';

export type NotificationChannelKind = 'webhook' | 'email' | 'feishu' | 'dingtalk';
export type ProxyKindValue = 'inherit' | 'direct' | 'explicit';

export const CHANNEL_KIND_OPTIONS: { label: string; value: NotificationChannelKind }[] = [
  { label: 'Webhook', value: 'webhook' },
  { label: '邮件（SMTP）', value: 'email' },
  { label: '飞书机器人', value: 'feishu' },
  { label: '钉钉机器人', value: 'dingtalk' }
];

export const LANGUAGE_OPTIONS = [
  { label: '自动（跟随服务端）', value: 'auto' },
  { label: '简体中文', value: 'zh-CN' },
  { label: 'English', value: 'en' }
];

export const CATEGORY_OPTIONS = [
  { label: '直播', value: 'live' },
  { label: '录制', value: 'recording' },
  { label: '后处理', value: 'postprocess' },
  { label: '系统', value: 'system' },
  { label: '弹幕', value: 'danmaku' },
  { label: '检测', value: 'detection' }
];

export const EVENT_KIND_OPTIONS = [
  { label: '开播', value: 'live_started' },
  { label: '下播', value: 'live_ended' },
  { label: '开始录制', value: 'recording_started' },
  { label: '录制分片完成', value: 'recording_segment_completed' },
  { label: '录制异常', value: 'recording_error' },
  { label: '后处理开始', value: 'postprocess_started' },
  { label: '后处理完成', value: 'postprocess_completed' },
  { label: '后处理失败', value: 'postprocess_failed' },
  { label: '系统健康', value: 'system_health' },
  { label: '系统启动', value: 'system_startup' },
  { label: '系统关闭', value: 'system_shutdown' },
  { label: '弹幕断开', value: 'danmaku_disconnected' },
  { label: '弹幕恢复', value: 'danmaku_recovered' },
  { label: '检测异常', value: 'detection_error' },
  { label: '检测恢复', value: 'detection_recovered' }
];

export const PROXY_KIND_OPTIONS: { label: string; value: ProxyKindValue }[] = [
  { label: '跟随系统代理环境变量', value: 'inherit' },
  { label: '直连（不使用代理）', value: 'direct' },
  { label: '显式代理 URL', value: 'explicit' }
];

export const EMAIL_TLS_OPTIONS = [
  { label: 'STARTTLS', value: 'starttls' },
  { label: 'TLS / SSL', value: 'tls' },
  { label: '不加密', value: 'none' }
];

export const DINGTALK_FORMAT_OPTIONS = [
  { label: 'Markdown', value: 'markdown' },
  { label: 'Action Card', value: 'action_card' }
];

export const PRIORITY_OPTIONS = [
  { label: '低（0–3）', value: 2 },
  { label: '普通（4–6）', value: 5 },
  { label: '高（7–9）', value: 8 },
  { label: '紧急（10）', value: 10 }
];

export function notificationPriorityLabel(priority: number | null | undefined): string {
  if (priority === null || priority === undefined || !Number.isFinite(priority)) {
    return '未知';
  }
  if (priority <= 3) return '低';
  if (priority <= 6) return '普通';
  if (priority <= 9) return '高';
  return '紧急';
}

export function priorityTagColor(priority: number | null | undefined): string {
  if (priority === null || priority === undefined) return 'default';
  if (priority >= 10) return 'red';
  if (priority >= 7) return 'orange';
  if (priority >= 4) return 'blue';
  return 'default';
}

export function channelKindLabel(kind: string): string {
  return CHANNEL_KIND_OPTIONS.find((option) => option.value === kind)?.label ?? kind;
}

export function eventKindLabel(kind: string): string {
  return EVENT_KIND_OPTIONS.find((option) => option.value === kind)?.label ?? kind;
}

export function categoryLabel(category: string): string {
  return CATEGORY_OPTIONS.find((option) => option.value === category)?.label ?? category;
}

export function subscriptionSummary(
  subscriptions: NotificationSubscriptionsDto | null | undefined
): string {
  const categories = subscriptions?.categories ?? [];
  const eventKinds = subscriptions?.eventKinds ?? [];
  if (categories.length === 0 && eventKinds.length === 0) {
    return '未订阅';
  }
  const parts: string[] = [];
  if (categories.length > 0) parts.push(`分类 ${categories.length}`);
  if (eventKinds.length > 0) parts.push(`事件 ${eventKinds.length}`);
  return parts.join(' · ');
}

export interface HeaderFormValue {
  name?: string;
  value?: string;
}

export interface ChannelFormValues {
  name: string;
  kind: NotificationChannelKind;
  enabled: boolean;
  minPriority: number;
  language: string;
  categories: string[];
  eventKinds: string[];
  webhookUrl?: string;
  method?: string;
  headers?: HeaderFormValue[];
  webhookAuthType?: string;
  bearerToken?: string;
  basicUsername?: string;
  basicPassword?: string;
  authHeaderName?: string;
  authHeaderValue?: string;
  proxyKind?: ProxyKindValue;
  proxyUrl?: string;
  timeoutSecs?: number | null;
  host?: string;
  port?: number | null;
  username?: string;
  password?: string;
  from?: string;
  to?: string;
  tls?: string;
  feishuWebhookUrl?: string;
  feishuSecret?: string;
  dingtalkWebhookUrl?: string;
  dingtalkSecret?: string;
  dingtalkFormat?: string;
  dingtalkKeyword?: string;
}

export function defaultChannelFormValues(): ChannelFormValues {
  return {
    name: '',
    kind: 'webhook',
    enabled: true,
    minPriority: 5,
    language: 'auto',
    categories: [],
    eventKinds: [],
    webhookUrl: '',
    method: 'POST',
    headers: [],
    webhookAuthType: 'none',
    proxyKind: 'inherit',
    proxyUrl: '',
    timeoutSecs: 30,
    host: '',
    port: 587,
    username: '',
    password: '',
    from: '',
    to: '',
    tls: 'starttls',
    feishuWebhookUrl: '',
    feishuSecret: '',
    dingtalkWebhookUrl: '',
    dingtalkSecret: '',
    dingtalkFormat: 'markdown',
    dingtalkKeyword: ''
  };
}

function proxyToFormValue(proxy: NotificationProxyConfigDto | undefined): {
  proxyKind: ProxyKindValue;
  proxyUrl: string;
} {
  if (!proxy) {
    return { proxyKind: 'inherit', proxyUrl: '' };
  }
  if (proxy.kind === 'direct') {
    return { proxyKind: 'direct', proxyUrl: '' };
  }
  if (proxy.kind === 'explicit') {
    return { proxyKind: 'explicit', proxyUrl: '' };
  }
  return { proxyKind: 'inherit', proxyUrl: '' };
}

export function channelToFormValues(channel?: NotificationChannelResponse): ChannelFormValues {
  const defaults = defaultChannelFormValues();
  if (!channel) {
    return defaults;
  }
  const kind: NotificationChannelKind =
    channel.kind === 'email' || channel.kind === 'feishu' || channel.kind === 'dingtalk'
      ? channel.kind
      : 'webhook';
  const base: ChannelFormValues = {
    ...defaults,
    name: channel.name,
    kind,
    enabled: channel.enabled,
    minPriority: channel.minPriority,
    language: channel.language,
    categories: channel.subscriptions.categories ?? [],
    eventKinds: channel.subscriptions.eventKinds ?? []
  };
  const config = channel.config;
  if (config.type === 'webhook') {
    const proxy = proxyToFormValue(config.proxy);
    return {
      ...base,
      method: config.method,
      headers: config.headers.map((header) => ({ name: header.name, value: '' })),
      webhookAuthType: config.authConfigured ? 'keep' : 'none',
      timeoutSecs: config.timeoutSecs,
      ...proxy
    };
  }
  if (config.type === 'email') {
    return {
      ...base,
      host: config.host,
      port: config.port,
      username: config.username ?? '',
      password: '',
      from: config.from,
      to: config.to.join('\n'),
      tls: config.tls,
      timeoutSecs: config.timeoutSecs
    };
  }
  if (config.type === 'feishu') {
    const proxy = proxyToFormValue(config.proxy);
    return {
      ...base,
      feishuWebhookUrl: '',
      feishuSecret: '',
      timeoutSecs: config.timeoutSecs,
      ...proxy
    };
  }
  const proxy = proxyToFormValue(config.proxy);
  return {
    ...base,
    dingtalkWebhookUrl: '',
    dingtalkSecret: '',
    dingtalkFormat: config.format,
    dingtalkKeyword: config.keyword ?? '',
    timeoutSecs: config.timeoutSecs,
    ...proxy
  };
}

function positiveTimeout(
  value: number | null | undefined
): { ok: true; value: number | undefined } | { ok: false; error: string } {
  if (value === null || value === undefined) {
    return { ok: true, value: undefined };
  }
  if (!Number.isInteger(value) || value <= 0) {
    return { ok: false, error: '超时时间必须是大于 0 的整数秒' };
  }
  return { ok: true, value };
}

function buildProxy(
  values: ChannelFormValues,
  editing: NotificationChannelResponse | undefined,
  existingKind: ProxyKindValue | undefined
): { ok: true; value: NotificationProxyConfigDto } | { ok: false; error: string } {
  const kind = values.proxyKind ?? 'inherit';
  if (kind === 'inherit' || kind === 'direct') {
    return { ok: true, value: { kind } };
  }
  const url = values.proxyUrl?.trim();
  if (!url && !(editing && existingKind === 'explicit')) {
    return { ok: false, error: '选择显式代理时必须填写代理 URL' };
  }
  return {
    ok: true,
    value: url ? { kind: 'explicit', url } : { kind: 'explicit' }
  };
}

function existingProxyKind(
  channel: NotificationChannelResponse | undefined
): ProxyKindValue | undefined {
  if (!channel) {
    return undefined;
  }
  const config = channel.config;
  if (config.type === 'email') {
    return undefined;
  }
  return config.proxy.kind;
}

function existingAuthType(channel: NotificationChannelResponse | undefined): string | undefined {
  if (!channel || channel.config.type !== 'webhook') {
    return undefined;
  }
  return channel.config.authType ?? undefined;
}

export interface StatusTag {
  label: string;
  color: string;
}

export function deliveryStatusTag(status: string): StatusTag {
  switch (status) {
    case 'pending':
      return { label: '待投递', color: 'processing' };
    case 'delivered':
      return { label: '已投递', color: 'success' };
    case 'failed':
      return { label: '失败', color: 'error' };
    case 'dropped':
      return { label: '已丢弃', color: 'default' };
    default:
      return { label: status || '未知', color: 'default' };
  }
}

export type ChannelBuildResult =
  | { ok: true; value: NotificationChannelRequest }
  | { ok: false; error: string };

export function channelFormToRequest(
  values: ChannelFormValues,
  editing?: NotificationChannelResponse
): ChannelBuildResult {
  const name = values.name.trim();
  if (!name) {
    return { ok: false, error: '请输入渠道名称' };
  }
  if (name.length > 200) {
    return { ok: false, error: '渠道名称不能超过 200 个字符' };
  }
  if (!Number.isInteger(values.minPriority) || values.minPriority < 0 || values.minPriority > 10) {
    return { ok: false, error: '最低优先级必须是 0 到 10 之间的整数' };
  }
  const timeout = positiveTimeout(values.timeoutSecs);
  if (!timeout.ok) {
    return timeout;
  }
  const existingProxy = existingProxyKind(editing);
  let config: NotificationChannelConfigDto;

  if (values.kind === 'webhook') {
    const url = values.webhookUrl?.trim();
    if (!url && !editing) {
      return { ok: false, error: '请输入 Webhook URL' };
    }
    const headers: { name: string; value?: string | null }[] = [];
    for (const header of values.headers ?? []) {
      const headerName = header.name?.trim();
      const headerValue = header.value?.trim();
      if (!headerName && !headerValue) {
        continue;
      }
      if (!headerName) {
        return { ok: false, error: '请求头名称不能为空' };
      }
      headers.push({ name: headerName, value: headerValue || undefined });
    }
    const authType = values.webhookAuthType ?? (editing ? 'keep' : 'none');
    let auth: WebhookAuthDto | undefined;
    const currentAuthType = existingAuthType(editing);
    if (authType === 'bearer') {
      const token = values.bearerToken?.trim();
      if (!token && !(editing && currentAuthType === 'bearer')) {
        return { ok: false, error: '请输入 Bearer Token' };
      }
      auth = { type: 'bearer', token: token || undefined };
    } else if (authType === 'basic') {
      const basicUsername = values.basicUsername?.trim();
      const basicPassword = values.basicPassword?.trim();
      if (!basicUsername) {
        return { ok: false, error: '请输入 Basic 认证用户名' };
      }
      if (!basicPassword && !(editing && currentAuthType === 'basic')) {
        return { ok: false, error: '请输入 Basic 认证密码' };
      }
      auth = {
        type: 'basic',
        username: basicUsername,
        password: basicPassword || undefined
      };
    } else if (authType === 'header') {
      const headerName = values.authHeaderName?.trim();
      const headerValue = values.authHeaderValue?.trim();
      if (!headerName || !headerValue) {
        return { ok: false, error: '自定义认证请求头需要填写名称和值' };
      }
      auth = { type: 'header', name: headerName, value: headerValue };
    }
    const proxy = buildProxy(values, editing, existingProxy);
    if (!proxy.ok) {
      return proxy;
    }
    const method = values.method?.trim() || (editing ? undefined : 'POST');
    const webhookConfig: Extract<NotificationChannelConfigDto, { type: 'webhook' }> = {
      type: 'webhook',
      timeoutSecs: timeout.value,
      proxy: proxy.value,
      headers
    };
    if (url) webhookConfig.url = url;
    if (method) webhookConfig.method = method;
    if (auth) webhookConfig.auth = auth;
    config = webhookConfig;
  } else if (values.kind === 'email') {
    const host = values.host?.trim();
    if (!host) {
      return { ok: false, error: '请输入 SMTP 主机' };
    }
    const port = values.port;
    if (port !== null && port !== undefined && (!Number.isInteger(port) || port < 1 || port > 65535)) {
      return { ok: false, error: 'SMTP 端口必须是 1 到 65535 之间的整数' };
    }
    const from = values.from?.trim();
    if (!from) {
      return { ok: false, error: '请输入发件人邮箱' };
    }
    const to = splitList(values.to);
    if (to.length === 0) {
      return { ok: false, error: '请至少填写一个收件人邮箱' };
    }
    const emailConfig: Extract<NotificationChannelConfigDto, { type: 'email' }> = {
      type: 'email',
      host,
      from,
      to,
      tls: values.tls || 'starttls',
      timeoutSecs: timeout.value
    };
    if (port !== null && port !== undefined) emailConfig.port = port;
    const username = values.username?.trim();
    if (username) {
      emailConfig.username = username;
    } else if (editing) {
      emailConfig.username = '';
    }
    const password = values.password?.trim();
    if (password) {
      emailConfig.password = password;
    }
    config = emailConfig;
  } else if (values.kind === 'feishu') {
    const webhookUrl = values.feishuWebhookUrl?.trim();
    if (!webhookUrl && !editing) {
      return { ok: false, error: '请输入飞书机器人 Webhook URL' };
    }
    const proxy = buildProxy(values, editing, existingProxy);
    if (!proxy.ok) {
      return proxy;
    }
    const feishuConfig: Extract<NotificationChannelConfigDto, { type: 'feishu' }> = {
      type: 'feishu',
      timeoutSecs: timeout.value,
      proxy: proxy.value
    };
    if (webhookUrl) feishuConfig.webhookUrl = webhookUrl;
    const secret = values.feishuSecret?.trim();
    if (secret) feishuConfig.secret = secret;
    config = feishuConfig;
  } else {
    const webhookUrl = values.dingtalkWebhookUrl?.trim();
    if (!webhookUrl && !editing) {
      return { ok: false, error: '请输入钉钉机器人 Webhook URL' };
    }
    const proxy = buildProxy(values, editing, existingProxy);
    if (!proxy.ok) {
      return proxy;
    }
    const keyword = values.dingtalkKeyword?.trim();
    const dingtalkConfig: Extract<NotificationChannelConfigDto, { type: 'dingtalk' }> = {
      type: 'dingtalk',
      format: values.dingtalkFormat || 'markdown',
      timeoutSecs: timeout.value,
      proxy: proxy.value
    };
    if (webhookUrl) dingtalkConfig.webhookUrl = webhookUrl;
    const secret = values.dingtalkSecret?.trim();
    if (secret) dingtalkConfig.secret = secret;
    if (keyword) {
      dingtalkConfig.keyword = keyword;
    } else if (editing) {
      dingtalkConfig.keyword = '';
    }
    config = dingtalkConfig;
  }

  const categories = (values.categories ?? []).map((item) => item.trim()).filter(Boolean);
  const eventKinds = (values.eventKinds ?? []).map((item) => item.trim()).filter(Boolean);
  return {
    ok: true,
    value: {
      name,
      enabled: values.enabled,
      minPriority: values.minPriority,
      language: values.language || 'auto',
      config,
      subscriptions: { categories, eventKinds }
    }
  };
}
