// Tiny static server for the production bundle (apps/web/dist) behind the strict Content-Security-Policy
// of an embedding host. Used by specs/csp.spec.ts; no dependencies (Node strips the types itself).
//
//   BIDCAD_CSP_PORT   port to listen on (default 47313), always bound to 127.0.0.1
import { createReadStream, statSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, extname, join, normalize, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { CSP } from "./csp.ts";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..", "apps", "web", "dist");
const PORT = Number(process.env.BIDCAD_CSP_PORT ?? 47313);

const TYPES: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".webmanifest": "application/manifest+json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".wasm": "application/wasm",
  ".map": "application/json; charset=utf-8",
};

const HEADERS = {
  "Content-Security-Policy": CSP,
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
  "Cross-Origin-Resource-Policy": "same-origin",
  "X-Content-Type-Options": "nosniff",
  "Cache-Control": "no-store",
};

/** The file for a URL path inside ROOT, `index.html` for page routes, or `null` (outside ROOT, missing). */
function locate(pathname: string): string | null {
  let decoded: string;
  try {
    decoded = decodeURIComponent(pathname);
  } catch {
    return null;
  }
  const candidate = normalize(join(ROOT, decoded));
  if (candidate !== ROOT && !candidate.startsWith(ROOT + sep)) return null;
  try {
    if (statSync(candidate).isFile()) return candidate;
  } catch {
    // Not a file: page routes fall back to the app shell below.
  }
  return extname(decoded) === "" ? join(ROOT, "index.html") : null;
}

const server = createServer((request, response) => {
  const { pathname } = new URL(request.url ?? "/", "http://127.0.0.1");
  if (pathname === "/healthz") {
    response.writeHead(200, { ...HEADERS, "Content-Type": "text/plain" }).end("ok");
    return;
  }
  const file = request.method === "GET" || request.method === "HEAD" ? locate(pathname) : null;
  if (file === null) {
    response.writeHead(404, { ...HEADERS, "Content-Type": "text/plain" }).end("not found");
    return;
  }
  response.writeHead(200, { ...HEADERS, "Content-Type": TYPES[extname(file)] ?? "application/octet-stream" });
  if (request.method === "HEAD") response.end();
  else createReadStream(file).pipe(response);
});

server.listen(PORT, "127.0.0.1");

for (const signal of ["SIGTERM", "SIGINT"] as const) {
  process.on(signal, () => server.close(() => process.exit(0)));
}
