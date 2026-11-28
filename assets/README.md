# App icon

`icon.svg` is the source of the app icon (the "stripe G": seven diff lines
forming a G, on Apple's 1024px icon grid). To regenerate every platform's
icons after editing it:

```sh
# 1. Render to a 1024px PNG with any SVG renderer, e.g.:
#    rsvg-convert -w 1024 -h 1024 assets/icon.svg -o /tmp/icon.png
#    or: node -e 'require("sharp")("assets/icon.svg",{density:144}).resize(1024).png().toFile("/tmp/icon.png")'
# 2. Generate the platform icons:
npm run tauri icon -- /tmp/icon.png -o src-tauri/icons
rm -rf src-tauri/icons/android src-tauri/icons/ios   # desktop only
```
