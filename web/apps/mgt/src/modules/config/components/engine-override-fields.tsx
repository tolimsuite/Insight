import { Col, Collapse, Form, Input, InputNumber, Row, Select } from 'antd';
import type { ReactElement } from 'react';

import { StringListFormList } from '@/components/form-lists';

const TRI_STATE_OPTIONS = [
  { label: '开启', value: 'true' },
  { label: '关闭', value: 'false' }
];

export function EngineOverrideFields(): ReactElement {
  const items = [
    {
      key: 'mesio',
      label: 'Mesio 引擎覆盖',
      forceRender: true,
      children: (
        <Row gutter={16}>
          <Col xs={24} md={12}>
            <Form.Item
              name={['engineOverrides', 'mesio', 'bufferSize']}
              label="FLV 缓冲区大小（字节）"
              extra="留空表示继承下层；范围 65536–67108864"
            >
              <InputNumber
                min={64 * 1024}
                max={64 * 1024 * 1024}
                step={1024}
                precision={0}
                style={{ width: '100%' }}
                placeholder="未设置"
              />
            </Form.Item>
          </Col>
          <Col xs={8} md={4}>
            <Form.Item name={['engineOverrides', 'mesio', 'fixFlv']} label="修复 FLV">
              <Select allowClear placeholder="未设置" options={TRI_STATE_OPTIONS} />
            </Form.Item>
          </Col>
          <Col xs={8} md={4}>
            <Form.Item name={['engineOverrides', 'mesio', 'fixHls']} label="修复 HLS">
              <Select allowClear placeholder="未设置" options={TRI_STATE_OPTIONS} />
            </Form.Item>
          </Col>
          <Col xs={8} md={4}>
            <Form.Item name={['engineOverrides', 'mesio', 'fixDash']} label="修复 DASH">
              <Select allowClear placeholder="未设置" options={TRI_STATE_OPTIONS} />
            </Form.Item>
          </Col>
        </Row>
      )
    },
    {
      key: 'ffmpeg',
      label: 'FFmpeg 引擎覆盖',
      forceRender: true,
      children: (
        <>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item
                name={['engineOverrides', 'ffmpeg', 'binaryPath']}
                label="外部 FFmpeg 路径"
                extra="留空使用内置 FFmpeg"
              >
                <Input placeholder="例如 /usr/bin/ffmpeg（留空继承）" />
              </Form.Item>
            </Col>
            <Col xs={24} md={12}>
              <Form.Item
                name={['engineOverrides', 'ffmpeg', 'userAgent']}
                label="User-Agent"
                extra="留空继承下层"
              >
                <Input placeholder="自定义 HTTP User-Agent" />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item
                name={['engineOverrides', 'ffmpeg', 'timeoutSecs']}
                label="连接超时（秒）"
                extra="1–3600"
              >
                <InputNumber
                  min={1}
                  max={3600}
                  precision={0}
                  style={{ width: '100%' }}
                  placeholder="未设置"
                />
              </Form.Item>
            </Col>
            <Col xs={24} md={12}>
              <Form.Item
                name={['engineOverrides', 'ffmpeg', 'gracefulStopTimeoutSecs']}
                label="优雅停止超时（秒）"
                extra="1–3600"
              >
                <InputNumber
                  min={1}
                  max={3600}
                  precision={0}
                  style={{ width: '100%' }}
                  placeholder="未设置"
                />
              </Form.Item>
            </Col>
          </Row>
          <Row gutter={16}>
            <Col xs={24} md={12}>
              <Form.Item label="额外输入参数">
                <StringListFormList
                  name={['engineOverrides', 'ffmpeg', 'inputArgs']}
                  addLabel="添加输入参数"
                  placeholder="例如 -re"
                />
              </Form.Item>
            </Col>
            <Col xs={24} md={12}>
              <Form.Item label="额外输出参数">
                <StringListFormList
                  name={['engineOverrides', 'ffmpeg', 'outputArgs']}
                  addLabel="添加输出参数"
                  placeholder="例如 -c copy"
                />
              </Form.Item>
            </Col>
          </Row>
        </>
      )
    }
  ];

  return <Collapse size="small" items={items} />;
}
