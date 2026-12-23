import { expect, test } from '@playwright/test';
import { apiBasePath } from '@insight/api-client';

test('reports API process health', async ({ request }) => {
  const response = await request.get(`${apiBasePath}/health`);

  expect(response.status()).toBe(200);
  expect(await response.json()).toEqual({ status: 'ok' });
});

test('requires authentication for the current user endpoint', async ({ request }) => {
  const response = await request.get(`${apiBasePath}/auth/me`);

  expect(response.status()).toBe(401);
  expect(await response.json()).toMatchObject({
    status: 401,
    code: 'AUTHENTICATION_REQUIRED'
  });
});

test('requires authentication for admin room endpoints', async ({ request }) => {
  const response = await request.get(`${apiBasePath}/rooms`);

  expect(response.status()).toBe(401);
  expect(await response.json()).toMatchObject({
    status: 401,
    code: 'AUTHENTICATION_REQUIRED'
  });
});

test('rejects an unknown login audience before starting OIDC', async ({ request }) => {
  const response = await request.get(`${apiBasePath}/auth/login/unknown`);

  expect(response.status()).toBe(400);
  expect(await response.json()).toMatchObject({
    status: 400,
    code: 'INVALID_AUDIENCE'
  });
});
