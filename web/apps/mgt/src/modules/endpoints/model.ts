export type BindingFilterValue = 'all' | 'employee' | 'room' | 'unbound';

export const BINDING_FILTER_OPTIONS: { label: string; value: BindingFilterValue }[] = [
  { label: '全部', value: 'all' },
  { label: '员工', value: 'employee' },
  { label: '直播间', value: 'room' },
  { label: '未绑定', value: 'unbound' }
];
