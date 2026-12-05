// @ts-check
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'astro/config';
import react from '@astrojs/react';

// SITE and BASE let CI build for opencult.github.io/opencult until opencult.org points at Pages.
export default defineConfig({
  site: process.env.SITE ?? 'https://opencult.org',
  base: process.env.BASE ?? '/',
  integrations: [react()],
  vite: {
    plugins: [tailwindcss()],
    // the brand files and the charter live one level up, in the main repo
    server: { fs: { allow: ['..'] } },
  },
});
