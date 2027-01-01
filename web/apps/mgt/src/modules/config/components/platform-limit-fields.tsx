import { MinusCircleOutlined, PlusOutlined } from '@ant-design/icons';
import { Button, Col, Form, InputNumber, Row, Select, Typography } from 'antd';
import type { ReactElement } from 'react';

import { PLATFORM_OPTIONS } from '@/utils/platforms';

export function PlatformLimitFields(): ReactElement {
  return (
    <Form.List name="platformLimits">
      {(fields, { add, remove }) => (
        <div style={{ marginBottom: 16 }}>
          <Typography.Text strong style={{ display: 'block', marginBottom: 8 }}>
            平台并发限制
          </Typography.Text>
          {fields.length === 0 ? (
            <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 8 }}>
              未设置平台并发限制。
            </Typography.Text>
          ) : null}
          {fields.map((field) => (
            <Row gutter={8} key={field.key} align="top" style={{ marginBottom: 8 }}>
              <Col xs={24} md={12}>
                <Form.Item name={[field.name, 'platform']} style={{ marginBottom: 8 }}>
                  <Select
                    allowClear
                    showSearch
                    optionFilterProp="label"
                    placeholder="选择平台"
                    options={PLATFORM_OPTIONS}
                  />
                </Form.Item>
              </Col>
              <Col xs={16} md={10}>
                <Form.Item name={[field.name, 'limit']} style={{ marginBottom: 8 }}>
                  <InputNumber
                    min={1}
                    max={256}
                    precision={0}
                    style={{ width: '100%' }}
                    placeholder="并发数（1–256）"
                  />
                </Form.Item>
              </Col>
              <Col xs={8} md={2}>
                <Button
                  danger
                  block
                  icon={<MinusCircleOutlined />}
                  aria-label="删除平台并发限制"
                  onClick={() => remove(field.name)}
                />
              </Col>
            </Row>
          ))}
          <Button
            type="dashed"
            block
            icon={<PlusOutlined />}
            onClick={() => add({ platform: undefined, limit: undefined })}
          >
            添加平台并发限制
          </Button>
        </div>
      )}
    </Form.List>
  );
}
