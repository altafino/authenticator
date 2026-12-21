import { execSync } from "node:child_process";
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Short commit hash and its date (YYYY-MM-DD) for the About dialog; "unknown" outside a git checkout (e.g. tarball builds).
function git(args: string): string {
  try {
    return execSync(`git ${args}`, { stdio: ["ignore", "pipe", "ignore"] }).toString().trim();
  } catch {
    return "unknown";
  }
}

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  // ../assets holds the app icon shown in About.
  server: { port: 5173, strictPort: true, fs: { allow: [".", "../assets"] } },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
  define: {
    __GIT_COMMIT__: JSON.stringify(git("rev-parse --short HEAD")),
    __GIT_DATE__: JSON.stringify(git("log -1 --format=%cs")),
  },
});
