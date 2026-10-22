# Asset register

Every non-code file of the product (fonts, images, icons, data files) under `crates/`, `apps/`,
`packages/` and `xtask/` is listed here; `cargo xtask assets` fails on an unlisted asset, on an
entry whose file no longer exists, and on an origin other than `original`, `OFL`, `CC0` or
`permissive`. Source code, configuration, documentation and test fixtures need no entry.

Assets defined in code need no row: the icon set v1 (`packages/ui-kit/src/icons/`, 133 original glyphs on a 24×24 grid) and the BidCad mark/wordmark (`packages/ui-kit/src/brand/BidCadLogo.tsx`).

| path | kind | origin | author or source | licence | date added | notes |
|---|---|---|---|---|---|---|
| `apps/web/public/brand/favicon.svg` | logo (svg) | original | BidCad | BidCad Proprietary | 2026-10-22 | App mark on an accent tile; same geometry as BidCadLogo. |
| `apps/web/public/brand/icon-fullbleed.svg` | logo (svg) | original | BidCad | BidCad Proprietary | 2026-10-22 | Square full-bleed variant of the mark; source for the Apple touch and maskable PNGs. |
| `apps/web/public/brand/favicon-32.png` | icon (png) | original | BidCad | BidCad Proprietary | 2026-10-22 | 32x32 raster of favicon.svg. |
| `apps/web/public/brand/apple-touch-icon.png` | icon (png) | original | BidCad | BidCad Proprietary | 2026-10-22 | 180x180 raster of icon-fullbleed.svg. |
| `apps/web/public/brand/icon-192.png` | icon (png) | original | BidCad | BidCad Proprietary | 2026-10-22 | 192x192 raster of favicon.svg, for the web manifest. |
| `apps/web/public/brand/icon-512.png` | icon (png) | original | BidCad | BidCad Proprietary | 2026-10-22 | 512x512 raster of favicon.svg, for the web manifest. |
| `apps/web/public/brand/icon-maskable-512.png` | icon (png) | original | BidCad | BidCad Proprietary | 2026-10-22 | 512x512 raster of icon-fullbleed.svg, maskable purpose. |
| `apps/web/public/brand/manifest.webmanifest` | manifest (json) | original | BidCad | BidCad Proprietary | 2026-10-22 | Web app manifest referencing the icons above. |
