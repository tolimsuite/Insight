import { Spin } from 'antd';

export default function Loading() {
  return (
    <div style={{ display: 'grid', minHeight: '100vh', placeItems: 'center' }}>
      <Spin size="large" />
    </div>
  );
}
