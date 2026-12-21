# App icon source

`icon.svg` is the master. To regenerate every platform icon:

```bash
python -c "import cairosvg; cairosvg.svg2png(url='src-tauri/icons-src/icon.svg', write_to='src-tauri/app-icon.png', output_width=1024, output_height=1024)"
npx tauri icon src-tauri/app-icon.png -o src-tauri/icons
rm -rf src-tauri/icons/android src-tauri/icons/ios   # desktop only
```
