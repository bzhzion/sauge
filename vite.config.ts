import { defineConfig } from 'vite';

// Port fixe et `strictPort` : Tauri pointe `devUrl` sur cette adresse exacte. Si Vite se
// rabattait sur un autre port, la fenetre s'ouvrirait sur une page blanche sans dire pourquoi.
// 5184 et non 5183 : Oyant desktop occupe deja 5183 sur les memes postes.
export default defineConfig({
  clearScreen: false,
  // Vite ne surveille pas src-tauri : sous Windows, il y bute sur des executables verrouilles
  // par la compilation (EBUSY) et tue `tauri dev`. Cargo surveille deja ce dossier.
  server: { port: 5184, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
  build: { target: 'es2022', emptyOutDir: true },
});
