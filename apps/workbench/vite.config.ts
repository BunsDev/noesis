import { defineConfig } from "vite";
export default defineConfig({
  build: {
    modulePreload: false,
    cssCodeSplit: false,
    rollupOptions: { output: { entryFileNames: "app.js", assetFileNames: "style.css" } },
  },
});
