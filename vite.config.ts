import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [react()],
  // Web Serial needs a secure context; localhost qualifies. Relative base keeps a static build portable.
  base: './',
  // `npm run tauri dev` loads the dev server from this fixed port and prints Rust errors to the same terminal.
  clearScreen: false,
  server: { port: 5173, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
  test: { environment: 'node', include: ['tests/**/*.test.ts'] },
});
