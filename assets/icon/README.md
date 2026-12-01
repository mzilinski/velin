# About Icons

These SVG icons are sourced from Iconify and stored locally so the app can embed
them through the GPUI asset source at build time.

| Local file | Iconify icon | Icon set | License |
| --- | --- | --- | --- |
| `workspace/folder.svg` | [`material-symbols:folder`](https://icon-sets.iconify.design/material-symbols/folder/) | Material Symbols | Apache-2.0 |
| `workspace/markdown.svg` | [`mdi:language-markdown`](https://icon-sets.iconify.design/mdi/language-markdown/) | Material Design Icons | Apache-2.0 |
| `titlebar/chrome-close.svg` | [`codicon:chrome-close`](https://icon-sets.iconify.design/codicon/chrome-close/) | Codicons by Microsoft Corporation | CC BY 4.0 |
| `titlebar/chrome-minimize.svg` | [`codicon:chrome-minimize`](https://icon-sets.iconify.design/codicon/chrome-minimize/) | Codicons by Microsoft Corporation | CC BY 4.0 |
| `titlebar/chrome-maximize.svg` | [`codicon:chrome-maximize`](https://icon-sets.iconify.design/codicon/chrome-maximize/) | Codicons by Microsoft Corporation | CC BY 4.0 |
| `titlebar/chrome-restore.svg` | [`codicon:chrome-restore`](https://icon-sets.iconify.design/codicon/chrome-restore/) | Codicons by Microsoft Corporation | CC BY 4.0 |

The exported SVGs keep `fill="currentColor"` so the app can color icons with the
active Velin theme.

## App icon and banner

The Velin icon and banner were drawn for Velin; their sources are
`source/velin-icon.svg` and `source/velin-banner.svg`.

The name comes from Old French *velin* (French *vélin*, English *vellum*):
fine parchment made from calfskin, the finest writing material of medieval
books. The icon shows such a leaf, with ruled lines and a turned-up corner, on
a ground of iron-gall ink, and a rubricated initial "V" written with a broad
nib (heavy downstroke, hairline upstroke). The banner sets the name in
Palatino, Hermann Zapf's typeface after Renaissance calligraphy.

Regenerate the raster files after editing the sources (macOS, needs
`rsvg-convert`, ImageMagick and `iconutil`):

```sh
cd assets/icon
for n in 16 32 48 64 128 256 512; do rsvg-convert -w $n source/velin-icon.svg -o velin-icon-$n.png; done
rsvg-convert -w 1024 source/velin-icon.svg -o velin-icon.png
rsvg-convert -w 24 source/velin-icon.svg -o /tmp/velin-24.png
magick velin-icon-16.png /tmp/velin-24.png velin-icon-32.png velin-icon-48.png velin-icon-64.png velin-icon-128.png velin-icon-256.png velin.ico
mkdir -p /tmp/velin.iconset
for n in 16 32 128 256 512; do
  rsvg-convert -w $n source/velin-icon.svg -o /tmp/velin.iconset/icon_${n}x${n}.png
  rsvg-convert -w $((n * 2)) source/velin-icon.svg -o /tmp/velin.iconset/icon_${n}x${n}@2x.png
done
iconutil -c icns /tmp/velin.iconset -o ../../resources/macos/velin.icns
cp velin-icon-256.png ../../resources/linux/icons/hicolor/256x256/apps/eu.zilinski.Velin.png
cp velin-icon-512.png ../../resources/linux/icons/hicolor/512x512/apps/eu.zilinski.Velin.png
# Banner: icon at 280 px composited onto the rendered banner at (70, 40).
rsvg-convert -w 1450 source/velin-banner.svg -o /tmp/velin-banner-bg.png
rsvg-convert -w 280 source/velin-icon.svg -o /tmp/velin-280.png
magick /tmp/velin-banner-bg.png /tmp/velin-280.png -geometry +70+40 -composite velin-banner.png
```
