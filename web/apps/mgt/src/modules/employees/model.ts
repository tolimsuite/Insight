export interface EmployeeStatusTag {
  label: string;
  color: string;
}

const EMPLOYEE_STATUS_TAGS: Record<string, EmployeeStatusTag> = {
  active: { label: '正常', color: 'success' },
  enabled: { label: '正常', color: 'success' },
  normal: { label: '正常', color: 'success' },
  '1': { label: '正常', color: 'success' },
  locked: { label: '已锁定', color: 'warning' },
  suspended: { label: '已停用', color: 'warning' },
  disabled: { label: '已禁用', color: 'default' },
  inactive: { label: '已禁用', color: 'default' },
  deleted: { label: '已删除', color: 'default' },
  '0': { label: '已禁用', color: 'default' }
};

export function employeeStatusTag(status: string | null | undefined): EmployeeStatusTag {
  const value = status?.trim();
  if (!value) {
    return { label: '—', color: 'default' };
  }
  return EMPLOYEE_STATUS_TAGS[value.toLowerCase()] ?? { label: value, color: 'default' };
}
