import { describe, expect, test } from 'bun:test';

import { employeeStatusTag } from '../src/modules/employees/model';

describe('employee status helpers', () => {
  test('maps known BrainID statuses to labels and colors', () => {
    expect(employeeStatusTag('active')).toEqual({ label: '正常', color: 'success' });
    expect(employeeStatusTag(' ACTIVE ')).toEqual({ label: '正常', color: 'success' });
    expect(employeeStatusTag('1')).toEqual({ label: '正常', color: 'success' });
    expect(employeeStatusTag('locked')).toEqual({ label: '已锁定', color: 'warning' });
    expect(employeeStatusTag('disabled')).toEqual({ label: '已禁用', color: 'default' });
    expect(employeeStatusTag('0')).toEqual({ label: '已禁用', color: 'default' });
  });

  test('keeps unknown statuses and handles missing values', () => {
    expect(employeeStatusTag('pending-review')).toEqual({
      label: 'pending-review',
      color: 'default'
    });
    expect(employeeStatusTag(null)).toEqual({ label: '—', color: 'default' });
    expect(employeeStatusTag(undefined)).toEqual({ label: '—', color: 'default' });
    expect(employeeStatusTag('   ')).toEqual({ label: '—', color: 'default' });
  });
});
