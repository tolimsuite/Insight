import type { ConfigPatchDto } from '@insight/api-client';
import { Space, Tag } from 'antd';
import type { ReactElement } from 'react';

import { configPatchSummaryItems } from '../model';
import type { ConfigSummaryLookup } from '../model';

interface ConfigSummaryTagsProps {
  config: ConfigPatchDto | null | undefined;
  lookup?: ConfigSummaryLookup;
  maxItems?: number;
}

export function ConfigSummaryTags({
  config,
  lookup,
  maxItems
}: ConfigSummaryTagsProps): ReactElement {
  const items = configPatchSummaryItems(config, lookup);
  if (items.length === 0) {
    return <Tag>未设置覆盖字段</Tag>;
  }
  const visible = maxItems !== undefined ? items.slice(0, maxItems) : items;
  const hidden = items.length - visible.length;
  return (
    <Space size={[4, 4]} wrap>
      {visible.map((item) => (
        <Tag key={item.key}>
          {item.label}：{item.value}
        </Tag>
      ))}
      {hidden > 0 ? <Tag>+{hidden}</Tag> : null}
    </Space>
  );
}
