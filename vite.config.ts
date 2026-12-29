import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// La interfaz se sirve desde el propio servidor Rust en producción.
// En desarrollo, Vite hace proxy de /api hacia el servidor local.
export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    strictPort: true,
    proxy: {
      '/api': {
        target: 'http://127.0.0.1:47821',
        changeOrigin: false,
      },
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: false,
    target: 'es2020',
  },
});
