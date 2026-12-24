import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { AuthProvider, useAuth } from '../src/react';
import type { Audience, AuthServiceLike, CurrentUser } from '../src/types';

const adminUser: CurrentUser = {
  subject: 'subject-admin',
  username: 'admin',
  userType: 'admin'
};

const regularUser: CurrentUser = {
  subject: 'subject-user',
  username: 'alice',
  userType: 'user'
};

function createService(overrides: Partial<AuthServiceLike> = {}): AuthServiceLike {
  return {
    getCurrentUser: vi.fn(async () => undefined),
    loginUrl: vi.fn((audience: Audience) => `/auth/login/${audience}`),
    logout: vi.fn(async () => undefined),
    ...overrides
  };
}

function AuthProbe() {
  const { currentUser, isAuthenticated, isAdmin, loading, loginUrl, logout, refresh, sessionError } = useAuth();
  return (
    <div>
      <span data-testid="user">{currentUser?.username ?? 'anonymous'}</span>
      <span data-testid="auth">{String(isAuthenticated)}</span>
      <span data-testid="admin">{String(isAdmin)}</span>
      <span data-testid="loading">{String(loading)}</span>
      <span data-testid="session-error">{sessionError?.message ?? 'none'}</span>
      <span data-testid="login-url">{loginUrl('admin')}</span>
      <button data-testid="logout" type="button" onClick={() => void logout()} />
      <button data-testid="retry" type="button" onClick={() => void refresh()} />
    </div>
  );
}

afterEach(cleanup);

describe('useAuth', () => {
  it('requires a provider', () => {
    const consoleError = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    try {
      expect(() => render(<AuthProbe />)).toThrow('useAuth requires an AuthProvider');
    } finally {
      consoleError.mockRestore();
    }
  });
});

describe('AuthProvider', () => {
  it('uses the initial current user without fetching', () => {
    const service = createService();
    render(
      <AuthProvider service={service} initialCurrentUser={adminUser}>
        <AuthProbe />
      </AuthProvider>
    );

    expect(screen.getByTestId('user').textContent).toBe('admin');
    expect(screen.getByTestId('auth').textContent).toBe('true');
    expect(screen.getByTestId('admin').textContent).toBe('true');
    expect(screen.getByTestId('loading').textContent).toBe('false');
    expect(screen.getByTestId('login-url').textContent).toBe('/auth/login/admin');
    expect(service.getCurrentUser).not.toHaveBeenCalled();
  });

  it('fetches the current user on mount when none is provided', async () => {
    const service = createService({
      getCurrentUser: vi.fn(async () => regularUser)
    });
    render(
      <AuthProvider service={service}>
        <AuthProbe />
      </AuthProvider>
    );

    await waitFor(() => {
      expect(screen.getByTestId('user').textContent).toBe('alice');
    });
    expect(screen.getByTestId('auth').textContent).toBe('true');
    expect(screen.getByTestId('admin').textContent).toBe('false');
  });

  it('treats a 401 bootstrap response as anonymous without calling onSessionExpired', async () => {
    const service = createService({
      getCurrentUser: vi.fn(() => Promise.reject({ response: { status: 401 } }))
    });
    const onSessionExpired = vi.fn();
    render(
      <AuthProvider service={service} onSessionExpired={onSessionExpired}>
        <AuthProbe />
      </AuthProvider>
    );

    await waitFor(() => {
      expect(screen.getByTestId('loading').textContent).toBe('false');
    });
    expect(screen.getByTestId('user').textContent).toBe('anonymous');
    expect(screen.getByTestId('session-error').textContent).toBe('none');
    expect(onSessionExpired).not.toHaveBeenCalled();
  });

  it('retries a failed bootstrap session', async () => {
    const getCurrentUser = vi
      .fn<() => Promise<CurrentUser | undefined>>()
      .mockRejectedValueOnce({ response: { status: 500 } })
      .mockResolvedValueOnce(regularUser);
    const service = createService({ getCurrentUser });
    render(
      <AuthProvider service={service}>
        <AuthProbe />
      </AuthProvider>
    );

    await waitFor(() => {
      expect(screen.getByTestId('session-error').textContent).toBe(
        'Unable to load the current session'
      );
    });
    fireEvent.click(screen.getByTestId('retry'));

    await waitFor(() => {
      expect(screen.getByTestId('user').textContent).toBe('alice');
    });
    expect(screen.getByTestId('session-error').textContent).toBe('none');
  });

  it('reports an expired session when the periodic check is rejected as unauthorized', async () => {
    vi.useFakeTimers();
    try {
      const service = createService({
        getCurrentUser: vi.fn().mockRejectedValue({ response: { status: 401 } })
      });
      const onSessionExpired = vi.fn();
      render(
        <AuthProvider
          service={service}
          initialCurrentUser={adminUser}
          sessionCheckInterval={1000}
          onSessionExpired={onSessionExpired}
        >
          <AuthProbe />
        </AuthProvider>
      );

      await act(async () => {
        await vi.advanceTimersByTimeAsync(1000);
      });

      expect(service.getCurrentUser).toHaveBeenCalledTimes(1);
      expect(onSessionExpired).toHaveBeenCalledTimes(1);
      expect(screen.getByTestId('user').textContent).toBe('anonymous');
      expect(screen.getByTestId('session-error').textContent).toBe('none');
    } finally {
      vi.useRealTimers();
    }
  });

  it('keeps the current user when the periodic check fails with a server error', async () => {
    vi.useFakeTimers();
    try {
      const service = createService({
        getCurrentUser: vi.fn().mockRejectedValue({ response: { status: 500 } })
      });
      const onSessionExpired = vi.fn();
      render(
        <AuthProvider
          service={service}
          initialCurrentUser={adminUser}
          sessionCheckInterval={1000}
          onSessionExpired={onSessionExpired}
        >
          <AuthProbe />
        </AuthProvider>
      );

      await act(async () => {
        await vi.advanceTimersByTimeAsync(1000);
      });

      expect(onSessionExpired).not.toHaveBeenCalled();
      expect(screen.getByTestId('user').textContent).toBe('admin');
      expect(screen.getByTestId('session-error').textContent).toBe(
        'Unable to load the current session'
      );
    } finally {
      vi.useRealTimers();
    }
  });

  it('clears the current user and calls onLogout after logout succeeds', async () => {
    const service = createService();
    const onLogout = vi.fn();
    render(
      <AuthProvider service={service} initialCurrentUser={adminUser} onLogout={onLogout}>
        <AuthProbe />
      </AuthProvider>
    );

    fireEvent.click(screen.getByTestId('logout'));

    await waitFor(() => {
      expect(onLogout).toHaveBeenCalledTimes(1);
    });
    expect(service.logout).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId('user').textContent).toBe('anonymous');
    expect(screen.getByTestId('auth').textContent).toBe('false');
    expect(screen.getByTestId('admin').textContent).toBe('false');
  });

  it('passes the BrainID logout URL to onLogout without clearing the session first', async () => {
    const service = createService({
      logout: vi.fn(async () => 'https://brainid.test/oauth2/logout?id_token_hint=test')
    });
    const onLogout = vi.fn();
    render(
      <AuthProvider service={service} initialCurrentUser={adminUser} onLogout={onLogout}>
        <AuthProbe />
      </AuthProvider>
    );

    fireEvent.click(screen.getByTestId('logout'));

    await waitFor(() => {
      expect(onLogout).toHaveBeenCalledWith('https://brainid.test/oauth2/logout?id_token_hint=test');
    });
    expect(service.logout).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId('user').textContent).toBe('admin');
  });

  it('clears the current user when no logout navigation callback is provided', async () => {
    const service = createService({
      logout: vi.fn(async () => 'https://brainid.test/oauth2/logout?id_token_hint=test')
    });
    render(
      <AuthProvider service={service} initialCurrentUser={adminUser}>
        <AuthProbe />
      </AuthProvider>
    );

    fireEvent.click(screen.getByTestId('logout'));

    await waitFor(() => {
      expect(screen.getByTestId('user').textContent).toBe('anonymous');
    });
  });

  it('rechecks an authenticated session when the window regains focus', async () => {
    const getCurrentUser = vi.fn().mockRejectedValue({ response: { status: 401 } });
    const service = createService({ getCurrentUser });
    const onSessionExpired = vi.fn();
    render(
      <AuthProvider
        service={service}
        initialCurrentUser={adminUser}
        sessionCheckInterval={1000}
        onSessionExpired={onSessionExpired}
      >
        <AuthProbe />
      </AuthProvider>
    );

    window.dispatchEvent(new Event('focus'));

    await waitFor(() => {
      expect(screen.getByTestId('user').textContent).toBe('anonymous');
    });
    expect(getCurrentUser).toHaveBeenCalledTimes(1);
    expect(onSessionExpired).toHaveBeenCalledTimes(1);
  });

  it('rechecks an authenticated session when the page becomes visible', async () => {
    const getCurrentUser = vi.fn().mockRejectedValue({ response: { status: 401 } });
    const service = createService({ getCurrentUser });
    const onSessionExpired = vi.fn();
    render(
      <AuthProvider
        service={service}
        initialCurrentUser={adminUser}
        sessionCheckInterval={1000}
        onSessionExpired={onSessionExpired}
      >
        <AuthProbe />
      </AuthProvider>
    );

    document.dispatchEvent(new Event('visibilitychange'));

    await waitFor(() => {
      expect(screen.getByTestId('user').textContent).toBe('anonymous');
    });
    expect(getCurrentUser).toHaveBeenCalledTimes(1);
    expect(onSessionExpired).toHaveBeenCalledTimes(1);
  });
});
