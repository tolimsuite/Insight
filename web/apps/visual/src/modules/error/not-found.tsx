import { Button, Result } from 'antd';
import { history } from '@umijs/max';
import type { ReactElement } from 'react';

export default function NotFoundPage(): ReactElement {
  return (
    <div style={{ display: 'grid', minHeight: '100vh', placeItems: 'center', padding: 24 }}>
      <Result
        status="404"
        title="页面不存在"
        subTitle="请检查地址是否正确，或返回直播监控墙继续查看。"
        extra={
          <Button type="primary" onClick={() => history.push('/')}>
            返回监控墙
          </Button>
        }
      />
    </div>
  );
}
