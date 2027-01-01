import type { PlatformAccountResponse, RecordingScheduleResponse, SavedProxyResponse } from '@insight/api-client';
import { Col, Form, Input, InputNumber, Row, Select, Typography } from 'antd';
import type { ReactElement } from 'react';

import { HiddenFormValue } from '@/components/hidden-form-value';

import {
  DANMAKU_OUTPUT_OPTIONS,
  OUTPUT_FORMAT_OPTIONS,
  PROXY_ROUTE_MODE_OPTIONS,
  RECORDING_ENGINE_OPTIONS
} from '../model';
import { AccountSelectionFields } from './account-selection-fields';
import { EngineOverrideFields } from './engine-override-fields';
import { PlatformLimitFields } from './platform-limit-fields';
import { PlatformOptionsFields } from './platform-options-fields';

interface ConfigPatchFieldsProps {
  accounts?: PlatformAccountResponse[];
  schedules?: RecordingScheduleResponse[];
  proxies?: SavedProxyResponse[];
}

const TRI_STATE_OPTIONS = [
  { label: '开启', value: 'true' },
  { label: '关闭', value: 'false' }
];

export function ConfigPatchFields({
  accounts = [],
  schedules = [],
  proxies = []
}: ConfigPatchFieldsProps): ReactElement {
  return (
    <>
      <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 12 }}>
        留空表示继承下层配置或使用默认值。
      </Typography.Text>
      <Form.Item name="engineOverridesPreserved" hidden>
        <HiddenFormValue />
      </Form.Item>
      <Form.Item name="platformOptionsExtra" hidden>
        <HiddenFormValue />
      </Form.Item>
      <Row gutter={16}>
        <Col xs={24} md={8}>
          <Form.Item name="recordingEnabled" label="启用录制">
            <Select allowClear placeholder="未设置（继承默认）" options={TRI_STATE_OPTIONS} />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item name="downloadEngine" label="下载引擎">
            <Select allowClear placeholder="未设置（继承默认）" options={RECORDING_ENGINE_OPTIONS} />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item name="outputFormat" label="输出格式">
            <Select allowClear placeholder="未设置（继承默认）" options={OUTPUT_FORMAT_OPTIONS} />
          </Form.Item>
        </Col>
      </Row>
      <Row gutter={16}>
        <Col xs={24} md={8}>
          <Form.Item name="recordDanmaku" label="启用弹幕采集">
            <Select allowClear placeholder="未设置（继承默认）" options={TRI_STATE_OPTIONS} />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item name="danmakuOutput" label="弹幕输出格式">
            <Select allowClear placeholder="未设置（继承默认）" options={DANMAKU_OUTPUT_OPTIONS} />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item name="notificationsEnabled" label="启用通知">
            <Select allowClear placeholder="未设置（继承默认）" options={TRI_STATE_OPTIONS} />
          </Form.Item>
        </Col>
      </Row>
      <Row gutter={16}>
        <Col xs={24} md={8}>
          <Form.Item
            name="pollIntervalSecs"
            label="轮询间隔（秒）"
            extra="1–86400"
          >
            <InputNumber min={1} max={86400} precision={0} style={{ width: '100%' }} placeholder="未设置" />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item
            name="maxSegmentDurationSecs"
            label="最大分片时长（秒）"
            extra="0 表示不限制"
          >
            <InputNumber min={0} precision={0} style={{ width: '100%' }} placeholder="未设置" />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item name="maxSegmentSizeBytes" label="最大分片大小（字节）" extra="0 表示不限制">
            <InputNumber min={0} precision={0} style={{ width: '100%' }} placeholder="未设置" />
          </Form.Item>
        </Col>
      </Row>
      <Row gutter={16}>
        <Col xs={24} md={8}>
          <Form.Item name="minSegmentSizeBytes" label="最小保留分片大小（字节）">
            <InputNumber min={0} precision={0} style={{ width: '100%' }} placeholder="未设置" />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item name="maxConcurrentDownloads" label="最大并发下载数" extra="1–256">
            <InputNumber min={1} max={256} precision={0} style={{ width: '100%' }} placeholder="未设置" />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item name="maxConcurrentPostprocessors" label="最大并发后处理数" extra="1–256">
            <InputNumber min={1} max={256} precision={0} style={{ width: '100%' }} placeholder="未设置" />
          </Form.Item>
        </Col>
      </Row>
      <Row gutter={16}>
        <Col xs={24} md={8}>
          <Form.Item name="outputDirectory" label="录制输出目录">
            <Input placeholder="例如 /data/recordings（留空不设置）" />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item name="scheduleId" label="录制时段">
            <Select
              allowClear
              showSearch
              optionFilterProp="label"
              placeholder="未设置（不绑定录制时段）"
              options={schedules.map((schedule) => ({
                value: schedule.id,
                label: `${schedule.name}${schedule.enabled ? '' : '（已停用）'}`
              }))}
            />
          </Form.Item>
        </Col>
        <Col xs={24} md={8}>
          <Form.Item name="proxyRouteMode" label="代理路由">
            <Select
              allowClear
              placeholder="未设置（继承下层/默认）"
              options={PROXY_ROUTE_MODE_OPTIONS}
            />
          </Form.Item>
        </Col>
      </Row>
      <Form.Item noStyle shouldUpdate>
        {({ getFieldValue }) =>
          getFieldValue('proxyRouteMode') === 'saved' ? (
            <Form.Item
              name="proxyRouteSavedId"
              label="已保存代理"
              rules={[{ required: true, message: '请选择已保存代理' }]}
            >
              <Select
                showSearch
                optionFilterProp="label"
                placeholder="选择代理"
                options={proxies.map((proxy) => ({
                  value: proxy.id,
                  label: `${proxy.name}（${proxy.scheme}://${proxy.host}:${proxy.port}）`
                }))}
              />
            </Form.Item>
          ) : null
        }
      </Form.Item>
      <AccountSelectionFields accounts={accounts} />
      <PlatformLimitFields />
      <EngineOverrideFields />
      <PlatformOptionsFields />
    </>
  );
}
