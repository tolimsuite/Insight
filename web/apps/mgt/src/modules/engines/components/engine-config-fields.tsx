import {
  Col,
  Divider,
  Form,
  Input,
  InputNumber,
  Row,
  Select,
  Switch,
  Tabs,
  Typography
} from 'antd';
import type { ReactElement } from 'react';

import { KeyValueFormList, StringListFormList } from '@/components/form-lists';

import {
  CONTINUITY_MODE_OPTIONS,
  DRM_KIND_OPTIONS,
  ENGINE_KIND_OPTIONS,
  FIX_STRATEGY_OPTIONS,
  HTTP_VERSION_OPTIONS,
  PROTOCOL_OPTIONS,
  SEQUENCE_HEADER_CHANGE_MODE_OPTIONS
} from '../model';

const NUMBER_INPUT_STYLE = { width: '100%' } as const;

const numProps = {
  min: 0,
  precision: 0,
  style: NUMBER_INPUT_STYLE
} as const;

export function EngineConfigFields(): ReactElement {
  const form = Form.useFormInstance();
  const drmKind = Form.useWatch(['config', 'drm', 'kind'], form) as
    | 'disabled'
    | 'static'
    | 'http'
    | undefined;

  const items = [
    {
      key: 'basic',
      label: '基础',
      forceRender: true,
      children: (
        <>
          <Row gutter={16}>
            <Col xs={24} md={8}>
              <Form.Item name={['config', 'kind']} label="引擎类型">
                <Select options={ENGINE_KIND_OPTIONS} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8}>
              <Form.Item name={['config', 'protocol']} label="流协议">
                <Select options={PROTOCOL_OPTIONS} />
              </Form.Item>
            </Col>
            <Col xs={12} md={4}>
              <Form.Item name={['config', 'raw_mode']} label="原始模式" valuePropName="checked">
                <Switch />
              </Form.Item>
            </Col>
          </Row>
          <Typography.Paragraph type="secondary">
            原始模式跳过修复管线直接保存媒体流；修复管线仍会保留配置但不生效。
          </Typography.Paragraph>

          <Divider titlePlacement="start">输出模板</Divider>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item
                name={['config', 'output', 'template']}
                label="输出路径模板"
                extra="支持 {platform}、{streamer}、{title}、{year}{month}{day}、{sequence} 等占位符。"
              >
                <Input placeholder="{platform}/{streamer}/{title}" />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'output', 'max_segment_chars']} label="路径段最大长度">
                <InputNumber {...numProps} min={8} max={255} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'output', 'sanitize']}
                label="清理文件名"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
          </Row>

          <Divider titlePlacement="start">分片</Divider>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'split', 'enabled']} label="启用分片" valuePropName="checked">
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'split', 'lossless']} label="无损分片" valuePropName="checked">
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'split', 'split_on_title_change']}
                label="标题变化时分片"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'split', 'manual_split_enabled']}
                label="允许手动分片"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item
                name={['config', 'split', 'max_file_size_bytes']}
                label="最大文件大小（字节）"
                extra="0 表示不限制。"
              >
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
            <Col xs={24} md={12}>
              <Form.Item
                name={['config', 'split', 'max_duration_secs']}
                label="最大时长（秒）"
                extra="留空使用录制计划时长。"
              >
                <InputNumber {...numProps} min={1} placeholder="不限制" />
              </Form.Item>
            </Col>
          </Row>
        </>
      )
    },
    {
      key: 'engines',
      label: '引擎参数',
      forceRender: true,
      children: (
        <>
          <Typography.Title level={5}>Mesio 设置</Typography.Title>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'mesio', 'channel_size']} label="管道容量">
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'mesio', 'flv_buffer_size_bytes']}
                label="FLV 缓冲区（字节）"
              >
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'mesio', 'flv_media_stall_timeout_secs']}
                label="FLV 停滞超时（秒）"
                extra="留空禁用看门狗。"
              >
                <InputNumber {...numProps} min={1} placeholder="禁用" />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'mesio', 'retry_delay_base_ms']} label="重试基础延迟（毫秒）">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'mesio', 'max_retry_delay_ms']} label="最大重试延迟（毫秒）">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
          </Row>
          <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
            HLS
          </Typography.Text>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'mesio', 'hls_concurrency']} label="并发下载数">
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'mesio', 'hls_playlist_fetch_timeout_secs']}
                label="播放列表超时（秒）"
              >
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'mesio', 'hls_playlist_refresh_interval_secs']}
                label="刷新间隔（秒）"
              >
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'mesio', 'hls_playlist_retries']} label="刷新重试次数">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'mesio', 'hls_segment_timeout_secs']} label="分片超时（秒）">
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'mesio', 'hls_segment_retries']} label="分片重试次数">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'mesio', 'hls_segment_retry_deadline_secs']}
                label="分片重试截止（秒）"
                extra="留空不限制。"
              >
                <InputNumber {...numProps} min={1} placeholder="不限制" />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'mesio', 'hls_max_stall_secs']}
                label="最大停滞时间（秒）"
                extra="留空禁用。"
              >
                <InputNumber {...numProps} min={1} placeholder="禁用" />
              </Form.Item>
            </Col>
          </Row>
          <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
            DASH
          </Typography.Text>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'mesio', 'dash_concurrency']} label="并发下载数">
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'mesio', 'dash_manifest_timeout_secs']}
                label="清单超时（秒）"
              >
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'mesio', 'dash_min_refresh_interval_secs']}
                label="最小刷新间隔（秒）"
              >
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'mesio', 'dash_manifest_retries']} label="清单重试次数">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'mesio', 'dash_segment_timeout_secs']} label="分片超时（秒）">
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'mesio', 'dash_segment_retries']} label="分片重试次数">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
            <Col xs={12} md={4}>
              <Form.Item
                name={['config', 'mesio', 'dash_include_video']}
                label="包含视频"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={4}>
              <Form.Item
                name={['config', 'mesio', 'dash_include_audio']}
                label="包含音频"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={24} md={4}>
              <Form.Item name={['config', 'mesio', 'dash_audio_language']} label="音频语言">
                <Input placeholder="例如 zh-CN" />
              </Form.Item>
            </Col>
          </Row>

          <Divider titlePlacement="start">FFmpeg 设置</Divider>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'ffmpeg', 'probe_size_bytes']} label="探测大小（字节）">
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'ffmpeg', 'analyze_duration_us']}
                label="分析时长（微秒）"
              >
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'ffmpeg', 'rw_timeout_secs']} label="读写超时（秒）">
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'ffmpeg', 'max_muxing_queue_size']}
                label="混流队列大小"
              >
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={12} md={4}>
              <Form.Item name={['config', 'ffmpeg', 'reconnect']} label="自动重连" valuePropName="checked">
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={4}>
              <Form.Item name={['config', 'ffmpeg', 'reconnect_delay_secs']} label="重连延迟（秒）">
                <InputNumber {...numProps} min={0} />
              </Form.Item>
            </Col>
            <Col xs={12} md={4}>
              <Form.Item name={['config', 'ffmpeg', 'max_reconnect_retries']} label="最大重连次数">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
                FFmpeg 输入选项
              </Typography.Text>
              <KeyValueFormList
                name={['config', 'ffmpeg', 'input_options']}
                addLabel="添加输入选项"
                keyPlaceholder="选项名，例如 reconnect"
                valuePlaceholder="选项值"
                emptyText="未设置输入选项"
              />
            </Col>
            <Col xs={24} md={12}>
              <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
                额外输入参数
              </Typography.Text>
              <StringListFormList
                name={['config', 'ffmpeg', 'extra_input_args']}
                addLabel="添加输入参数"
                placeholder="例如 -re"
                emptyText="未设置额外输入参数"
              />
            </Col>
          </Row>
        </>
      )
    },
    {
      key: 'fix',
      label: '修复管线',
      forceRender: true,
      children: (
        <>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'fix', 'enabled']}
                label="启用修复管线"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
          </Row>
          <Typography.Title level={5}>FLV 修复</Typography.Title>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'fix', 'flv', 'duplicate_tag_filtering']}
                label="重复标签过滤"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'fix', 'flv', 'duplicate_window_tags']}
                label="去重窗口（标签数）"
              >
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'fix', 'flv', 'duplicate_window_bytes']}
                label="去重窗口（字节）"
              >
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'fix', 'flv', 'keyframe_index']}
                label="写入关键帧索引"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'fix', 'flv', 'replay_offset_matching']}
                label="回放偏移匹配"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'fix', 'flv', 'replay_backjump_threshold_ms']}
                label="回退阈值（毫秒）"
              >
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'fix', 'flv', 'drop_duplicate_sequence_headers']}
                label="丢弃重复序列头"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'fix', 'flv', 'repair_strategy']} label="时间戳修复策略">
                <Select options={FIX_STRATEGY_OPTIONS} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={8}>
              <Form.Item
                name={['config', 'fix', 'flv', 'sequence_header_change_mode']}
                label="序列头变化检测"
              >
                <Select options={SEQUENCE_HEADER_CHANGE_MODE_OPTIONS} />
              </Form.Item>
            </Col>
            <Col xs={24} md={8}>
              <Form.Item name={['config', 'fix', 'flv', 'continuity_mode']} label="时间轴连续性">
                <Select options={CONTINUITY_MODE_OPTIONS} />
              </Form.Item>
            </Col>
          </Row>
          <Typography.Title level={5}>HLS / DASH 修复</Typography.Title>
          <Row gutter={16}>
            <Col xs={8} md={6}>
              <Form.Item
                name={['config', 'fix', 'hls', 'defragment']}
                label="重组 fMP4"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={8} md={6}>
              <Form.Item
                name={['config', 'fix', 'hls', 'split_segments']}
                label="按不连续点分片"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={8} md={6}>
              <Form.Item
                name={['config', 'fix', 'hls', 'segment_limiter']}
                label="执行分片限制"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
          </Row>
          <Typography.Title level={5}>MP4 校验</Typography.Title>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'fix', 'mp4', 'validate_fragments']}
                label="校验分片"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'fix', 'mp4', 'recover_truncated']}
                label="恢复截断分片"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
          </Row>
        </>
      )
    },
    {
      key: 'network',
      label: 'HTTP 网络',
      forceRender: true,
      children: (
        <>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
                请求头
              </Typography.Text>
              <KeyValueFormList
                name={['config', 'http', 'headers']}
                addLabel="添加请求头"
                keyPlaceholder="Header 名称"
                valuePlaceholder="Header 值"
                emptyText="未设置自定义请求头"
              />
            </Col>
            <Col xs={24} md={12}>
              <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
                查询参数
              </Typography.Text>
              <KeyValueFormList
                name={['config', 'http', 'params']}
                addLabel="添加查询参数"
                keyPlaceholder="参数名"
                valuePlaceholder="参数值"
                emptyText="未设置额外查询参数"
              />
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item name={['config', 'http', 'cookies']} label="Cookie">
                <Input.TextArea rows={2} placeholder="key=value; other=value" />
              </Form.Item>
            </Col>
            <Col xs={24} md={12}>
              <Form.Item name={['config', 'http', 'user_agent']} label="User-Agent">
                <Input placeholder="留空使用引擎默认值" />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item name={['config', 'http', 'proxy']} label="代理 URL">
                <Input placeholder="http://、https:// 或 socks5://（可选）" />
              </Form.Item>
            </Col>
            <Col xs={12} md={3}>
              <Form.Item
                name={['config', 'http', 'use_system_proxy']}
                label="系统代理"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={3}>
              <Form.Item
                name={['config', 'http', 'follow_redirects']}
                label="跟随重定向"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={24} md={6}>
              <Form.Item name={['config', 'http', 'http_version']} label="HTTP 版本">
                <Select options={HTTP_VERSION_OPTIONS} />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'http', 'timeout_secs']}
                label="总超时（秒）"
                extra="0 表示禁用。"
              >
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'http', 'connect_timeout_secs']} label="连接超时（秒）">
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'http', 'read_timeout_secs']} label="读取超时（秒）">
                <InputNumber {...numProps} min={1} />
              </Form.Item>
            </Col>
            <Col xs={6} md={3}>
              <Form.Item name={['config', 'http', 'force_ipv4']} label="仅 IPv4" valuePropName="checked">
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={6} md={3}>
              <Form.Item name={['config', 'http', 'force_ipv6']} label="仅 IPv6" valuePropName="checked">
                <Switch />
              </Form.Item>
            </Col>
          </Row>
        </>
      )
    },
    {
      key: 'drm',
      label: 'DRM / CDN / 刷新',
      forceRender: true,
      children: (
        <>
          <Typography.Title level={5}>DRM 密钥</Typography.Title>
          <Row gutter={16}>
            <Col xs={24} md={8}>
              <Form.Item name={['config', 'drm', 'kind']} label="密钥提供方式">
                <Select options={DRM_KIND_OPTIONS} />
              </Form.Item>
            </Col>
          </Row>
          {drmKind === 'static' ? (
            <>
              <Form.Item label="静态密钥规格">
                <StringListFormList
                  name={['config', 'drm', 'static', 'key_specs']}
                  addLabel="添加密钥规格"
                  placeholder="KID:KEY、*:KEY 或 32 位十六进制 KEY"
                  emptyText="未设置密钥规格"
                />
              </Form.Item>
              <Form.Item
                name={['config', 'drm', 'static', 'key_file']}
                label="密钥文件路径"
                extra="密钥规格与密钥文件至少填写一项。"
              >
                <Input placeholder="/data/keys/cenc.keys（可选）" />
              </Form.Item>
            </>
          ) : null}
          {drmKind === 'http' ? (
            <>
              <Form.Item name={['config', 'drm', 'http', 'url']} label="密钥服务 URL">
                <Input placeholder="https://example.com/keys?kid={kid}" />
              </Form.Item>
              <Row gutter={16}>
                <Col xs={24} md={16}>
                  <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
                    密钥服务请求头
                  </Typography.Text>
                  <KeyValueFormList
                    name={['config', 'drm', 'http', 'headers']}
                    addLabel="添加请求头"
                    keyPlaceholder="Header 名称"
                    valuePlaceholder="Header 值"
                    emptyText="未设置请求头"
                  />
                </Col>
                <Col xs={24} md={8}>
                  <Form.Item name={['config', 'drm', 'http', 'timeout_secs']} label="请求超时（秒）">
                    <InputNumber {...numProps} min={1} />
                  </Form.Item>
                </Col>
              </Row>
            </>
          ) : null}

          <Divider titlePlacement="start">CDN 与故障转移</Divider>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item label="优选主机 / 域名后缀">
                <StringListFormList
                  name={['config', 'cdn', 'preferred_hosts']}
                  addLabel="添加优选主机"
                  placeholder="例如 *.douyinvod.com"
                  emptyText="未设置优选主机"
                />
              </Form.Item>
            </Col>
            <Col xs={24} md={12}>
              <Form.Item label="黑名单主机">
                <StringListFormList
                  name={['config', 'cdn', 'blacklisted_hosts']}
                  addLabel="添加黑名单主机"
                  placeholder="例如 bad.example.com"
                  emptyText="未设置黑名单"
                />
              </Form.Item>
            </Col>
          </Row>
          <Form.Item label="额外候选地址">
            <StringListFormList
              name={['config', 'cdn', 'candidate_urls']}
              addLabel="添加候选地址"
              placeholder="https://cdn.example.com/live/stream.flv"
              emptyText="未设置候选地址"
            />
          </Form.Item>
          <Row gutter={16}>
            <Col xs={12} md={4}>
              <Form.Item
                name={['config', 'cdn', 'failover_enabled']}
                label="启用故障转移"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={4}>
              <Form.Item
                name={['config', 'cdn', 'compare_sources']}
                label="比较候选源"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={4}>
              <Form.Item name={['config', 'cdn', 'comparison_timeout_secs']} label="比较超时（秒）">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
            <Col xs={12} md={4}>
              <Form.Item name={['config', 'cdn', 'comparison_sample_bytes']} label="比较采样（字节）">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
            <Col xs={12} md={4}>
              <Form.Item name={['config', 'cdn', 'max_sources']} label="最大候选数" extra="0 不限制">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
          </Row>

          <Divider titlePlacement="start">过期 URL 刷新</Divider>
          <Row gutter={16}>
            <Col xs={12} md={6}>
              <Form.Item
                name={['config', 'url_refresh', 'enabled']}
                label="启用 URL 刷新"
                valuePropName="checked"
              >
                <Switch />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'url_refresh', 'lead_secs']} label="提前刷新（秒）">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'url_refresh', 'retry_interval_secs']} label="重试间隔（秒）">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
            <Col xs={12} md={6}>
              <Form.Item name={['config', 'url_refresh', 'max_attempts']} label="最大尝试次数">
                <InputNumber {...numProps} />
              </Form.Item>
            </Col>
          </Row>
        </>
      )
    }
  ];

  return <Tabs size="small" items={items} />;
}
