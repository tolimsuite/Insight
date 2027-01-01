import { Breadcrumb } from 'antd';
import { Link } from '@umijs/max';
import type { ReactElement } from 'react';

export interface ConfigBreadcrumbItem {
  title: string;
  to?: string;
}

interface ConfigBreadcrumbProps {
  items?: ConfigBreadcrumbItem[];
}

export function ConfigBreadcrumb({ items = [] }: ConfigBreadcrumbProps): ReactElement {
  return (
    <Breadcrumb
      style={{ marginBottom: 16 }}
      items={[
        { title: <Link to="/config">配置中心</Link> },
        ...items.map((item) => ({
          title: item.to ? <Link to={item.to}>{item.title}</Link> : item.title
        }))
      ]}
    />
  );
}
