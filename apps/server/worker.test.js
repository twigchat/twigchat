import assert from "node:assert/strict";
import test from "node:test";
import worker from "./worker.js";

const endpoint = "https://worker.example/token";
const env = {
  KICK_CLIENT_ID: "test-app",
  KICK_CLIENT_SECRET: "test-secret",
  AUTH_LIMIT: { limit: async () => ({ success: true }) },
};
const exchange = {
  client_id: "test-app",
  grant_type: "authorization_code",
  redirect_uri: "http://localhost:3001/kick/callback",
  code: "code",
  code_verifier: "x".repeat(43),
};
const refresh = { client_id: "test-app", grant_type: "refresh_token", refresh_token: "old" };
const pair = {
  access_token: "access",
  refresh_token: "rotated",
  expires_in: 3600,
  scope: "user:read chat:write",
};
const post = (form) => new Request(endpoint, { method: "POST", body: new URLSearchParams(form) });

for (const form of [exchange, refresh]) {
  test(form.grant_type + " exchanges the grant only at Kick", async (t) => {
    const request = t.mock.method(globalThis, "fetch", async (url, options) => {
      assert.equal(url, "https://id.kick.com/oauth/token");
      assert.equal(options.redirect, "manual");
      assert.deepEqual(Object.fromEntries(options.body), {
        ...form,
        client_secret: env.KICK_CLIENT_SECRET,
      });
      return Response.json({ ...pair, extra: "private" });
    });
    const result = await worker.fetch(post(form), env);
    assert.equal(result.status, 200);
    assert.equal(result.headers.get("Cache-Control"), "no-store");
    assert.deepEqual(await result.json(), pair);
    assert.equal(request.mock.callCount(), 1);
  });
}

test("rejects unsupported grants, extra or duplicate fields, alternate callbacks and oversized input before contacting Kick", async (t) => {
  const upstream = t.mock.method(globalThis, "fetch", () => {
    throw Error("unexpected upstream");
  });
  for (const form of [
    { ...exchange, grant_type: "client_credentials" },
    { ...exchange, redirect_uri: "https://elsewhere.example/" },
    { ...refresh, refresh_token: "x".repeat(8193) },
    { ...refresh, client_secret: "arbitrary" },
    { ...exchange, code_verifier: "short" },
    { ...refresh, client_id: "wrong" },
    [...Object.entries(refresh), ["refresh_token", "duplicate"]],
  ])
    assert.equal((await worker.fetch(post(form), env)).status, 400);
  const limited = await worker.fetch(post(refresh), {
    ...env,
    AUTH_LIMIT: { limit: async () => ({ success: false }) },
  });
  assert.equal(limited.status, 429);
  assert.equal(upstream.mock.callCount(), 0);
});

test("an upstream redirect ends the exchange at the issuer", async (t) => {
  const upstream = t.mock.method(globalThis, "fetch", async (_url, options) => {
    assert.equal(options.redirect, "manual");
    return Response.redirect("https://elsewhere.example/", 307);
  });
  const result = await worker.fetch(post(exchange), env);
  assert.equal(result.status, 503);
  assert.equal(result.headers.get("location"), null);
  assert.equal(upstream.mock.callCount(), 1);
});

test("checks granted scopes and returns only safe errors", async (t) => {
  const upstream = t.mock.method(globalThis, "fetch");
  for (const [body, status, expected] of [
    [{ ...pair, scope: pair.scope + " channel:write" }, 200, "invalid_scope"],
    [{ ...pair, scope: "user:read" }, 200, "invalid_scope"],
    [{ error: "invalid_grant", detail: "private" }, 400, "invalid_grant"],
  ]) {
    upstream.mock.mockImplementation(async () => Response.json(body, { status }));
    const result = await worker.fetch(post(exchange), env);
    assert.deepEqual(await result.json(), { error: expected });
  }
});

test("a refresh without a scope checks the actual viewer grant at Kick", async (t) => {
  t.mock.method(globalThis, "fetch", async (url, options) => {
    if (url.endsWith("/introspect")) {
      assert.equal(options.headers.Authorization, "Bearer access");
      return Response.json({
        data: {
          active: true,
          client_id: env.KICK_CLIENT_ID,
          token_type: "user",
          scope: pair.scope,
        },
      });
    }
    return Response.json({ access_token: "access", refresh_token: "rotated", expires_in: 3600 });
  });
  assert.deepEqual(await (await worker.fetch(post(refresh), env)).json(), pair);
});
