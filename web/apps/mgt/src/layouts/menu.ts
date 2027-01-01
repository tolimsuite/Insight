import {
  ApartmentOutlined,
  BranchesOutlined,
  ControlOutlined,
  NotificationOutlined,
  VideoCameraOutlined
} from '@ant-design/icons';
import type { MenuDataItem } from '@ant-design/pro-components';
import { createElement } from 'react';
import type { ReactNode } from 'react';

import routes from '../../config/routes';
import type { AppRoute } from '../../config/routes';

const GROUP_ICONS: Record<string, ReactNode> = {
  直播与录制: createElement(VideoCameraOutlined),
  配置中心: createElement(ControlOutlined),
  后处理: createElement(BranchesOutlined),
  通知中心: createElement(NotificationOutlined),
  终端与运维: createElement(ApartmentOutlined)
};

function findLayoutRoutes(items: AppRoute[]): AppRoute[] {
  const layout = items.find((item) => item.component?.includes('basic-layout'));
  return layout?.routes ?? [];
}

export function buildMenuData(): MenuDataItem[] {
  const leaf = (node: AppRoute): MenuDataItem => ({
    path: node.path,
    name: node.name,
    icon: node.icon
  });

  const result: MenuDataItem[] = [];
  const groups = new Map<string, MenuDataItem>();

  for (const node of findLayoutRoutes(routes)) {
    if (!node.path || node.redirect || node.hideInMenu || !node.name) {
      continue;
    }
    if (!node.menuGroup) {
      result.push(leaf(node));
      continue;
    }
    let group = groups.get(node.menuGroup);
    if (!group) {
      group = {
        path: `/__group__/${encodeURIComponent(node.menuGroup)}`,
        name: node.menuGroup,
        icon: GROUP_ICONS[node.menuGroup],
        children: []
      };
      groups.set(node.menuGroup, group);
      result.push(group);
    }
    group.children?.push({ path: node.path, name: node.name });
  }
  return result;
}
