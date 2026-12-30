// In dev, Vite proxies /api/* to the backend.
// In production, the frontend is served from the backend, so we hit the same origin.
const BASE = import.meta.env.DEV ? "/api" : "";

/** Where a character's picture is, by the name of its file. */
export const iconUrl = (file: string) => `${BASE}/static/icons/${file}`;

/** Tell the server something. Resolves even if it doesn't arrive. */
export async function apiTell(path: string, body: unknown): Promise<void> {
  const headers = { "Content-Type": "application/json" };
  const init = { method: "POST", headers, body: JSON.stringify(body) };
  await fetch(`${BASE}${path}`, init).catch(() => {});
}

export async function apiFetch<T>(path: string): Promise<T> {
  const res = await fetch(`${BASE}${path}`);
  if (!res.ok) throw new Error(`API error: ${res.status}`);
  return res.json() as Promise<T>;
}
