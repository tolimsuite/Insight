import { MinusCircleOutlined, PlusOutlined } from '@ant-design/icons';
import { Button, Col, Form, Input, InputNumber, Row, Select, Typography } from 'antd';
import type { ReactElement } from 'react';

export type KeyValueScalarType = 'string' | 'number' | 'boolean' | 'null';

export interface KeyValueFormRow {
  key?: string;
  value?: string | number | boolean | null;
  valueType?: KeyValueScalarType;
}

interface KeyValueFormListProps {
  name: string | (string | number)[];
  addLabel: string;
  keyPlaceholder?: string;
  valuePlaceholder?: string;
  valueTypeEnabled?: boolean;
  emptyText?: string;
}

const VALUE_TYPE_OPTIONS = [
  { label: '文本', value: 'string' },
  { label: '数字', value: 'number' },
  { label: '布尔', value: 'boolean' },
  { label: '空值 null', value: 'null' }
];

function defaultRow(valueTypeEnabled: boolean): KeyValueFormRow {
  return valueTypeEnabled
    ? { key: '', value: '', valueType: 'string' }
    : { key: '', value: '' };
}

export function KeyValueFormList({
  name,
  addLabel,
  keyPlaceholder = '键',
  valuePlaceholder = '值',
  valueTypeEnabled = false,
  emptyText
}: KeyValueFormListProps): ReactElement {
  const form = Form.useFormInstance();
  const namePath = Array.isArray(name) ? name : [name];
  const rows = Form.useWatch(namePath, form) as KeyValueFormRow[] | undefined;

  return (
    <Form.List name={name}>
      {(fields, { add, remove }) => (
        <div style={{ marginBottom: 16 }}>
          {fields.length === 0 && emptyText ? (
            <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 8 }}>
              {emptyText}
            </Typography.Text>
          ) : null}
          {fields.map((field) => {
            const valueType: KeyValueScalarType = valueTypeEnabled
              ? (rows?.[field.name]?.valueType ?? 'string')
              : 'string';
            const keySpan = valueTypeEnabled ? 8 : 10;
            const typeSpan = valueTypeEnabled ? 4 : 0;
            const valueSpan = valueTypeEnabled ? 10 : 12;
            return (
              <Row gutter={8} key={field.key} align="top" style={{ marginBottom: 8 }}>
                <Col xs={24} md={keySpan}>
                  <Form.Item name={[field.name, 'key']} style={{ marginBottom: 8 }}>
                    <Input placeholder={keyPlaceholder} />
                  </Form.Item>
                </Col>
                {valueTypeEnabled ? (
                  <Col xs={12} md={typeSpan}>
                    <Form.Item name={[field.name, 'valueType']} style={{ marginBottom: 8 }}>
                      <Select
                        options={VALUE_TYPE_OPTIONS}
                        onChange={(nextType: KeyValueScalarType) => {
                          const nextValue =
                            nextType === 'number'
                              ? 0
                              : nextType === 'boolean'
                                ? false
                                : nextType === 'null'
                                  ? null
                                  : '';
                          form.setFieldValue([...namePath, field.name, 'value'], nextValue);
                        }}
                      />
                    </Form.Item>
                  </Col>
                ) : null}
                <Col xs={20} md={valueSpan}>
                  {valueType === 'null' ? (
                    <div
                      style={{
                        minHeight: 32,
                        padding: '4px 11px',
                        border: '1px solid transparent',
                        opacity: 0.65
                      }}
                    >
                      null（不覆盖下层）
                    </div>
                  ) : (
                    <Form.Item name={[field.name, 'value']} style={{ marginBottom: 8 }}>
                      {valueType === 'number' ? (
                        <InputNumber style={{ width: '100%' }} placeholder={valuePlaceholder} />
                      ) : valueType === 'boolean' ? (
                        <Select
                          options={[
                            { label: 'true', value: true },
                            { label: 'false', value: false }
                          ]}
                        />
                      ) : (
                        <Input placeholder={valuePlaceholder} />
                      )}
                    </Form.Item>
                  )}
                </Col>
                <Col xs={4} md={2}>
                  <Button
                    danger
                    block
                    icon={<MinusCircleOutlined />}
                    aria-label="删除该项"
                    onClick={() => remove(field.name)}
                  />
                </Col>
              </Row>
            );
          })}
          <Button
            type="dashed"
            block
            icon={<PlusOutlined />}
            onClick={() => add(defaultRow(valueTypeEnabled))}
          >
            {addLabel}
          </Button>
        </div>
      )}
    </Form.List>
  );
}

interface StringListFormListProps {
  name: string | (string | number)[];
  addLabel: string;
  placeholder?: string;
  emptyText?: string;
}

export function StringListFormList({
  name,
  addLabel,
  placeholder,
  emptyText
}: StringListFormListProps): ReactElement {
  return (
    <Form.List name={name}>
      {(fields, { add, remove }) => (
        <div style={{ marginBottom: 16 }}>
          {fields.length === 0 && emptyText ? (
            <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 8 }}>
              {emptyText}
            </Typography.Text>
          ) : null}
          {fields.map((field) => (
            <Row gutter={8} key={field.key} align="top" style={{ marginBottom: 8 }}>
              <Col flex="auto">
                <Form.Item name={field.name} style={{ marginBottom: 8 }}>
                  <Input placeholder={placeholder} />
                </Form.Item>
              </Col>
              <Col flex="none">
                <Button
                  danger
                  icon={<MinusCircleOutlined />}
                  aria-label="删除该项"
                  onClick={() => remove(field.name)}
                />
              </Col>
            </Row>
          ))}
          <Button
            type="dashed"
            block
            icon={<PlusOutlined />}
            onClick={() => add('')}
          >
            {addLabel}
          </Button>
        </div>
      )}
    </Form.List>
  );
}
