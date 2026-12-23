import { Outlet } from '@umijs/max';
import type { ReactElement } from 'react';

export default function AppShell(): ReactElement {
  return <Outlet />;
}
