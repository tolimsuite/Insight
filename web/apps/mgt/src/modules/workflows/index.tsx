import { Navigate } from '@umijs/max';
import type { ReactElement } from 'react';

import { WORKFLOW_ROUTES } from './routes';

export default function WorkflowsPage(): ReactElement {
  return <Navigate to={WORKFLOW_ROUTES.workflows} replace />;
}
