import { Collapse, Form, Typography } from 'antd';
import type { ReactElement } from 'react';

import { KeyValueFormList } from '@/components/form-lists';

export function PlatformOptionsFields(): ReactElement {
  const form = Form.useFormInstance();
  const preserved = Form.useWatch('platformOptionsExtra', form) as
    | Record<string, unknown>
    | undefined;
  const preservedKeys = preserved ? Object.keys(preserved) : [];

  return (
    <Collapse
      size="small"
      style={{ marginBottom: 16 }}
      items={[
        {
          key: 'platformOptions',
          label: '平台选项（高级，可折叠）',
          forceRender: true,
          children: (
            <>
              <Typography.Paragraph type="secondary" style={{ marginBottom: 8 }}>
                按平台键合并的额外配置；null 表示不覆盖下层。复杂对象值保持原样。
              </Typography.Paragraph>
              <KeyValueFormList
                name="platformOptions"
                valueTypeEnabled
                addLabel="添加平台选项"
                keyPlaceholder="平台键，如 douyin"
                valuePlaceholder="值"
                emptyText="未设置平台选项"
              />
              {preservedKeys.length > 0 ? (
                <Typography.Text type="secondary">
                  已保留的复杂值：{preservedKeys.join('、')}
                </Typography.Text>
              ) : null}
            </>
          )
        }
      ]}
    />
  );
}
