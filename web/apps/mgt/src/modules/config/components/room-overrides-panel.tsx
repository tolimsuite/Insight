import type {
  ConfigTemplateResponse,
  RoomConfigResponse,
  RoomResponse
} from '@insight/api-client';
import { formatDateTime, getApiErrorMessage, isApiErrorCode } from '@insight/site-utils';
import {
  App,
  AutoComplete,
  Button,
  Card,
  Empty,
  Form,
  Select,
  Skeleton,
  Space,
  Tag,
  Typography
} from 'antd';
import type { ReactElement } from 'react';
import { useCallback, useEffect, useState } from 'react';

import { useErrorNotification } from '@/components/use-error-notification';
import { apiClient } from '@/requests';

import { useConfigFormOptions } from '../hooks/use-config-form-options';
import { configPatchFormToRequest, configPatchToFormValues } from '../model';
import type { ConfigPatchFormValues } from '../model';
import { ConfigPatchFields } from './config-patch-fields';

const UUID_PATTERN = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

function roomLabel(room: RoomResponse): string {
  return `${room.displayName?.trim() || room.platformRoomId} · 房间 ${room.platformRoomId}`;
}

export function RoomOverridesPanel(): ReactElement {
  const { message, modal } = App.useApp();
  const [configForm] = Form.useForm<ConfigPatchFormValues>();
  const [rooms, setRooms] = useState<RoomResponse[]>([]);
  const [templates, setTemplates] = useState<ConfigTemplateResponse[]>([]);
  const [roomId, setRoomId] = useState('');
  const [templateId, setTemplateId] = useState<string | undefined>();
  const [config, setConfig] = useState<RoomConfigResponse>();
  const [loadingOptions, setLoadingOptions] = useState(true);
  const [loadingConfig, setLoadingConfig] = useState(false);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [optionsError, setOptionsError] = useState<string>();
  const [configError, setConfigError] = useState<string>();
  const options = useConfigFormOptions();

  const loadOptions = useCallback(async (): Promise<void> => {
    setLoadingOptions(true);
    try {
      const [roomsResponse, templatesResponse] = await Promise.all([
        apiClient.rooms.listRooms({ page: 1, size: 100 }),
        apiClient.configuration.listConfigTemplates({ page: 1, size: 100 })
      ]);
      setRooms(roomsResponse.data.items);
      setTemplates(templatesResponse.data.items);
      setOptionsError(undefined);
    } catch (reason) {
      setOptionsError(getApiErrorMessage(reason, '无法加载直播间或模板列表。'));
    } finally {
      setLoadingOptions(false);
    }
  }, []);

  useEffect(() => {
    void loadOptions();
  }, [loadOptions]);

  useErrorNotification({
    key: 'mgt-config-room-options-error',
    title: '房间覆盖选项加载失败',
    error: optionsError,
    onRetry: () => void loadOptions(),
    type: 'warning'
  });
  useErrorNotification({
    key: 'mgt-config-room-form-options-error',
    title: '配置选项加载失败',
    error: options.error,
    onRetry: () => void options.reload(),
    type: 'warning'
  });

  const resetConfig = useCallback((): void => {
    setConfig(undefined);
    setTemplateId(undefined);
    configForm.resetFields();
    setConfigError(undefined);
  }, [configForm]);

  const loadConfig = useCallback(
    async (targetRoomId: string): Promise<void> => {
      const trimmed = targetRoomId.trim();
      if (!UUID_PATTERN.test(trimmed)) {
        message.warning('请输入有效的房间 UUID');
        return;
      }
      setLoadingConfig(true);
      try {
        const response = await apiClient.configuration.getRoomConfig({ roomId: trimmed });
        setRoomId(trimmed);
        setConfig(response.data);
        setTemplateId(response.data.templateId ?? undefined);
        configForm.resetFields();
        configForm.setFieldsValue(configPatchToFormValues(response.data.config));
        setConfigError(undefined);
      } catch (reason) {
        if (isApiErrorCode(reason, 'ROOM_CONFIG_NOT_FOUND')) {
          setRoomId(trimmed);
          setConfig(undefined);
          setTemplateId(undefined);
          configForm.resetFields();
          setConfigError(undefined);
        } else {
          setConfigError(getApiErrorMessage(reason, '无法加载房间配置覆盖。'));
        }
      } finally {
        setLoadingConfig(false);
      }
    },
    [configForm, message]
  );

  useErrorNotification({
    key: 'mgt-config-room-error',
    title: '房间覆盖加载失败',
    error: configError,
    onRetry: roomId ? () => void loadConfig(roomId) : undefined
  });

  const handleSave = async (): Promise<void> => {
    const trimmed = roomId.trim();
    if (!UUID_PATTERN.test(trimmed)) {
      message.error('请输入有效的房间 UUID');
      return;
    }
    let values: ConfigPatchFormValues;
    try {
      values = await configForm.validateFields();
    } catch {
      return;
    }
    const built = configPatchFormToRequest(values);
    if (!built.ok) {
      message.error(built.error);
      return;
    }
    setSaving(true);
    try {
      const response = await apiClient.configuration.updateRoomConfig({
        roomId: trimmed,
        roomConfigRequest: {
          templateId: templateId ?? null,
          config: built.value
        }
      });
      setConfig(response.data);
      setTemplateId(response.data.templateId ?? undefined);
      configForm.resetFields();
      configForm.setFieldsValue(configPatchToFormValues(response.data.config));
      message.success('房间配置覆盖已保存');
    } catch (reason) {
      message.error(getApiErrorMessage(reason, '保存房间配置覆盖失败，请稍后重试。'));
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = (): void => {
    if (!UUID_PATTERN.test(roomId.trim())) {
      return;
    }
    modal.confirm({
      title: '删除该房间的配置覆盖？',
      content: '删除后该房间将回退到模板或平台配置。',
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        setDeleting(true);
        try {
          await apiClient.configuration.deleteRoomConfig({ roomId: roomId.trim() });
          resetConfig();
          message.success('房间配置覆盖已删除');
        } catch (reason) {
          message.error(getApiErrorMessage(reason, '删除房间配置覆盖失败，请稍后重试。'));
        } finally {
          setDeleting(false);
        }
      }
    });
  };

  return (
    <Card
      title="房间覆盖"
      extra={
        config?.updatedAt ? (
          <Typography.Text type="secondary">更新于 {formatDateTime(config.updatedAt)}</Typography.Text>
        ) : null
      }
    >
      <Form layout="vertical">
        <Form.Item label="房间" extra="可从实例列表选择，也可直接输入房间 UUID。">
          <Space.Compact style={{ width: '100%', maxWidth: 720 }}>
            <AutoComplete
              style={{ width: 420 }}
              value={roomId}
              options={rooms.map((room) => ({ value: room.id, label: roomLabel(room) }))}
              placeholder="选择或输入房间 UUID"
              filterOption={(input, option) =>
                String(option?.label ?? '').toLowerCase().includes(input.toLowerCase())
              }
              onChange={(value: string) => {
                setRoomId(value);
                setConfig(undefined);
                setTemplateId(undefined);
                configForm.resetFields();
                setConfigError(undefined);
              }}
            />
            <Button loading={loadingConfig} onClick={() => void loadConfig(roomId)}>
              读取覆盖
            </Button>
          </Space.Compact>
        </Form.Item>
        <Form.Item label="绑定模板" extra="留空表示不绑定模板（保存时会清除房间当前模板绑定）。">
          <Select
            allowClear
            showSearch
            optionFilterProp="label"
            placeholder="不绑定模板"
            style={{ maxWidth: 420 }}
            value={templateId}
            loading={loadingOptions}
            options={templates.map((template) => ({
              value: template.id,
              label: `${template.name}${template.platform ? `（${template.platform}）` : ''}`
            }))}
            onChange={(value: string | undefined) => setTemplateId(value)}
          />
        </Form.Item>
      </Form>

      {loadingOptions ? (
        <Skeleton active paragraph={{ rows: 4 }} />
      ) : (
        <>
          <Space style={{ marginBottom: 12 }}>
            {config ? <Tag color="success">已配置房间覆盖</Tag> : <Tag>暂无覆盖</Tag>}
          </Space>
          <Typography.Paragraph type="secondary">
            编辑该房间的配置补丁，留空字段表示回退到模板、平台或全局配置。
          </Typography.Paragraph>
          {!config ? (
            <Empty
              image={Empty.PRESENTED_IMAGE_SIMPLE}
              description="读取后若不存在覆盖，可直接保存以创建"
              style={{ marginBottom: 12 }}
            />
          ) : null}
          <Form form={configForm} layout="vertical">
            <ConfigPatchFields
              accounts={options.accounts}
              schedules={options.schedules}
              proxies={options.proxies}
            />
          </Form>
          <Space style={{ marginTop: 16 }}>
            <Button
              type="primary"
              loading={saving}
              disabled={!roomId.trim()}
              onClick={() => void handleSave()}
            >
              保存覆盖
            </Button>
            <Button danger disabled={!config} loading={deleting} onClick={handleDelete}>
              删除覆盖
            </Button>
          </Space>
        </>
      )}
    </Card>
  );
}
