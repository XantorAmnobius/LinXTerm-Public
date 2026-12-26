# LinXTerm's artwork

These are original drawings, made for LinXTerm and under its MIT licence. No images, icon packs or fonts of others are
used. They ship inside the program, so the system's icon theme does not change them.

- **Symbols** are drawn on a grid of 24 units with rounded strokes. Cyan and blue stand for navigation and documents,
  green for connecting, gold for keys and bookmarks, orange for editing, red for deleting, and violet for text and the
  keyboard.
- **`light/`** has the symbols in darker colours for the light look. `scripts/make-light-icons.py` makes them: run it
  again after changing a symbol.
- **`file-*`** are the icons of file types. `scripts/make-file-icons.py` draws them, and
  `crates/core/src/file_icons.json` says which file gets which.
- **The database icons** are plain cylinders with a letter or mark of our own, not the vendors' logos.
- **The application's mark** is there as SVG, PNG, a Windows ICO and a Mac ICNS, all of the same drawing.
  `scripts/make-mac-icon.sh` makes the last one from `linxterm-mac.svg`.
