import {defineConfig} from 'vite';

// Libraries change less often than the app, so they get their own long-cached files.
// The QR scanner library is loaded on demand by the guest page and is split automatically.
export default defineConfig({
  build: {
    rollupOptions: {
      output: {
        manualChunks: {react: ['react', 'react-dom'], qrcode: ['qrcode']},
      },
    },
  },
});
