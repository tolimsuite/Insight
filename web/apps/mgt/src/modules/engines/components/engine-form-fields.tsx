import { PLATFORM_OPTIONS } from '@/utils/platforms';
import { Form, Input, Select } from 'antd';
import type { ReactElement } from 'react';

import { SCOPE_KIND_OPTIONS, scopeRequiresReference } from '../model';
import { EngineConfigFields } from './engine-config-fields';

export function EngineFormFields(): ReactElement {
  const form = Form.useFormInstance();
  const scopeKind = (Form.useWatch('scopeKind', form) as string | undefined) ?? 'global';

  return (
    <>
      <Form.Item
        name="name"
        label="档案名称"
        rules={[
          { required: true, whitespace: true, message: '请输入档案名称' },
          { max: 200, message: '档案名称不能超过 200 个字符' }
        ]}
      >
        <Input placeholder="例如 抖音直链下载配置" maxLength={200} />
      </Form.Item>
      <Form.Item
        name="scopeKind"
        label="生效范围"
        rules={[{ required: true, message: '请选择生效范围' }]}
      >
        <Select
          options={SCOPE_KIND_OPTIONS}
          onChange={() => form.setFieldValue('scopeRef', undefined)}
        />
      </Form.Item>
      {scopeRequiresReference(scopeKind) ? (
        <Form.Item
          name="scopeRef"
          label="范围引用"
          rules={[{ required: true, whitespace: true, message: '请填写或选择范围引用' }]}
          extra={
            scopeKind === 'room'
              ? '房间 UUID'
              : scopeKind === 'template'
                ? '命名模板标识'
                : '平台标识'
          }
        >
          {scopeKind === 'platform' ? (
            <Select showSearch optionFilterProp="label" options={PLATFORM_OPTIONS} />
          ) : (
            <Input
              placeholder={
                scopeKind === 'room'
                  ? '房间 UUID'
                  : scopeKind === 'template'
                    ? '模板标识'
                    : '引用值'
              }
            />
          )}
        </Form.Item>
      ) : null}
      <EngineConfigFields />
    </>
  );
}
