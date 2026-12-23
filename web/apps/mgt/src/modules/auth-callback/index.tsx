import { getApiErrorMessage } from '@insight/site-utils';
import { Button, Result, Spin, theme } from 'antd';
import { useLocation, useParams } from '@umijs/max';
import { useEffect, useRef, useState } from 'react';
import type { ReactElement } from 'react';

import { LOGIN_AUDIENCE } from '@/constants';
import { apiClient, authService } from '@/requests';
import { takeLoginReturnPath } from '@/utils/login-flow';

type CallbackState = { phase: 'working' } | { phase: 'failed'; message: string };

export default function AuthCallbackPage(): ReactElement {
  const { token } = theme.useToken();
  const { search } = useLocation();
  const params = useParams<{ audience?: string }>();
  const started = useRef(false);
  const [state, setState] = useState<CallbackState>({ phase: 'working' });

  useEffect(() => {
    if (started.current) {
      return;
    }
    started.current = true;

    const audience = params.audience ?? '';
    if (audience !== LOGIN_AUDIENCE) {
      setState({ phase: 'failed', message: '登录回调地址中的登录身份无效。' });
      return;
    }

    const query = new URLSearchParams(search);
    void apiClient.auth
      .completeLogin({
        audience,
        code: query.get('code') ?? undefined,
        state: query.get('state') ?? undefined,
        error: query.get('error') ?? undefined
      })
      .then(() => {
        window.location.replace(takeLoginReturnPath());
      })
      .catch((error: unknown) => {
        setState({
          phase: 'failed',
          message: getApiErrorMessage(error, '登录回调失败，请重新发起登录。')
        });
      });
  }, [params.audience, search]);

  if (state.phase === 'working') {
    return (
      <main style={{ display: 'grid', minHeight: '100vh', placeItems: 'center', gap: 16, background: token.colorBgLayout }}>
        <Spin size="large" />
        <span style={{ color: token.colorTextSecondary }}>正在确认登录，请稍候…</span>
      </main>
    );
  }

  return (
    <main style={{ display: 'grid', minHeight: '100vh', placeItems: 'center', padding: 24, background: token.colorBgLayout }}>
      <Result
        status="error"
        title="登录没有完成"
        subTitle={state.message}
        extra={
          <Button
            type="primary"
            onClick={() => window.location.assign(authService.loginUrl(LOGIN_AUDIENCE))}
          >
            重新登录
          </Button>
        }
      />
    </main>
  );
}
