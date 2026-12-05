# opencult.org

The OpenCult website: Astro, React islands and shadcn/ui, styled with the one-bit brand in `../brand`.

The catalog is read at build time from the registry's published index (`REGISTRY_URL`, default https://opencult.github.io/registry/index.json), so a rebuild picks up new listings.

```sh
npm install
npm run dev      # copies the icons from ../brand, then starts the dev server
npm run build    # static site in dist/
```

`SITE` and `BASE` override the canonical URL and base path. They default to https://opencult.org and `/`; the repo variables of the same names set them in CI.
