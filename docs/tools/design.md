# Design and color

41 tools.

- [`app-icon-generator`](#app-icon-generator): Make every iOS (AppIcon.appiconset with Contents.json) and Android launcher icon size from one image
- [`background-generator`](#background-generator): Make layered waves, peaks, blobs or ring backgrounds from a palette
- [`border-radius`](#border-radius): Generate a CSS border-radius with per-corner values and the shortest shorthand
- [`clamp-generator`](#clamp-generator): Fluid CSS clamp() that scales a size between two viewport widths, with sizes at common screens
- [`code-to-image`](#code-to-image): Turn source code into a shareable image with a window frame, syntax colors and the bundled mono font
- [`color-blindness-simulator`](#color-blindness-simulator): Show how an image looks with protanopia, deuteranopia, tritanopia or achromatopsia (Machado 2009 model)
- [`color-extractor`](#color-extractor): Find the dominant colors of an image with k-means, as hex codes with shares, and optionally a swatch PNG
- [`color-tools`](#color-tools): Convert any CSS color to hex, rgb, hsl, hsv, hwb, cmyk, lab, lch, oklab and oklch, with the nearest named color
- [`contrast-checker`](#contrast-checker): WCAG 2 contrast ratio of two colors with AA and AAA results, and a passing color suggestion
- [`css-blob-generator`](#css-blob-generator): Generate an organic blob as an SVG path and as a CSS border-radius shape
- [`css-button-generator`](#css-button-generator): Generate a styled button: CSS with hover, active and focus states plus the HTML
- [`css-gradient`](#css-gradient): Build linear, radial or conic CSS gradients from a list of colors
- [`css-noise-generator`](#css-noise-generator): Generate a grain or noise texture as an inline SVG data URI for CSS backgrounds
- [`css-pattern-generator`](#css-pattern-generator): Generate pure-CSS background patterns: dots, grid, lines, stripes, checkerboard, zigzag
- [`css-shadow`](#css-shadow): Generate a CSS box-shadow, optionally as smooth stacked layers
- [`favicon-generator`](#favicon-generator): Turn an image or SVG into favicon.ico, PNG icons, an Apple touch icon and a web manifest
- [`font-inspector`](#font-inspector): Read a TTF, OTF or TTC font's names, metrics, glyph count, variable axes, OpenType features and script coverage, with an optional sample image
- [`font-pairing`](#font-pairing): Curated heading and body Google Font pairs with ready @import and CSS
- [`glassmorphism-generator`](#glassmorphism-generator): Generate frosted-glass CSS with backdrop blur, translucent fill and a light border
- [`golden-ratio`](#golden-ratio): Golden ratio (1.618) companions of a number: larger, smaller, split and a phi sequence
- [`gradient-image`](#gradient-image): Make a linear or radial gradient image from any colors, as PNG, JPG, WebP or SVG, with the matching CSS
- [`grid-calculator`](#grid-calculator): Column and gutter widths for a layout grid, every column span, and the CSS grid rule
- [`mesh-gradient-generator`](#mesh-gradient-generator): Make a soft mesh gradient of blurred color blobs, with optional film grain
- [`neo-brutalism-generator`](#neo-brutalism-generator): Generate neo-brutalist CSS: thick borders, hard offset shadows and a pressable hover
- [`neumorphism-generator`](#neumorphism-generator): Generate soft-UI (neumorphism) CSS with paired light and dark shadows
- [`noise-texture`](#noise-texture): Make film grain, cloud or turbulence noise textures (seamless) over a base color
- [`palette-generator`](#palette-generator): Build color harmonies, tints, shades or a 50 to 950 scale from one color, as hex and CSS variables
- [`pattern-generator`](#pattern-generator): Make seamless dot, grid, stripe, diagonal, checker, zigzag, cross, triangle, wave or ring patterns
- [`placeholder-image`](#placeholder-image): Make a placeholder image of any size with its dimensions or custom text, as PNG, JPG, WebP or SVG
- [`px-to-rem`](#px-to-rem): Convert between px, rem and em for one or many values
- [`random-color`](#random-color): Generate random colors from a secure random source
- [`screenshot-mockup`](#screenshot-mockup): Frame a screenshot in a browser window, macOS or Windows window, phone or laptop, on a backdrop with a shadow
- [`spacing-calculator`](#spacing-calculator): Spacing scale (linear, geometric or Tailwind-style) as px, rem and CSS variables
- [`sprite-sheet-generator`](#sprite-sheet-generator): Pack images into one PNG sprite sheet with matching CSS classes and a JSON frame map
- [`svg-inspector`](#svg-inspector): Report an SVG's size, viewBox, element counts, colors, fonts, embedded images and risky content
- [`svg-optimizer`](#svg-optimizer): Shrink SVG files: drop comments, metadata and editor junk, round numbers and collapse whitespace
- [`svg-to-png`](#svg-to-png): Render SVG files to PNG, JPG or WebP at any size, with the bundled fonts
- [`text-favicon`](#text-favicon): Make a favicon set from a letter, initials or an emoji on a colored shape
- [`text-shadow-generator`](#text-shadow-generator): Generate CSS text-shadow: custom, glow, neon, outline or 3D
- [`type-scale`](#type-scale): Modular type scale from a base size and ratio, as px, rem and CSS variables
- [`viewport-calculator`](#viewport-calculator): Convert a size between px, vw, vh, vmin, vmax and rem for a given viewport

## app-icon-generator

Make every iOS (AppIcon.appiconset with Contents.json) and Android launcher icon size from one image

```bash
kimoyo app-icon-generator <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Square app icon image or SVG, ideally 1024x1024 |
| `platform` | one of: all, ios, android | no | `all` | Which platforms to export |
| `background` | text, 1 to 40 characters | no |  | Fill behind the image; iOS icons are always opaque and default to white |
| `padding` | integer, 0 to 40 | no | `0` | Space around the image, in percent of the icon size |
| `output` | output path | no |  | Output folder |

Writes files.

Aliases: `ios-app-icon`, `android-app-icon`.

## background-generator

Make layered waves, peaks, blobs or ring backgrounds from a palette

```bash
kimoyo background-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `style` | one of: waves, peaks, blobs, rings | no | `waves` | Background style |
| `colors` | list of 2 to 8 strings | no | `[]` | Two to eight colors; the first is the backdrop |
| `layers` | integer, 1 to 12 | no | `4` | Number of layers or shapes |
| `width` | integer, 1 to 8000 | no | `1920` | Width in pixels |
| `height` | integer, 1 to 8000 | no | `1080` | Height in pixels |
| `seed` | integer, 0 to 4294967295 | no |  | Random seed for a repeatable result (default: random) |
| `format` | one of: png, jpg, webp, svg | no |  | Image format (defaults to the output extension, else png) |
| `output` | output path | no |  | Output image file |

Writes files.

Aliases: `wave-generator`, `blob-background`.

## border-radius

Generate a CSS border-radius with per-corner values and the shortest shorthand

```bash
kimoyo border-radius
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `radius` | number, 0 to 1000 | no | `12` | Radius for every corner not set separately |
| `top_left` | number, 0 to 1000 | no |  | Top-left radius |
| `top_right` | number, 0 to 1000 | no |  | Top-right radius |
| `bottom_right` | number, 0 to 1000 | no |  | Bottom-right radius |
| `bottom_left` | number, 0 to 1000 | no |  | Bottom-left radius |
| `unit` | one of: px, %, rem, em | no | `px` | CSS unit |

Aliases: `border-radius-generator`, `css-border-radius`.

## clamp-generator

Fluid CSS clamp() that scales a size between two viewport widths, with sizes at common screens

```bash
kimoyo clamp-generator --min-size 1 --max-size 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `min_size` | number, 0.01 to 2000 | yes |  | Size at the smallest viewport |
| `max_size` | number, 0.01 to 2000 | yes |  | Size at the largest viewport |
| `unit` | one of: px, rem | no | `px` | Unit of min\_size and max\_size |
| `min_viewport` | number, 100 to 10000 | no | `375` | Viewport width in px where scaling starts |
| `max_viewport` | number, 100 to 10000 | no | `1440` | Viewport width in px where scaling stops |
| `root` | number, 1 to 100 | no | `16` | Root font size in px that 1rem equals |
| `property` | text, 1 to 60 characters | no | `font-size` | CSS property to set |

Aliases: `responsive-font-calculator`, `css-clamp-generator`, `fluid-typography-calculator`.

## code-to-image

Turn source code into a shareable image with a window frame, syntax colors and the bundled mono font

```bash
kimoyo code-to-image "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `code` or `code_file` | text, 1 to 50000 characters | yes |  | Source code |
| `language` | one of: auto, plain, rust, javascript, typescript, python, go, c, cpp, java, kotlin, swift, ruby, php, shell, sql, json, yaml, toml, html, css | no | `auto` | Language for syntax colors |
| `theme` | one of: dark, light | no | `dark` | Editor theme |
| `title` | text, 1 to 80 characters | no |  | Window title, such as a file name |
| `line_numbers` | boolean | no | `false` | Show line numbers |
| `no_window` | boolean | no | `false` | Leave out the window frame and title bar |
| `background` | text, 1 to 40 characters | no | `#6366f1` | Backdrop color (transparent allowed) |
| `background2` | text, 1 to 40 characters | no | `#ec4899` | Second backdrop color for a gradient |
| `padding` | integer, 0 to 256 | no | `56` | Backdrop padding in pixels |
| `font_size` | integer, 8 to 48 | no | `15` | Font size in pixels |
| `wrap` | integer, 20 to 400 | no | `100` | Wrap lines longer than this many characters |
| `scale` | integer, 1 to 4 | no | `2` | Pixel density of PNG, JPG and WebP output |
| `format` | one of: png, jpg, webp, svg | no |  | Image format (defaults to the output extension, else png) |
| `output` | output path | no |  | Output image file |

Writes files.

Aliases: `code-screenshot`, `carbon-image`.

## color-blindness-simulator

Show how an image looks with protanopia, deuteranopia, tritanopia or achromatopsia (Machado 2009 model)

```bash
kimoyo color-blindness-simulator <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 100 paths to existing files | yes |  | Images to simulate |
| `type` | one of: all, protanopia, deuteranopia, tritanopia, achromatopsia | no | `all` | Vision deficiency, or all four |
| `severity` | number, 0 to 1 | no | `1` | Strength of the deficiency, 0 none to 1 full |
| `format` | one of: png, jpg, webp | no |  | Image format (default: same as the input when possible, else png) |
| `output` | output path | no |  | Output file, or a folder when several images are written |

Writes files.

Aliases: `image-color-blindness`, `colorblind-simulator`.

## color-extractor

Find the dominant colors of an image with k-means, as hex codes with shares, and optionally a swatch PNG

```bash
kimoyo color-extractor <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image to sample |
| `count` | integer, 1 to 16 | no | `6` | How many colors to find |
| `swatch` | boolean | no | `false` | Also write a swatch image |
| `output` | output path | no |  | Swatch image file (implies swatch) |

Writes files.

Aliases: `image-palette`, `palette-from-image`.

## color-tools

Convert any CSS color to hex, rgb, hsl, hsv, hwb, cmyk, lab, lch, oklab and oklch, with the nearest named color

```bash
kimoyo color-tools "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `color` | text, 1 to 200 characters | yes |  | Any CSS color: #hex, rgb(), hsl(), hwb(), lab(), lch(), oklab(), oklch(), a named color, or cmyk(c, m, y, k) |

Aliases: `color-converter`, `hex-to-rgb`, `rgb-to-hex`, `hex-to-hsl`, `hsl-to-hex`, `rgb-to-hsl`, `hex-to-cmyk`, `cmyk-to-hex`, `hex-to-oklch`, `color-name-finder`, `color-picker`.

## contrast-checker

WCAG 2 contrast ratio of two colors with AA and AAA results, and a passing color suggestion

```bash
kimoyo contrast-checker "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `foreground` | text, 1 to 200 characters | yes |  | Text color, any CSS color |
| `background` | text, 1 to 200 characters | no | `#ffffff` | Background color, any CSS color |
| `target` | one of: aa, aa-large, aaa, aaa-large | no | `aa` | Level the suggested color must reach |

Aliases: `color-contrast-checker`, `wcag-contrast-checker`, `accessible-color`.

## css-blob-generator

Generate an organic blob as an SVG path and as a CSS border-radius shape

```bash
kimoyo css-blob-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `points` | integer, 3 to 12 | no | `6` | Number of lobes |
| `randomness` | integer, 0 to 100 | no | `40` | How irregular the blob is, in percent |
| `size` | integer, 50 to 2000 | no | `400` | Width and height in px |
| `color` | text, 1 to 200 characters | no | `#3b82f6` | Fill color |
| `seed` | integer, 0 to 4294967295 | no |  | Seed for a repeatable shape (random when omitted) |

Aliases: `blob-generator`, `svg-blob-generator`.

## css-button-generator

Generate a styled button: CSS with hover, active and focus states plus the HTML

```bash
kimoyo css-button-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `label` | text, 1 to 60 characters | no | `Click me` | Button text |
| `background` | text, 1 to 200 characters | no | `#3b82f6` | Main button color |
| `text_color` | text, 1 to 200 characters | no |  | Text color (default: black or white, whichever reads better) |
| `variant` | one of: solid, outline, soft, gradient | no | `solid` | Button style |
| `padding_x` | integer, 0 to 100 | no | `24` | Horizontal padding in px |
| `padding_y` | integer, 0 to 60 | no | `12` | Vertical padding in px |
| `radius` | integer, 0 to 100 | no | `8` | Corner radius in px |
| `font_size` | integer, 8 to 72 | no | `16` | Font size in px |
| `font_weight` | one of: 400, 500, 600, 700, 800 | no | `600` | Font weight |
| `shadow` | boolean | no | `false` | Add a soft drop shadow |
| `selector` | text, 1 to 100 characters | no | `.btn` | CSS selector for the rule |

Aliases: `button-generator`.

## css-gradient

Build linear, radial or conic CSS gradients from a list of colors

```bash
kimoyo css-gradient a b c
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `colors` | list of 2 to 10 strings | yes |  | Two to ten CSS colors, each optionally followed by stops, e.g. "#f00 20%" |
| `kind` | one of: linear, radial, conic | no | `linear` | Gradient type |
| `angle` | integer, 0 to 360 | no | `90` | Direction for linear, start angle for conic, in degrees |
| `shape` | one of: circle, ellipse | no | `circle` | Radial gradient shape |
| `position` | one of: center, top, bottom, left, right, top-left, top-right, bottom-left, bottom-right | no | `center` | Center for radial and conic gradients |
| `interpolation` | one of: srgb, oklab, oklch, hsl | no | `srgb` | Color space to blend in |
| `repeating` | boolean | no | `false` | Use the repeating-\* form of the gradient |

Aliases: `css-gradient-generator`, `linear-gradient`, `radial-gradient`, `conic-gradient`.

## css-noise-generator

Generate a grain or noise texture as an inline SVG data URI for CSS backgrounds

```bash
kimoyo css-noise-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `frequency` | number, 0.01 to 2 | no | `0.65` | Base frequency of the noise |
| `octaves` | integer, 1 to 8 | no | `3` | Detail levels |
| `opacity` | number, 0 to 1 | no | `0.35` | Noise opacity from 0 to 1 |
| `size` | integer, 32 to 1024 | no | `200` | Tile size in px |
| `kind` | one of: fractal, turbulence | no | `fractal` | Noise type |
| `seed` | integer, 0 to 100000 | no | `0` | Noise seed |
| `colored` | boolean | no | `false` | Keep colored noise instead of grayscale grain |
| `background` | text, 1 to 200 characters | no |  | Optional base color under the noise |

Aliases: `grain-generator`.

## css-pattern-generator

Generate pure-CSS background patterns: dots, grid, lines, stripes, checkerboard, zigzag

```bash
kimoyo css-pattern-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `pattern` | one of: dots, grid, horizontal-lines, vertical-lines, diagonal-stripes, checkerboard, zigzag | no | `dots` | Pattern |
| `foreground` | text, 1 to 200 characters | no | `#3b82f6` | Pattern color |
| `background` | text, 1 to 200 characters | no | `#ffffff` | Background color |
| `size` | integer, 4 to 400 | no | `24` | Tile size in px |
| `thickness` | integer, 1 to 100 | no | `2` | Line width or dot radius in px |

Aliases: `background-pattern-generator`, `css-background-pattern`.

## css-shadow

Generate a CSS box-shadow, optionally as smooth stacked layers

```bash
kimoyo css-shadow
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `x` | integer, -200 to 200 | no | `0` | Horizontal offset in px |
| `y` | integer, -200 to 200 | no | `10` | Vertical offset in px |
| `blur` | integer, 0 to 300 | no | `25` | Blur radius in px |
| `spread` | integer, -100 to 100 | no | `-5` | Spread radius in px |
| `color` | text, 1 to 200 characters | no | `#000000` | Shadow color, any CSS color |
| `opacity` | number, 0 to 1 | no | `0.25` | Shadow opacity from 0 to 1 |
| `layers` | integer, 1 to 6 | no | `1` | Stacked layers for a smoother shadow |
| `inset` | boolean | no | `false` | Draw the shadow inside the box |

Aliases: `box-shadow-generator`, `css-box-shadow`, `shadow-generator`.

## favicon-generator

Turn an image or SVG into favicon.ico, PNG icons, an Apple touch icon and a web manifest

```bash
kimoyo favicon-generator <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Square-ish logo image or SVG |
| `background` | text, 1 to 40 characters | no |  | Fill behind the image (default transparent; the Apple icon uses white) |
| `padding` | integer, 0 to 40 | no | `0` | Space around the image, in percent of the icon size |
| `fit` | one of: contain, cover | no | `contain` | contain keeps the whole image; cover fills the square and crops |
| `name` | text, 1 to 60 characters | no | `My site` | App name for the web manifest |
| `theme_color` | text, 1 to 40 characters | no | `#ffffff` | Theme color for the web manifest |
| `output` | output path | no |  | Output folder |

Writes files.

Aliases: `ico-generator`.

## font-inspector

Read a TTF, OTF or TTC font's names, metrics, glyph count, variable axes, OpenType features and script coverage, with an optional sample image

```bash
kimoyo font-inspector <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Font file (TTF, OTF, TTC or OTC) |
| `index` | integer, 0 to 255 | no | `0` | Face index inside a collection |
| `preview` | boolean | no | `false` | Also write a PNG specimen of the font |
| `sample` | text, 1 to 200 characters | no | `The quick brown fox jumps over the lazy dog` | Sample sentence for the specimen |
| `output` | output path | no |  | Specimen image file (implies preview) |

Writes files.

Aliases: `font-info`, `font-preview`.

## font-pairing

Curated heading and body Google Font pairs with ready @import and CSS

```bash
kimoyo font-pairing
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `mood` | one of: any, modern, classic, elegant, editorial, playful, technical, bold | no | `any` | Style of pairing |
| `font` | text, 1 to 60 characters | no |  | Only pairs that use this font, e.g. Inter |
| `count` | integer, 1 to 30 | no | `5` | How many pairs to show |
| `shuffle` | boolean | no | `false` | Pick pairs in random order |

Aliases: `font-pairing-generator`, `google-font-pairs`.

## glassmorphism-generator

Generate frosted-glass CSS with backdrop blur, translucent fill and a light border

```bash
kimoyo glassmorphism-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `color` | text, 1 to 200 characters | no | `#ffffff` | Glass tint, any CSS color |
| `opacity` | number, 0 to 1 | no | `0.2` | Fill opacity from 0 to 1 |
| `blur` | integer, 0 to 64 | no | `12` | Backdrop blur in px |
| `saturation` | integer, 100 to 300 | no | `180` | Backdrop saturation in percent |
| `radius` | integer, 0 to 200 | no | `16` | Corner radius in px |
| `border_opacity` | number, 0 to 1 | no | `0.3` | Border opacity from 0 to 1 |
| `selector` | text, 1 to 100 characters | no | `.glass` | CSS selector for the rule |

Aliases: `glassmorphism`.

## golden-ratio

Golden ratio (1.618) companions of a number: larger, smaller, split and a phi sequence

```bash
kimoyo golden-ratio 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `value` | number, 0.0001 to 1000000000000 | yes |  | Any positive size, e.g. a width or font size |

Aliases: `golden-ratio-calculator`.

## gradient-image

Make a linear or radial gradient image from any colors, as PNG, JPG, WebP or SVG, with the matching CSS

```bash
kimoyo gradient-image
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `colors` | list of 2 to 12 strings | no | `[]` | Two to twelve colors, evenly spaced |
| `kind` | one of: linear, radial | no | `linear` | Gradient shape |
| `angle` | integer, 0 to 360 | no | `135` | Direction in degrees, CSS style (0 points up, 90 right) |
| `width` | integer, 1 to 8000 | no | `1920` | Width in pixels |
| `height` | integer, 1 to 8000 | no | `1080` | Height in pixels |
| `format` | one of: png, jpg, webp, svg | no |  | Image format (defaults to the output extension, else png) |
| `output` | output path | no |  | Output image file |

Writes files.

Aliases: `gradient-generator`, `gradient-wallpaper`.

## grid-calculator

Column and gutter widths for a layout grid, every column span, and the CSS grid rule

```bash
kimoyo grid-calculator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `container` | number, 100 to 10000 | no | `1200` | Container width in px |
| `columns` | integer, 1 to 48 | no | `12` | Number of columns |
| `gutter` | number, 0 to 500 | no | `24` | Gap between columns in px |
| `margin` | number, 0 to 2000 | no | `0` | Outer margin on each side in px |

Aliases: `css-grid-calculator`, `column-width-calculator`.

## mesh-gradient-generator

Make a soft mesh gradient of blurred color blobs, with optional film grain

```bash
kimoyo mesh-gradient-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `colors` | list of 2 to 8 strings | no | `[]` | Two to eight colors; the first is the base |
| `points` | integer, 2 to 16 | no | `6` | Number of color blobs |
| `softness` | number, 0 to 1 | no | `0.6` | Blur amount, 0 crisp to 1 very soft |
| `grain` | number, 0 to 1 | no | `0` | Film grain strength, 0 for none |
| `width` | integer, 1 to 8000 | no | `1920` | Width in pixels |
| `height` | integer, 1 to 8000 | no | `1080` | Height in pixels |
| `seed` | integer, 0 to 4294967295 | no |  | Random seed for a repeatable result (default: random) |
| `format` | one of: png, jpg, webp, svg | no |  | Image format (defaults to the output extension, else png) |
| `output` | output path | no |  | Output image file |

Writes files.

Aliases: `aurora-gradient`.

## neo-brutalism-generator

Generate neo-brutalist CSS: thick borders, hard offset shadows and a pressable hover

```bash
kimoyo neo-brutalism-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `background` | text, 1 to 200 characters | no | `#ffde59` | Fill color |
| `border_color` | text, 1 to 200 characters | no | `#000000` | Border color |
| `border_width` | integer, 1 to 12 | no | `3` | Border width in px |
| `offset` | integer, 0 to 30 | no | `6` | Hard shadow offset in px |
| `shadow_color` | text, 1 to 200 characters | no | `#000000` | Shadow color |
| `radius` | integer, 0 to 50 | no | `0` | Corner radius in px |
| `selector` | text, 1 to 100 characters | no | `.brutal` | CSS selector for the rule |

Aliases: `neubrutalism-generator`.

## neumorphism-generator

Generate soft-UI (neumorphism) CSS with paired light and dark shadows

```bash
kimoyo neumorphism-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `color` | text, 1 to 200 characters | no | `#e0e0e0` | Surface color, any CSS color |
| `size` | integer, 20 to 1000 | no | `200` | Element width and height in px |
| `radius` | integer, 0 to 500 | no | `50` | Corner radius in px |
| `distance` | integer, 1 to 100 | no | `20` | Shadow distance in px |
| `blur` | integer, 0 to 200 | no |  | Shadow blur in px (default twice the distance) |
| `intensity` | number, 0.01 to 0.6 | no | `0.15` | Shadow strength |
| `shape` | one of: flat, concave, convex, pressed | no | `flat` | Surface shape |
| `light` | one of: top-left, top-right, bottom-right, bottom-left | no | `top-left` | Where the light comes from |
| `selector` | text, 1 to 100 characters | no | `.neu` | CSS selector for the rule |

Aliases: `neumorphism`.

## noise-texture

Make film grain, cloud or turbulence noise textures (seamless) over a base color

```bash
kimoyo noise-texture
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `kind` | one of: grain, clouds, turbulence | no | `grain` | Noise style |
| `frequency` | number, 0.0005 to 4 | no |  | Noise frequency per pixel (default depends on kind) |
| `octaves` | integer, 1 to 8 | no |  | Detail layers (default depends on kind) |
| `intensity` | number, 0 to 1 | no | `0.5` | Noise opacity over the base color |
| `background` | text, 1 to 40 characters | no | `#808080` | Base color (transparent allowed) |
| `color` | boolean | no | `false` | Colored noise instead of gray |
| `width` | integer, 1 to 8000 | no | `1024` | Width in pixels |
| `height` | integer, 1 to 8000 | no | `1024` | Height in pixels |
| `seed` | integer, 0 to 4294967295 | no |  | Random seed for a repeatable result (default: random) |
| `format` | one of: png, jpg, webp, svg | no |  | Image format (defaults to the output extension, else png) |
| `output` | output path | no |  | Output image file |

Writes files.

Aliases: `noise-texture-generator`, `film-grain-texture`.

## palette-generator

Build color harmonies, tints, shades or a 50 to 950 scale from one color, as hex and CSS variables

```bash
kimoyo palette-generator "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `color` | text, 1 to 200 characters | yes |  | Base color, any CSS color |
| `scheme` | one of: scale, complementary, analogous, triadic, tetradic, square, split-complementary, monochromatic, tints, shades | no | `scale` | Kind of palette |
| `count` | integer, 2 to 12 | no | `5` | Colors for analogous, monochromatic, tints and shades |
| `name` | text, 1 to 40 characters | no | `color` | CSS variable prefix, e.g. brand gives --brand-500 |

Aliases: `color-palette-generator`, `color-scale-generator`, `tailwind-color-generator`, `complementary-colors`, `analogous-colors`, `triadic-colors`, `tetradic-colors`, `split-complementary-colors`, `monochromatic-colors`, `tint-generator`, `shade-generator`.

## pattern-generator

Make seamless dot, grid, stripe, diagonal, checker, zigzag, cross, triangle, wave or ring patterns

```bash
kimoyo pattern-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `pattern` | one of: dots, grid, stripes, diagonal, checkerboard, zigzag, crosses, triangles, waves, rings | no | `dots` | Pattern |
| `size` | integer, 4 to 512 | no | `40` | Tile size in pixels |
| `thickness` | number, 0.5 to 128 | no | `3` | Line width or dot radius in pixels |
| `color` | text, 1 to 40 characters | no | `#6366f1` | Pattern color |
| `background` | text, 1 to 40 characters | no | `#eef2ff` | Background color (transparent allowed) |
| `tile` | boolean | no | `false` | Write a single seamless tile instead of a full image |
| `width` | integer, 1 to 8000 | no | `1200` | Width in pixels |
| `height` | integer, 1 to 8000 | no | `800` | Height in pixels |
| `format` | one of: png, jpg, webp, svg | no |  | Image format (defaults to the output extension, else png) |
| `output` | output path | no |  | Output image file |

Writes files.

Aliases: `seamless-pattern`.

## placeholder-image

Make a placeholder image of any size with its dimensions or custom text, as PNG, JPG, WebP or SVG

```bash
kimoyo placeholder-image
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `width` | integer, 1 to 8000 | no | `1200` | Width in pixels |
| `height` | integer, 1 to 8000 | no | `630` | Height in pixels |
| `text` | text, 1 to 120 characters | no |  | Label (default: WIDTHxHEIGHT) |
| `background` | text, 1 to 40 characters | no | `#e5e7eb` | Background color |
| `color` | text, 1 to 40 characters | no | `#6b7280` | Text color |
| `format` | one of: png, jpg, webp, svg | no |  | Image format (defaults to the output extension, else png) |
| `output` | output path | no |  | Output image file |

Writes files.

Aliases: `dummy-image`.

## px-to-rem

Convert between px, rem and em for one or many values

```bash
kimoyo px-to-rem "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `values` | text, 1 to 2000 characters | yes |  | Values like "24px", "1.5rem" or "12 16 24" (bare numbers are px, or rem when converting to px) |
| `to` | one of: auto, rem, em, px | no | `auto` | Target unit; auto turns px into rem and rem or em into px |
| `root` | number, 1 to 200 | no | `16` | Root (or parent, for em) font size in px |

Aliases: `rem-to-px`, `px-to-em`, `em-to-px`, `rem-converter`.

## random-color

Generate random colors from a secure random source

```bash
kimoyo random-color
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `count` | integer, 1 to 100 | no | `1` | How many colors |
| `format` | one of: hex, rgb, hsl, oklch | no | `hex` | Output format |
| `mood` | one of: any, pastel, vivid, dark, light, gray | no | `any` | Restrict the colors to a look |

Aliases: `random-color-generator`.

## screenshot-mockup

Frame a screenshot in a browser window, macOS or Windows window, phone or laptop, on a backdrop with a shadow

```bash
kimoyo screenshot-mockup <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Screenshot image |
| `frame` | one of: browser, macos, windows, phone, laptop | no | `browser` | Device or window frame |
| `theme` | one of: light, dark | no | `light` | Frame color scheme |
| `title` | text, 1 to 200 characters | no |  | Window title, or the address shown in the browser bar |
| `background` | text, 1 to 40 characters | no | `#c7d2fe` | Backdrop color (transparent allowed) |
| `background2` | text, 1 to 40 characters | no | `#fbcfe8` | Second backdrop color for a gradient |
| `padding` | integer, 0 to 2000 | no |  | Backdrop padding in pixels (default: 8 percent of the frame) |
| `no_shadow` | boolean | no | `false` | Leave out the drop shadow |
| `format` | one of: png, jpg, webp, svg | no |  | Image format (defaults to the output extension, else png) |
| `output` | output path | no |  | Output image file |

Writes files.

Aliases: `browser-mockup`, `macos-window-frame`, `windows-window-frame`, `phone-mockup`, `laptop-mockup`, `device-mockup`.

## spacing-calculator

Spacing scale (linear, geometric or Tailwind-style) as px, rem and CSS variables

```bash
kimoyo spacing-calculator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `base` | number, 1 to 64 | no | `4` | Base unit in px |
| `method` | one of: linear, geometric, tailwind | no | `linear` | How the scale grows |
| `steps` | integer, 1 to 40 | no | `12` | Number of steps for linear and geometric |
| `ratio` | number, 1.05 to 3 | no | `1.5` | Growth ratio for geometric |
| `root` | number, 1 to 100 | no | `16` | Root font size in px that 1rem equals |
| `prefix` | text, 1 to 40 characters | no | `space` | CSS variable prefix |

Aliases: `spacing-scale-generator`, `spacing-system`.

## sprite-sheet-generator

Pack images into one PNG sprite sheet with matching CSS classes and a JSON frame map

```bash
kimoyo sprite-sheet-generator <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 500 paths to existing files | yes |  | Images to pack |
| `layout` | one of: packed, grid, row, column | no | `packed` | How to arrange the images |
| `padding` | integer, 0 to 64 | no | `2` | Gap between images in pixels |
| `columns` | integer, 1 to 100 | no |  | Columns for the grid layout (default: square-ish) |
| `prefix` | text, 1 to 40 characters | no | `sprite` | CSS class prefix |
| `output` | output path | no |  | Output PNG file; the .css and .json files are written beside it |

Writes files.

Aliases: `css-sprite-generator`.

## svg-inspector

Report an SVG's size, viewBox, element counts, colors, fonts, embedded images and risky content

```bash
kimoyo svg-inspector <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | SVG file to inspect |

## svg-optimizer

Shrink SVG files: drop comments, metadata and editor junk, round numbers and collapse whitespace

```bash
kimoyo svg-optimizer <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | SVG file to optimize |
| `mode` | one of: minify, normalize | no | `minify` | minify keeps the structure; normalize rewrites shapes as plain paths with usvg |
| `precision` | integer, 0 to 8 | no | `3` | Decimal places kept in numbers |
| `output` | output path | no |  | Output SVG file |

Writes files.

Aliases: `svg-tools`, `svg-minifier`.

## svg-to-png

Render SVG files to PNG, JPG or WebP at any size, with the bundled fonts

```bash
kimoyo svg-to-png <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 200 paths to existing files | yes |  | SVG files to render |
| `width` | integer, 1 to 16384 | no |  | Output width in pixels (height follows the aspect ratio unless given) |
| `height` | integer, 1 to 16384 | no |  | Output height in pixels |
| `scale` | number, 0.05 to 32 | no | `1` | Scale factor when no width or height is given |
| `background` | text, 1 to 40 characters | no |  | Fill behind the drawing, for example white |
| `format` | one of: png, jpg, webp | no |  | Image format (defaults to the output extension, else png) |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

Aliases: `svg-rasterizer`.

## text-favicon

Make a favicon set from a letter, initials or an emoji on a colored shape

```bash
kimoyo text-favicon "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` | text, 1 to 12 characters | yes |  | One to three letters or an emoji |
| `shape` | one of: square, rounded, circle, none | no | `rounded` | Background shape |
| `background` | text, 1 to 40 characters | no | `#111827` | Shape color |
| `color` | text, 1 to 40 characters | no | `#ffffff` | Text color |
| `font_size` | integer, 20 to 100 | no | `62` | Text size in percent of the icon |
| `weight` | one of: bold, regular | no | `bold` | Font weight |
| `name` | text, 1 to 60 characters | no | `My site` | App name for the web manifest |
| `output` | output path | no |  | Output folder |

Writes files.

Aliases: `emoji-favicon`, `letter-favicon`.

## text-shadow-generator

Generate CSS text-shadow: custom, glow, neon, outline or 3D

```bash
kimoyo text-shadow-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `effect` | one of: custom, glow, neon, outline, 3d | no | `custom` | Shadow style |
| `x` | integer, -50 to 50 | no | `2` | Horizontal offset in px (thickness for outline, depth for 3d) |
| `y` | integer, -50 to 50 | no | `2` | Vertical offset in px (depth for 3d) |
| `blur` | integer, 0 to 100 | no | `4` | Blur radius in px |
| `color` | text, 1 to 200 characters | no | `#000000` | Shadow color, any CSS color |
| `opacity` | number, 0 to 1 | no | `0.5` | Shadow opacity from 0 to 1 |

Aliases: `css-text-shadow`, `neon-text-generator`.

## type-scale

Modular type scale from a base size and ratio, as px, rem and CSS variables

```bash
kimoyo type-scale
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `base` | number, 4 to 100 | no | `16` | Base font size in px |
| `ratio` | one of: minor-second, major-second, minor-third, major-third, perfect-fourth, augmented-fourth, perfect-fifth, minor-sixth, golden, major-sixth, octave | no | `major-third` | Named scale ratio |
| `custom_ratio` | number, 1.01 to 3 | no |  | Use this ratio instead of a named one |
| `steps_up` | integer, 1 to 12 | no | `5` | Sizes above the base |
| `steps_down` | integer, 0 to 6 | no | `2` | Sizes below the base |
| `root` | number, 1 to 100 | no | `16` | Root font size in px that 1rem equals |
| `prefix` | text, 1 to 40 characters | no | `step` | CSS variable prefix |

Aliases: `type-scale-generator`, `modular-scale`, `typography-scale`.

## viewport-calculator

Convert a size between px, vw, vh, vmin, vmax and rem for a given viewport

```bash
kimoyo viewport-calculator "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `value` | text, 1 to 40 characters | yes |  | Size like 24px, 5vw, 10vh, 3vmin, 2vmax or 1.5rem (bare numbers are px) |
| `viewport_width` | number, 1 to 20000 | no | `1440` | Viewport width in px |
| `viewport_height` | number, 1 to 20000 | no | `900` | Viewport height in px |
| `root` | number, 1 to 100 | no | `16` | Root font size in px that 1rem equals |

Aliases: `px-to-vw`, `vw-to-px`, `px-to-vh`.
