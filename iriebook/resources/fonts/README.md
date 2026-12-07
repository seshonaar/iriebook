# Cover fonts

`Cinzel` and `Playfair Display SC` are installed into the user's font folder by
`scripts/install-arch-deps.sh` or `scripts/install-macos-deps.sh`. They are not
compiled into IrieBook and are not embedded in the `.designcraft` starter; the
template refers to them by family name and DesignCraft resolves them as
installed fonts. Without them, DesignCraft substitutes another serif.

On other systems:

```bash
install -Dm644 iriebook/resources/fonts/*.ttf ~/.local/share/fonts/iriebook/
fc-cache -f
```

The AppImage build does not yet install these fonts; until packaging does, an
AppImage user must copy the `*.ttf` files to the user font folder.

Licenses travel with the files: `OFL-Cinzel.txt` and
`OFL-PlayfairDisplaySC.txt`.

`LiberationSans-Regular.ttf` is compiled into the ISBN barcode renderer and is
not installed as a system font. Its licence is `OFL-Liberation.txt`.
