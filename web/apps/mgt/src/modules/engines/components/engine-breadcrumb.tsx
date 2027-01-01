import { Breadcrumb } from 'antd';
import { Link } from '@umijs/max';
import type { ReactElement } from 'react';

export interface EngineBreadcrumbItem {
  title: string;
  to?: string;
}

interface EngineBreadcrumbProps {
  items?: EngineBreadcrumbItem[];
}

export function EngineBreadcrumb({ items = [] }: EngineBreadcrumbProps): ReactElement {
  return (
    <Breadcrumb
      style={{ marginBottom: 16 }}
      items={[
        { title: <Link to="/config">配置中心</Link> },
        { title: <Link to="/config/engines">引擎设置</Link> },
        ...items.map((item) => ({
          title: item.to ? <Link to={item.to}>{item.title}</Link> : item.title
        }))
      ]}
    />
  );
}
