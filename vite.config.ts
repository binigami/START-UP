import { readFileSync, existsSync } from "node:fs";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

const __dirname = dirname(fileURLToPath(import.meta.url));
const config = JSON.parse(
  readFileSync(resolve(__dirname, "src-tauri/tauri.conf.json"), "utf8"),
);
const { csp, devCsp } = config.app.security;
const preamblePath = "/__settings-refresh.js";
const preamble = react.preambleCode.replace("__BASE__", "/").trim();

// The static notch must not acquire React, Vite's HMR client, or a new index.
// Serve the plugin's own Fast Refresh preamble as a local module, not inline JS.
function separateEntries(): Plugin {
  return {
    name: "separate-notch-and-settings",
    buildStart() {
      for (const name of ["settings.html", "settings.css", "settings.js"]) {
        if (existsSync(resolve(__dirname, "public", name))) {
          this.error(
            "Remove obsolete public/" + name + " as described in RUN_STEPS.md.",
          );
        }
      }
    },
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const path = (req.url ?? "").split("?")[0];
        if (path === "/" || path === "/index.html") {
          res.setHeader("Content-Type", "text/html; charset=utf-8");
          res.setHeader("Content-Security-Policy", devCsp);
          res.end(readFileSync(resolve(__dirname, "public/index.html")));
        } else if (path === preamblePath) {
          res.setHeader("Content-Type", "text/javascript; charset=utf-8");
          res.end(preamble);
        } else next();
      });
    },
    transformIndexHtml: {
      order: "post",
      handler(html, ctx) {
        if (!ctx.server) return html;
        return html.replace(
          /<script type="module">([\s\S]*?)<\/script>/g,
          (tag, body: string) =>
            body.trim() === preamble
              ? `<script type="module" src="${preamblePath}"></script>`
              : tag,
        );
      },
    },
  };
}

export default defineConfig({
  plugins: [react(), separateEntries()],
  base: "./",
  publicDir: "public",
  build: {
    outDir: "dist",
    emptyOutDir: true,
    assetsInlineLimit: 0,
    rollupOptions: { input: { settings: resolve(__dirname, "settings.html") } },
  },
  server: {
    port: 1420,
    strictPort: true,
    headers: { "Content-Security-Policy": devCsp },
  },
  preview: { headers: { "Content-Security-Policy": csp } },
});
