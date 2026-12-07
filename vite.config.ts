import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [react()],
  // Web Serial needs a secure context; localhost qualifies. Relative base keeps a static build portable.
  base: './',
  test: { environment: 'node', include: ['tests/**/*.test.ts'] },
});
