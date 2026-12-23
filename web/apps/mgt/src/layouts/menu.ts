import type { MenuDataItem } from '@ant-design/pro-components';

import routes from '../../config/routes';
import type { AppRoute } from '../../config/routes';

function findLayoutRoutes(items: AppRoute[]): AppRoute[] {
  const layout = items.find((item) => item.component?.includes('basic-layout'));
  return layout?.routes ?? [];
}

export function buildMenuData(): MenuDataItem[] {
  const convert = (nodes: AppRoute[]): MenuDataItem[] =>
    nodes
      .filter((node) => node.path && !node.redirect && !node.hideInMenu && node.name)
      .map((node) => ({
        path: node.path,
        name: node.name,
        icon: node.icon,
        children: node.routes ? convert(node.routes) : undefined
      }));
  return convert(findLayoutRoutes(routes));
}
