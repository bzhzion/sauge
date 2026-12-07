import { defineConfig } from 'vite';

// Port fixe et `strictPort` : Tauri pointe `devUrl` sur cette adresse exacte. Si Vite se
// rabattait sur un autre port, la fenetre s'ouvrirait sur une page blanche sans dire pourquoi.
// 5184 et non 5183 : Oyant desktop occupe deja 5183 sur les memes postes.
export default defineConfig({
  clearScreen: false,
  server: { port: 5184, strictPort: true },
  build: { target: 'es2022', emptyOutDir: true },
});
