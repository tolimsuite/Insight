export const WORKFLOW_ROUTES = {
  workflows: '/workflows',
  workflowCreate: '/workflows/create',
  workflowDetail: (id: string): string => `/workflows/${encodeURIComponent(id)}`,
  presets: '/workflow-presets',
  presetCreate: '/workflow-presets/create',
  presetDetail: (id: string): string => `/workflow-presets/${encodeURIComponent(id)}`,
  recipes: '/workflow-recipes',
  recipeCreate: '/workflow-recipes/create',
  recipeDetail: (id: string): string => `/workflow-recipes/${encodeURIComponent(id)}`,
  tasks: '/workflow-tasks',
  taskDetail: (id: string): string => `/workflow-tasks/${encodeURIComponent(id)}`
} as const;
