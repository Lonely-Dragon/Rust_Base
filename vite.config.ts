import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri 前端构建配置
// clearScreen: false —— 保留 Rust 编译器报错输出
// envPrefix 允许读取 TAURI_ENV_* 环境变量
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    target: "chrome105",
    minify: "esbuild",
    sourcemap: false,
  },
});
