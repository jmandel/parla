// Development server with hot reload: `bun dev`.
import { join, normalize } from "node:path";
import index from "./index.html";

const server = Bun.serve({
  port: Number(process.env.PORT ?? 3000),
  development: true,
  routes: { "/": index },
  async fetch(request) {
    const path = normalize(new URL(request.url).pathname);
    const file = Bun.file(join(import.meta.dir, path));
    return path.startsWith("/samples/") && (await file.exists()) ? new Response(file) : new Response("Not found", { status: 404 });
  },
});
console.log(server.url.href);
