import { createReadStream, cpSync, existsSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import type { IncomingMessage, ServerResponse } from "node:http";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

const PDFJS_ASSET_DIRS = ["cmaps", "standard_fonts", "wasm", "iccs"] as const;

function pdfjsLocalAssets(): Plugin {
  const require = createRequire(import.meta.url);
  const pdfjsRoot = path.dirname(require.resolve("pdfjs-dist/package.json"));

  function serve(
    urlPath: string,
    res: ServerResponse,
    next: () => void,
  ) {
    const relative = decodeURIComponent(urlPath.replace(/^\/pdfjs\/?/, ""));
    const top = relative.split("/")[0] ?? "";
    if (!PDFJS_ASSET_DIRS.includes(top as (typeof PDFJS_ASSET_DIRS)[number])) {
      next();
      return;
    }
    const filePath = path.normalize(path.join(pdfjsRoot, relative));
    if (!filePath.startsWith(pdfjsRoot) || !existsSync(filePath) || !statSync(filePath).isFile()) {
      res.statusCode = 404;
      res.end();
      return;
    }
    res.setHeader("Cache-Control", "no-store");
    createReadStream(filePath).pipe(res);
  }

  function attach(middlewares: {
    use: (
      handler: (req: IncomingMessage, res: ServerResponse, next: () => void) => void,
    ) => void;
  }) {
    middlewares.use((req, res, next) => {
      if (req.url?.startsWith("/pdfjs/")) {
        serve(req.url.split("?")[0] ?? "", res, next);
        return;
      }
      next();
    });
  }

  return {
    name: "billbridge-pdfjs-local-assets",
    configureServer(server) {
      attach(server.middlewares);
    },
    configurePreviewServer(server) {
      attach(server.middlewares);
    },
    closeBundle() {
      for (const dir of PDFJS_ASSET_DIRS) {
        cpSync(path.join(pdfjsRoot, dir), path.join("dist", "pdfjs", dir), {
          recursive: true,
        });
      }
    },
  };
}

export default defineConfig({
  plugins: [react(), pdfjsLocalAssets()],
  server: {
    host: "127.0.0.1",
    port: 5173,
    strictPort: true,
    proxy: {
      "/api/v1": {
        target: "http://127.0.0.1:38421",
        changeOrigin: false,
      },
    },
  },
  preview: {
    host: "127.0.0.1",
    port: 4173,
    strictPort: true,
  },
});
