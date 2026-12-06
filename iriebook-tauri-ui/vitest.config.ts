import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
import path from "path";

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      "@": path.resolve(__dirname, "./src"),
    },
  },
  test: {
    environment: "jsdom",
    css: true,
    globals: true,
    setupFiles: ["./src/test/setup.ts"],
    testTimeout: 10000,
    // Run each test file in isolation to avoid cross-contamination
    isolate: true,
    fileParallelism: false,
  },
});
