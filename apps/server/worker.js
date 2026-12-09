const issuer = "https://id.kick.com/oauth/token";
const callback = "http://localhost:3001/kick/callback";
const maxBytes = 8192;
const scopes = ["chat:write", "user:read"];

function reply(body, status = 200) {
  return Response.json(body, { status, headers: { "Cache-Control": "no-store" } });
}

async function readForm(request) {
  if (!request.body || Number(request.headers.get("Content-Length")) > maxBytes) return null;
  const reader = request.body.getReader();
  const bytes = new Uint8Array(maxBytes);
  let length = 0;
  while (true) {
    const { done, value } = await reader.read();
    if (done) return new URLSearchParams(new TextDecoder().decode(bytes.subarray(0, length)));
    if (length + value.length > maxBytes) {
      await reader.cancel();
      return null;
    }
    bytes.set(value, length);
    length += value.length;
  }
}

function validForm(form, clientId) {
  if (!form || form.get("client_id") !== clientId) return false;
  const fields = ["client_id", "grant_type"];
  switch (form.get("grant_type")) {
    case "authorization_code":
      fields.push("code", "code_verifier", "redirect_uri");
      if (
        form.get("redirect_uri") !== callback ||
        !/^[A-Za-z0-9._~-]{43,128}$/.test(form.get("code_verifier") ?? "")
      )
        return false;
      break;
    case "refresh_token":
      fields.push("refresh_token");
      break;
    default:
      return false;
  }
  return (
    Array.from(form.keys()).length === fields.length && fields.every((key) => form.get(key)?.trim())
  );
}

function exactScopes(scope) {
  return (
    typeof scope === "string" && scope.trim().split(/\s+/).sort().join(" ") === scopes.join(" ")
  );
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (url.pathname !== "/token" || url.search) return reply({ error: "invalid_request" }, 404);
    if (request.method !== "POST") return reply({ error: "invalid_request" }, 405);
    if (
      request.headers.has("Origin") ||
      request.headers.get("Content-Type")?.split(";")[0] !== "application/x-www-form-urlencoded"
    ) {
      return reply({ error: "invalid_request" }, 415);
    }
    const unavailable = () => reply({ error: "temporarily_unavailable" }, 503);
    if (!env.KICK_CLIENT_SECRET || !env.KICK_CLIENT_ID) return unavailable();
    try {
      const { success } = await env.AUTH_LIMIT.limit({
        key: request.headers.get("CF-Connecting-IP") || "unknown",
      });
      if (!success) return reply({ error: "temporarily_unavailable" }, 429);
      const form = await readForm(request);
      if (!validForm(form, env.KICK_CLIENT_ID)) return reply({ error: "invalid_request" }, 400);
      form.set("client_secret", env.KICK_CLIENT_SECRET);
      const options = { method: "POST", redirect: "manual", signal: AbortSignal.timeout(8000) };
      const result = await fetch(issuer, { ...options, body: form });
      if (result.status >= 300 && result.status < 400) return unavailable();
      if (!result.ok) {
        const error = (await result.json().catch(() => null))?.error;
        const allowed = [
          "invalid_client",
          "invalid_grant",
          "access_denied",
          "invalid_scope",
          "invalid_request",
        ];
        return reply({ error: allowed.includes(error) ? error : "kick_error" }, result.status);
      }
      const { access_token, refresh_token, scope, expires_in } = await result.json();
      if (
        typeof access_token !== "string" ||
        !access_token ||
        !Number.isSafeInteger(expires_in) ||
        expires_in <= 0 ||
        (refresh_token != null && typeof refresh_token !== "string") ||
        (form.get("grant_type") === "authorization_code" && !refresh_token)
      )
        return unavailable();
      let granted = scope;
      if (granted == null) {
        const check = await fetch(issuer + "/introspect", {
          ...options,
          headers: { Authorization: "Bearer " + access_token },
        });
        if (!check.ok) return unavailable();
        const { data } = await check.json();
        if (
          data?.active !== true ||
          data.client_id !== env.KICK_CLIENT_ID ||
          data.token_type !== "user"
        ) {
          return reply({ error: "invalid_grant" }, 403);
        }
        granted = data.scope;
      }
      if (!exactScopes(granted)) return reply({ error: "invalid_scope" }, 403);
      return reply({ access_token, refresh_token, expires_in, scope: granted });
    } catch {
      return unavailable();
    }
  },
};
