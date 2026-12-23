import { Button, Result } from 'antd';
import { history } from '@umijs/max';
import type { ReactElement } from 'react';

export default function NotFoundPage(): ReactElement {
  return (
    <div style={{ display: 'grid', minHeight: '100vh', placeItems: 'center', padding: 24 }}>
      <Result
        status="404"
        title="页面不存在"
        subTitle="请检查地址是否正确，或返回管理后台继续操作。"
        extra={
          <Button type="primary" onClick={() => history.push('/dashboard')}>
            返回运行总览
          </Button>
        }
      />
    </div>
  );
}
