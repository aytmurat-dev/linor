import { realpathSync } from "node:fs";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  // Tailwind loses the fonts when the drive is written as `d:`, as in a terminal of VS Code.
  root: realpathSync.native("."),
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: { port: 5181, strictPort: true },
  // The content policy lets no `data:` fonts in.
  build: { target: "chrome120", assetsInlineLimit: 0 },
  test: { environment: "jsdom", setupFiles: ["@linor/ui-kit/test-setup"] },
});
