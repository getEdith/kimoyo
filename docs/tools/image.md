# Images

37 tools.

- [`add-caption`](#add-caption): Add a caption bar with text above or below images
- [`add-text`](#add-text): Draw text anywhere on images, with size, color, opacity, outline and wrapping
- [`blur-faces`](#blur-faces): Hide faces, and optionally text and license plates, by blurring, pixelating or covering them, found on device with Apple's Vision framework; animations stay animated and images with nothing to hide are copied unchanged (macOS only)
- [`circle-crop`](#circle-crop): Cut a centered circle out of images, for avatars and profile pictures
- [`detect-faces`](#detect-faces): Find the faces in an image, and optionally its text areas, on device with Apple's Vision framework; boxes are fractions of the image with the origin at the top left (macOS only)
- [`gif-frames`](#gif-frames): Extract every frame of an animated GIF, WebP or PNG as separate PNG images, with the delay of each frame in `delays_ms` (pass it to gif-maker `delays` to rebuild the animation with the same timing)
- [`gif-maker`](#gif-maker): Make an animated GIF from a sequence of images
- [`green-screen-remover`](#green-screen-remover): Remove a green or blue screen (chroma key) with soft edges and color spill suppression
- [`halftone`](#halftone): Recreate images as a halftone dot pattern, in black and white or color
- [`image-adjust`](#image-adjust): Adjust brightness, contrast, saturation, vibrance, exposure, temperature, tint, highlights and shadows
- [`image-border`](#image-border): Add a solid border around images
- [`image-combine`](#image-combine): Join images side by side, stacked vertically or in a grid, with optional gaps
- [`image-compare`](#image-compare): Compare two images pixel by pixel: count differences, compute PSNR and write a highlighted difference image
- [`image-compress`](#image-compress): Shrink image files: re-encode JPEG, HEIC or AVIF at a chosen quality, recompress PNG losslessly or reduce it to a palette, optionally downscale
- [`image-convert`](#image-convert): Convert images between PNG, JPEG, WebP (lossless), HEIC, AVIF, GIF, BMP, TIFF, ICO, ICNS, QOI, TGA, PNM, HDR and farbfeld, plus JPEG 2000 and PSD on macOS (JPEG XL, PSD, JPEG 2000, OpenEXR and DDS are read everywhere; camera RAW such as DNG, CR2, NEF and ARW on macOS), optionally shrinking them; animated GIF, WebP and PNG stay animated when written as GIF or PNG
- [`image-crop`](#image-crop): Crop images to a rectangle or to an aspect ratio such as 16:9 or 1:1
- [`image-edit`](#image-edit): Render a photo edit plan: rotate, flip, straighten and crop, adjust light and color, apply a film look, redact areas, add text, shapes, drawings, stickers and pictures, and frame the result
- [`image-filter`](#image-filter): Apply a photo filter or effect: grayscale, sepia, invert, posterize, threshold, emboss, edges, sketch, solarize, blur, sharpen, gamma, hue shift, vignette, film grain, colorize or duotone
- [`image-metadata`](#image-metadata): Show an image's format, dimensions, color type, file size, EXIF fields and other embedded metadata
- [`image-pixelate`](#image-pixelate): Pixelate whole images into large square blocks
- [`image-redact`](#image-redact): Hide sensitive areas of images with solid boxes, pixelation or blur
- [`image-resize`](#image-resize): Resize images by width, height or percentage with high-quality Lanczos resampling
- [`image-rotate`](#image-rotate): Rotate images by any angle (clockwise) and flip them horizontally or vertically
- [`image-split`](#image-split): Split an image into a grid of equal tiles, for example for Instagram carousels or puzzle grids
- [`image-to-ascii`](#image-to-ascii): Turn an image into ASCII art as plain text, Unicode shade blocks or colored HTML
- [`image-to-ico`](#image-to-ico): Make a multi-size Windows .ico icon from an image
- [`image-to-svg`](#image-to-svg): Trace a bitmap into a scalable SVG: color layers for logos, icons and illustrations, or black and white for scans and line art
- [`image-to-text`](#image-to-text): Recognize the text in an image (OCR) on device with Apple's Vision framework, laid out in reading order with a box and confidence for every line (macOS only)
- [`image-upscale`](#image-upscale): Enlarge images 1.5 to 4 times with Lanczos resampling, light edge-preserving noise reduction first and gentle sharpening after; animations stay animated
- [`image-view`](#image-view): Show an image in the terminal using kitty, iTerm2 or sixel graphics, or colored half blocks anywhere else
- [`image-watermark`](#image-watermark): Watermark images with text or a logo, in a corner or tiled across the whole image
- [`meme-generator`](#meme-generator): Make a classic meme: bold white text with a black outline at the top and bottom of an image
- [`pixel-art`](#pixel-art): Turn images into pixel art with chunky pixels and a limited color palette
- [`remove-background`](#remove-background): Remove an image's background: key out a flat color picked from the edges (or yours) with soft, feathered edges, or on macOS cut out people, pets and objects with Apple's on-device Vision; keep the cut-out on transparency, white, a color or the blurred original
- [`remove-metadata`](#remove-metadata): Remove EXIF (GPS location, camera serials, dates), XMP, IPTC, comments and text chunks from images before sharing them, without re-encoding JPEG, PNG, WebP, GIF, HEIC or AVIF pixels; the orientation tag and color profile are kept unless you ask
- [`rounded-corners`](#rounded-corners): Round the corners of images with smooth, anti-aliased transparent corners
- [`screenshot-studio`](#screenshot-studio): Beautify screenshots: add padding, a solid or gradient background, rounded corners, a drop shadow and an optional window frame

## add-caption

Add a caption bar with text above or below images

Caption bar below:

```bash
kimoyo add-caption photo.png --text 'Sunset over the bay' -o out/captioned.png
```

Bold dark bar on top:

```bash
kimoyo add-caption photo.jpg --text 'Figure 1' --position top --color white --background '#111827' --bold -o out/figure.jpg
```

Over MCP (`run_tool`):

```json
{
  "name": "add-caption",
  "arguments": {
    "input": [
      "photo.png"
    ],
    "text": "Sunset over the bay",
    "output": "out/captioned.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `text` | text, 1 to 1000 characters | yes |  | Caption text |
| `position` | one of: bottom, top | no | `bottom` | Where the caption bar goes |
| `size` | integer, 6 to 1000 | no |  | Font size in pixels (default: 4.5% of the image width) |
| `color` | text, 1 to 32 characters | no | `black` | Text color |
| `background` | text, 1 to 32 characters | no | `white` | Caption bar color |
| `align` | one of: center, left, right | no | `center` | Text alignment |
| `bold` | boolean | no | `false` | Use the bold font |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## add-text

Draw text anywhere on images, with size, color, opacity, outline and wrapping

Outlined label in a corner:

```bash
kimoyo add-text photo.png --text 'SALE 50% OFF' --position bottom-right --size 48 --stroke 3 -o out/sale.png
```

Semi-transparent mono text at a point:

```bash
kimoyo add-text photo.jpg --text Draft --x 40 --y 40 --color '#ff0055' --opacity 60 --font mono -o out/draft.jpg
```

Over MCP (`run_tool`):

```json
{
  "name": "add-text",
  "arguments": {
    "input": [
      "photo.png"
    ],
    "text": "SALE 50% OFF",
    "position": "bottom-right",
    "size": 48,
    "stroke": 3,
    "output": "out/sale.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `text` | text, 1 to 2000 characters | yes |  | Text to draw; use \n for new lines |
| `position` | one of: top-left, top, top-right, left, center, right, bottom-left, bottom, bottom-right | no | `center` | Where to place the text |
| `x` | integer, -20000 to 20000 | no |  | Left edge in pixels (overrides the horizontal position) |
| `y` | integer, -20000 to 20000 | no |  | Top edge in pixels (overrides the vertical position) |
| `size` | integer, 6 to 2000 | no |  | Font size in pixels (default: 6% of the image width) |
| `color` | text, 1 to 32 characters | no | `white` | Text color |
| `opacity` | number, 1 to 100 | no | `100` | Text opacity in percent |
| `stroke` | integer, 0 to 50 | no | `0` | Outline thickness in pixels |
| `stroke_color` | text, 1 to 32 characters | no | `black` | Outline color |
| `font` | text, 1 to 1000 characters | no | `bold` | Typeface: sans, bold or mono for the bundled Geist faces, an installed font family, full name or PostScript name, or a path to a .ttf, .otf or .ttc file |
| `italic` | boolean | no | `false` | Use the italic face of the font, or slant it when it has none |
| `margin` | integer, 0 to 5000 | no |  | Distance from the edges in pixels (default: 4% of the shorter side) |
| `max_width` | integer, 10 to 20000 | no |  | Wrap lines longer than this many pixels (default: the image width minus margins) |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `add-text-to-image`.

## blur-faces

Hide faces, and optionally text and license plates, by blurring, pixelating or covering them, found on device with Apple's Vision framework; animations stay animated and images with nothing to hide are copied unchanged (macOS only)

Blur the faces in a photo:

```bash
kimoyo blur-faces photo.jpg -o out/blurred.jpg
```

Pixelate faces and text:

```bash
kimoyo blur-faces photo.png --style pixelate --text -o out/hidden.png
```

Over MCP (`run_tool`):

```json
{
  "name": "blur-faces",
  "arguments": {
    "input": [
      "photo.jpg"
    ],
    "output": "out/blurred.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `style` | one of: blur, pixelate, box | no | `blur` | How to hide each area |
| `strength` | number, 1 to 100 | no | `70` | How strongly to blur or pixelate, in percent |
| `margin` | number, 0 to 60 | no | `20` | Grow each face box by this share of its size on every side, in percent, so hair and edges are covered |
| `text` | boolean | no | `false` | Also hide text and license plates |
| `color` | text, 1 to 32 characters | no | `black` | Fill color for style=box |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 92), HEIC and AVIF (default 80) outputs |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Needs macOS: it runs on Apple's on-device Vision framework and reports an unsupported error on other systems.

Writes files.

Aliases: `anonymize-faces`, `pixelate-faces`.

## circle-crop

Cut a centered circle out of images, for avatars and profile pictures

256 pixel avatar:

```bash
kimoyo circle-crop photo.jpg --size 256 -o out/avatar.png
```

Avatar with a ring:

```bash
kimoyo circle-crop photo.png --border 8 --border-color '#6366f1' -o out/ring.png
```

Over MCP (`run_tool`):

```json
{
  "name": "circle-crop",
  "arguments": {
    "input": [
      "photo.jpg"
    ],
    "size": 256,
    "output": "out/avatar.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `size` | integer, 8 to 10000 | no |  | Output diameter in pixels (default: the shorter side) |
| `border` | integer, 0 to 500 | no | `0` | Ring thickness in pixels |
| `border_color` | text, 1 to 32 characters | no | `white` | Ring color |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## detect-faces

Find the faces in an image, and optionally its text areas, on device with Apple's Vision framework; boxes are fractions of the image with the origin at the top left (macOS only)

Find faces:

```bash
kimoyo detect-faces photo.jpg
```

Find faces and text:

```bash
kimoyo detect-faces photo.png --text
```

Over MCP (`run_tool`):

```json
{
  "name": "detect-faces",
  "arguments": {
    "input": "photo.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `text` | boolean | no | `false` | Also find text areas such as signs, documents and license plates |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Needs macOS: it runs on Apple's on-device Vision framework and reports an unsupported error on other systems.

Aliases: `face-detection`.

## gif-frames

Extract every frame of an animated GIF, WebP or PNG as separate PNG images, with the delay of each frame in `delays_ms` (pass it to gif-maker `delays` to rebuild the animation with the same timing)

Every frame:

```bash
kimoyo gif-frames animation.gif -o out/frames
```

Every second frame:

```bash
kimoyo gif-frames animation.gif --every 2 -o out/some
```

Over MCP (`run_tool`):

```json
{
  "name": "gif-frames",
  "arguments": {
    "input": "animation.gif",
    "output": "out/frames"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `every` | integer, 1 to 1000 | no | `1` | Keep only every Nth frame |
| `max_frames` | integer, 1 to 10000 | no | `1000` | Stop after this many frames |
| `output` | output path | no |  | Output folder |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## gif-maker

Make an animated GIF from a sequence of images

Slideshow GIF:

```bash
kimoyo gif-maker photo.png photo.jpg logo.png --delay 400 --width 320 -o out/slides.gif
```

Rebuild with per-frame timing:

```bash
kimoyo gif-maker photo.png photo.jpg logo.png --delays '[100,250,400]' --width 200 -o out/timed.gif
```

Boomerang that plays twice:

```bash
kimoyo gif-maker photo.png photo.jpg logo.png --loops 2 --width 200 --boomerang -o out/boomerang.gif
```

Over MCP (`run_tool`):

```json
{
  "name": "gif-maker",
  "arguments": {
    "input": [
      "photo.png",
      "photo.jpg",
      "logo.png"
    ],
    "delay": 400,
    "width": 320,
    "output": "out/slides.gif"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 500 paths to existing files | yes |  | Frames in order |
| `delay` | integer, 10 to 60000 | no | `500` | Time each frame is shown, in milliseconds |
| `delays` | JSON value | no |  | Time each frame is shown, in milliseconds, one number per input frame in order (for example the `delays_ms` that gif-frames reports); overrides `delay` |
| `loops` | integer, 0 to 65535 | no | `0` | How many times to play; 0 loops forever |
| `width` | integer, 1 to 4000 | no |  | Frame width in pixels (default: the first frame's width, at most 800) |
| `quality` | integer, 1 to 30 | no | `10` | Color quantization effort, 1 (best, slowest) to 30 (fastest) |
| `background` | text, 1 to 32 characters | no | `white` | Fill color around frames with a different aspect ratio |
| `boomerang` | boolean | no | `false` | Play forward then backward |
| `output` | output path | no |  | Output GIF (default: beside the first frame) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `gif-maker-media`.

## green-screen-remover

Remove a green or blue screen (chroma key) with soft edges and color spill suppression

Key out a green screen:

```bash
kimoyo green-screen-remover greenscreen.png -o out/keyed.png
```

Custom key color with strong spill removal:

```bash
kimoyo green-screen-remover greenscreen.png --key custom --color '#00b140' --softness 10 --spill 80 -o out/custom.png
```

Over MCP (`run_tool`):

```json
{
  "name": "green-screen-remover",
  "arguments": {
    "input": [
      "greenscreen.png"
    ],
    "output": "out/keyed.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `key` | one of: green, blue, custom | no | `green` | Screen color; custom uses `color` |
| `color` | text, 1 to 32 characters | no |  | Exact screen color for key=custom, for example #00b140 |
| `tolerance` | number, 1 to 99 | no | `50` | How much of the screen color to remove: higher also removes weaker, shadowed screen areas, in percent |
| `softness` | number, 0 to 50 | no | `25` | Width of the semi-transparent edge band, in percent |
| `spill` | number, 0 to 100 | no | `60` | How strongly to remove the screen's color cast from the subject, in percent |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## halftone

Recreate images as a halftone dot pattern, in black and white or color

Black and white dots:

```bash
kimoyo halftone photo.png --cell 8 -o out/halftone.png
```

Color dots at 15 degrees:

```bash
kimoyo halftone photo.jpg --cell 12 --angle 15 --mode color -o out/dots.jpg
```

Over MCP (`run_tool`):

```json
{
  "name": "halftone",
  "arguments": {
    "input": [
      "photo.png"
    ],
    "cell": 8,
    "output": "out/halftone.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `cell` | integer, 3 to 200 | no | `10` | Dot grid spacing in pixels |
| `angle` | number, 0 to 90 | no | `45` | Grid angle in degrees |
| `mode` | one of: mono, color | no | `mono` | Black dots on white, or dots in each area's color |
| `background` | text, 1 to 32 characters | no | `white` | Paper color |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `halftone-generator`.

## image-adjust

Adjust brightness, contrast, saturation, vibrance, exposure, temperature, tint, highlights and shadows

Brighter and punchier:

```bash
kimoyo image-adjust photo.jpg --brightness 10 --contrast 15 --saturation 20 -o out/edited.jpg
```

Warm tones, lifted shadows:

```bash
kimoyo image-adjust photo.png --temperature 40 --shadows 25 -o out/warm.png
```

Over MCP (`run_tool`):

```json
{
  "name": "image-adjust",
  "arguments": {
    "input": [
      "photo.jpg"
    ],
    "brightness": 10,
    "contrast": 15,
    "saturation": 20,
    "output": "out/edited.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `brightness` | number, -100 to 100 | no | `0` | Brightness, -100 to 100 |
| `contrast` | number, -100 to 100 | no | `0` | Contrast, -100 to 100 |
| `saturation` | number, -100 to 100 | no | `0` | Saturation, -100 (gray) to 100 |
| `vibrance` | number, -100 to 100 | no | `0` | Vibrance: boosts muted colors more than saturated ones, -100 to 100 |
| `exposure` | number, -5 to 5 | no | `0` | Exposure in stops, -5 to 5 |
| `temperature` | number, -100 to 100 | no | `0` | Color temperature: negative is cooler (blue), positive warmer (orange) |
| `tint` | number, -100 to 100 | no | `0` | Tint: negative is greener, positive more magenta |
| `highlights` | number, -100 to 100 | no | `0` | Recover (negative) or boost (positive) highlights |
| `shadows` | number, -100 to 100 | no | `0` | Lift (positive) or deepen (negative) shadows |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 92), HEIC and AVIF (default 80) outputs |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `photo-editor`.

## image-border

Add a solid border around images

Dark 24 pixel frame:

```bash
kimoyo image-border photo.png --width 24 --color '#111827' -o out/framed.png
```

Frame with rounded corners:

```bash
kimoyo image-border photo.jpg --width 16 --radius 24 -o out/rounded-frame.png
```

Over MCP (`run_tool`):

```json
{
  "name": "image-border",
  "arguments": {
    "input": [
      "photo.png"
    ],
    "width": 24,
    "color": "#111827",
    "output": "out/framed.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `width` | integer, 1 to 2000 | no | `20` | Border thickness in pixels |
| `color` | text, 1 to 32 characters | no | `white` | Border color |
| `radius` | integer, 0 to 5000 | no | `0` | Round the outer corners by this many pixels |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 92), HEIC and AVIF (default 80) outputs |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## image-combine

Join images side by side, stacked vertically or in a grid, with optional gaps

Side by side:

```bash
kimoyo image-combine photo.png photo.jpg -o out/side.png
```

Stacked, same width, with a gap:

```bash
kimoyo image-combine photo.png photo.jpg --direction vertical --gap 20 --match-size -o out/stack.png
```

Grid on a dark background:

```bash
kimoyo image-combine photo.png photo.jpg logo.png photo.png --direction grid --gap 8 --background '#0f172a' -o out/grid.jpg
```

Even photo collage 1200 pixels wide:

```bash
kimoyo image-combine photo.png photo.jpg logo.png photo.png --direction grid --gap 6 --fill --width 1200 -o out/collage.jpg
```

Over MCP (`run_tool`):

```json
{
  "name": "image-combine",
  "arguments": {
    "input": [
      "photo.png",
      "photo.jpg"
    ],
    "output": "out/side.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 2 to 200 paths to existing files | yes |  | Images to join, in order |
| `direction` | one of: horizontal, vertical, grid | no | `horizontal` | How to arrange the images |
| `columns` | integer, 1 to 50 | no |  | Columns for the grid layout (default: square-ish) |
| `gap` | integer, 0 to 2000 | no | `0` | Space between images in pixels |
| `background` | text, 1 to 32 characters | no | `white` | Color for gaps and empty space |
| `align` | one of: center, start, end | no | `center` | Alignment of images smaller than their row or column |
| `match_size` | boolean | no | `false` | Scale images to the same height (horizontal) or width (vertical, grid) first |
| `fill` | boolean | no | `false` | Grid only: give every cell the same size and scale each image to cover its cell, cropping the overflow from the center |
| `width` | integer, 100 to 20000 | no |  | Scale the finished image to exactly this many pixels wide; with `fill`, the grid is laid out at this width |
| `outer_gap` | boolean | no | `false` | Collage layout: put the gap around the outside edge too and lay the images out inside exactly `width` pixels, with one row height, one column width or equal grid cells. Needs `width`; `match_size` and `align` do not apply |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 92), HEIC and AVIF (default 80) outputs |
| `output` | output path | no |  | Output image (default: PNG beside the first input) |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `screenshot-stitch-vertical`, `screenshot-stitch-horizontal`, `image-collage`, `photo-grid`.

## image-compare

Compare two images pixel by pixel: count differences, compute PSNR and write a highlighted difference image

Identical images:

```bash
kimoyo image-compare photo.png --other photo.png -o out/same.png
```

Different images side by side:

```bash
kimoyo image-compare photo.png --other photo.jpg --mode side-by-side --resize -o out/diff.png
```

Difference as a raw QOI image:

```bash
kimoyo image-compare photo.png --other photo.jpg --resize -o out/diff.qoi
```

Over MCP (`run_tool`):

```json
{
  "name": "image-compare",
  "arguments": {
    "input": "photo.png",
    "other": "photo.png",
    "output": "out/same.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | The original image |
| `other` | path to an existing file | yes |  | The image to compare against |
| `mode` | one of: diff, side-by-side | no | `diff` | Difference overlay, or before, after and difference side by side |
| `tolerance` | integer, 0 to 255 | no | `0` | Ignore per-channel differences up to this amount |
| `highlight` | text, 1 to 32 characters | no | `#ff0055` | Color used to mark changed pixels |
| `resize` | boolean | no | `false` | Scale the second image to the first one's size when they differ |
| `output` | output path | no |  | Output difference image; the extension picks the format, PNG by default, or raw .qoi, .ppm or .ff and the other image-convert formats |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## image-compress

Shrink image files: re-encode JPEG, HEIC or AVIF at a chosen quality, recompress PNG losslessly or reduce it to a palette, optionally downscale

Recompress a JPEG at quality 70:

```bash
kimoyo image-compress photo.jpg --quality 70 -o out/photo-small.jpg
```

Reduce a PNG to 32 colors:

```bash
kimoyo image-compress photo.png --colors 32 -o out/photo-32.png
```

Downscale for the web:

```bash
kimoyo image-compress photo.jpg --max-width 400 -o out/web.jpg
```

Over MCP (`run_tool`):

```json
{
  "name": "image-compress",
  "arguments": {
    "input": [
      "photo.jpg"
    ],
    "quality": 70,
    "output": "out/photo-small.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Images to compress |
| `quality` | integer, 1 to 100 | no | `80` | JPEG, HEIC, AVIF and JPEG 2000 quality; lower means smaller files |
| `colors` | integer, 2 to 256 | no |  | Reduce PNG output to this many colors (lossy, much smaller) |
| `format` | one of: keep, jpeg, png, webp, heic, avif | no | `keep` | Output format; keep leaves each file in its own format |
| `max_width` | integer, 1 to 20000 | no |  | Shrink wider images to this width |
| `max_height` | integer, 1 to 20000 | no |  | Shrink taller images to this height |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `allow_larger` | boolean | no | `false` | Write the re-encoded file even when it is larger than the original |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `image-optimizer`, `batch-compress`.

## image-convert

Convert images between PNG, JPEG, WebP (lossless), HEIC, AVIF, GIF, BMP, TIFF, ICO, ICNS, QOI, TGA, PNM, HDR and farbfeld, plus JPEG 2000 and PSD on macOS (JPEG XL, PSD, JPEG 2000, OpenEXR and DDS are read everywhere; camera RAW such as DNG, CR2, NEF and ARW on macOS), optionally shrinking them; animated GIF, WebP and PNG stay animated when written as GIF or PNG

PNG to lossless WebP:

```bash
kimoyo image-convert photo.png --format webp -o out/photo.webp
```

Batch to JPEG, at most 400 pixels wide:

```bash
kimoyo image-convert photo.png logo.png --format jpeg --max-width 400 -o out
```

JPEG to Targa:

```bash
kimoyo image-convert photo.jpg --format tga -o out/photo.tga
```

PNG to HEIC, keeping transparency:

```bash
kimoyo image-convert logo.png --format heic -o out/alpha.heic
```

AVIF to JPEG:

```bash
kimoyo image-convert photo.avif --format jpeg -o out/avif.jpg
```

JPEG to PNG keeping camera data:

```bash
kimoyo image-convert photo.jpg --format png --keep-metadata -o out/kept.png
```

Over MCP (`run_tool`):

```json
{
  "name": "image-convert",
  "arguments": {
    "input": [
      "photo.png"
    ],
    "format": "webp",
    "output": "out/photo.webp"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Images to convert |
| `format` | one of: png, jpeg, webp, heic, avif, gif, bmp, tiff, ico, icns, qoi, tga, pnm, hdr, farbfeld, jp2, psd | yes |  | Target format |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 90), HEIC and AVIF (default 80) |
| `background` | text, 1 to 32 characters | no |  | Color behind transparent areas in JPEG outputs (default white); BMP outputs keep their transparency unless you choose a color |
| `max_width` | integer, 1 to 20000 | no |  | Shrink wider images to this width, keeping the aspect ratio |
| `max_height` | integer, 1 to 20000 | no |  | Shrink taller images to this height, keeping the aspect ratio |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `dpi` | integer, 1 to 10000 | no |  | Print resolution to store in PNG, JPEG and TIFF outputs, in dots per inch; the pixels stay the same |
| `still` | boolean | no | `false` | Write only the first frame of an animation |
| `every_size` | boolean | no | `false` | Write every ICNS size from 16 to 1024 pixels, enlarging a source that is smaller |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `batch-convert`, `batch-images`, `jpg-to-png`, `png-to-jpg`, `jpg-to-webp`, `png-to-webp`, `webp-to-jpg`, `webp-to-png`, `bmp-to-png`, `gif-to-png`, `tiff-to-png`, `tga-to-png`, `png-to-tga`, `ppm-to-png`, `dds-to-png`, `hdr-to-png`, `qoi-to-png`, `avif-to-jpg`, `avif-to-png`, `png-to-qoi`, `heic-to-jpg`, `heic-to-png`, `heic-to-webp`, `jpg-to-heic`, `png-to-heic`, `jpg-to-avif`, `png-to-avif`, `webp-to-avif`, `heic-to-avif`, `avif-to-heic`, `psd-to-png`, `jp2-to-png`, `exr-to-png`, `icns-to-png`, `jxl-to-png`, `jxl-to-jpg`, `image-to-icns`, `png-to-icns`.

## image-crop

Crop images to a rectangle or to an aspect ratio such as 16:9 or 1:1

Crop to 16:9:

```bash
kimoyo image-crop photo.jpg --aspect 16:9 -o out/wide.jpg
```

Cut out a rectangle:

```bash
kimoyo image-crop photo.png --x 200 --y 120 --width 240 --height 160 -o out/box.png
```

Square from the top:

```bash
kimoyo image-crop photo.jpg --aspect 1:1 --anchor top -o out/square.jpg
```

Trim plain borders:

```bash
kimoyo image-crop signature.png --trim -o out/trimmed.png
```

Over MCP (`run_tool`):

```json
{
  "name": "image-crop",
  "arguments": {
    "input": [
      "photo.jpg"
    ],
    "aspect": "16:9",
    "output": "out/wide.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `x` | integer, 0 to 100000 | no |  | Left edge of the crop in pixels |
| `y` | integer, 0 to 100000 | no |  | Top edge of the crop in pixels |
| `width` | integer, 1 to 100000 | no |  | Crop width in pixels |
| `height` | integer, 1 to 100000 | no |  | Crop height in pixels |
| `aspect` | text, 3 to 11 characters | no |  | Crop to the largest area with this aspect ratio, for example 16:9 |
| `anchor` | one of: center, top, bottom, left, right, top-left, top-right, bottom-left, bottom-right | no | `center` | Which part to keep for an aspect crop, or where x/y are measured from when they are omitted |
| `trim` | boolean | no | `false` | Crop away plain borders whose color matches the top-left pixel; animations are cropped to the content of all their frames |
| `tolerance` | number, 0 to 50 | no | `8` | How far a border pixel may differ from the top-left pixel on any channel and still be trimmed, in percent |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 92), HEIC and AVIF (default 80) outputs |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `batch-crop`.

## image-edit

Render a photo edit plan: rotate, flip, straighten and crop, adjust light and color, apply a film look, redact areas, add text, shapes, drawings, stickers and pictures, and frame the result

Quarter turn and a warm look:

```bash
kimoyo image-edit photo.jpg --plan '{"version":1,"turns":1,"preset":"warm"}' -o out/edited.jpg
```

Crop, adjust and caption:

```bash
kimoyo image-edit photo.png --plan '{"version":1,"crop":{"x":0.1,"y":0.1,"width":0.8,"height":0.8},"adjust":{"exposure":0.2,"contrast":0.3},"layers":[{"kind":"text","text":"Hello","frame":{"x":0.1,"y":0.7,"width":0.8,"height":0.2}}]}' -o out/caption.png
```

Small preview with a polaroid frame:

```bash
kimoyo image-edit photo.jpg --plan '{"version":1,"frame":{"style":"polaroid"}}' --max-size 300 -o out/preview.png
```

Over MCP (`run_tool`):

```json
{
  "name": "image-edit",
  "arguments": {
    "input": "photo.jpg",
    "plan": "{\"version\":1,\"turns\":1,\"preset\":\"warm\"}",
    "output": "out/edited.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Source image |
| `plan` or `plan_file` | text, 1 to 16777216 characters | yes |  | Edit plan as JSON: {version: 1, turns: 0-3, flip\_horizontal, flip\_vertical, straighten: -45..45 degrees clockwise, crop: {x, y, width, height} (0..1, top-left origin), adjust: {exposure, brightness, contrast, saturation, vibrance, warmth, tint, highlights, shadows: -1..1; sharpness, vignette, grain: 0..1}, preset: none\|mono\|noir\|chrome\|fade\|instant\|process\|tonal\|transfer\|sepia\|vivid\|warm\|cool\|vintage, preset\_strength: 0..1, layers: \[{kind: redact\|text\|shape\|drawing\|sticker\|image, frame: {x, y, width, height}, rotation, opacity, ...}\], frame: {style: solid\|rounded\|polaroid\|shadow, width, color, radius}}. See docs/image-edit-plan.md |
| `max_size` | integer, 16 to 20000 | no |  | Fit the result within this many pixels on its longest side; the source is scaled down first, so previews render fast |
| `format` | one of: jpeg, png, webp, heic, avif, tiff, bmp, gif, qoi, pnm, farbfeld | no |  | Output format (default: from the output extension, else the source format, else PNG) |
| `quality` | integer, 1 to 100 | no | `92` | Quality for JPEG, WebP, HEIC and AVIF output |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `output` | output path | no |  | Output image |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `photo-edit`, `render-image-edit`.

## image-filter

Apply a photo filter or effect: grayscale, sepia, invert, posterize, threshold, emboss, edges, sketch, solarize, blur, sharpen, gamma, hue shift, vignette, film grain, colorize or duotone

Black and white:

```bash
kimoyo image-filter photo.jpg --filter grayscale -o out/gray.jpg
```

Soft blur:

```bash
kimoyo image-filter photo.png --filter blur --radius 6 -o out/blur.png
```

Duotone:

```bash
kimoyo image-filter photo.png --filter duotone --dark '#1e1b4b' --light '#f472b6' -o out/duotone.png
```

Over MCP (`run_tool`):

```json
{
  "name": "image-filter",
  "arguments": {
    "input": [
      "photo.jpg"
    ],
    "filter": "grayscale",
    "output": "out/gray.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `filter` | one of: grayscale, sepia, invert, posterize, threshold, emboss, edges, sketch, solarize, blur, sharpen, gamma, hue, vignette, grain, colorize, duotone | yes |  | Which filter to apply |
| `strength` | number, 0 to 500 | no |  | Effect strength in percent (grayscale, sepia, emboss, edges, vignette, grain, colorize: default 100, vignette 50, grain 25; sharpen amount: default 100) |
| `radius` | number, 0.1 to 200 | no |  | Radius in pixels for blur (default 4), sharpen (default 1.5) and sketch (default 10) |
| `levels` | integer, 2 to 64 | no |  | Color levels per channel for posterize (default 4) |
| `level` | integer, 0 to 255 | no |  | Cut-off brightness 0 to 255 for threshold and solarize (default 128) |
| `gamma` | number, 0.1 to 10 | no |  | Gamma value; above 1 brightens midtones, below 1 darkens them (default 1.5) |
| `degrees` | number, -360 to 360 | no |  | Hue rotation in degrees (default 90) |
| `color` | text, 1 to 32 characters | no |  | Tint color for colorize (default #3b82f6) |
| `dark` | text, 1 to 32 characters | no |  | Shadow color for duotone (default #1e1b4b) |
| `light` | text, 1 to 32 characters | no |  | Highlight color for duotone (default #fbbf24) |
| `seed` | integer, 0 to 4294967295 | no |  | Random seed for reproducible film grain |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `image-filters`, `image-effects`, `grayscale-image`, `sepia-filter`, `invert-image`, `posterize-image`, `threshold-image`, `emboss-image`, `edge-detection`, `photo-to-sketch`, `solarize-image`, `blur-image`, `sharpen-image`, `gamma-correction`, `hue-shift`, `vignette-effect`, `film-grain`, `colorize-image`, `duotone-generator`.

## image-metadata

Show an image's format, dimensions, color type, file size, EXIF fields and other embedded metadata

Photo dimensions and EXIF:

```bash
kimoyo image-metadata photo.jpg
```

Animated GIF frames:

```bash
kimoyo image-metadata animation.gif
```

Transparent PNG:

```bash
kimoyo image-metadata logo.png
```

Over MCP (`run_tool`):

```json
{
  "name": "image-metadata",
  "arguments": {
    "input": "photo.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `check_transparency` | boolean | no | `false` | Decode the pixels and report in `transparent` whether any of them is see-through, not only whether the file has an alpha channel |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `image-dimensions`.

## image-pixelate

Pixelate whole images into large square blocks

20 pixel blocks:

```bash
kimoyo image-pixelate photo.png --block 20 -o out/pixelated.png
```

Over MCP (`run_tool`):

```json
{
  "name": "image-pixelate",
  "arguments": {
    "input": [
      "photo.png"
    ],
    "block": 20,
    "output": "out/pixelated.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `block` | integer, 2 to 1000 | no | `16` | Block size in pixels |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## image-redact

Hide sensitive areas of images with solid boxes, pixelation or blur

Black box over an area:

```bash
kimoyo image-redact photo.png --regions 200,120,240,160 -o out/redacted.png
```

Pixelate two areas:

```bash
kimoyo image-redact photo.jpg --regions 100,100,200,80 400,300,120,120 --style pixelate --strength 12 -o out/hidden.jpg
```

Blur a strip:

```bash
kimoyo image-redact photo.png --regions 0,0,640,60 --style blur --strength 10 -o out/blurred.png
```

Over MCP (`run_tool`):

```json
{
  "name": "image-redact",
  "arguments": {
    "input": [
      "photo.png"
    ],
    "regions": [
      "200,120,240,160"
    ],
    "output": "out/redacted.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `regions` | list of 1 to 100 strings | yes |  | Rectangles to hide as x,y,width,height in pixels, for example 10,20,200,40 |
| `style` | one of: box, pixelate, blur | no | `box` | How to hide each region |
| `color` | text, 1 to 32 characters | no | `black` | Box color |
| `strength` | integer, 2 to 200 | no | `16` | Pixel block size or blur radius |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## image-resize

Resize images by width, height or percentage with high-quality Lanczos resampling

Resize to 320 pixels wide:

```bash
kimoyo image-resize photo.png --width 320 -o out/small.png
```

Square thumbnail, cropped to fill:

```bash
kimoyo image-resize photo.jpg --width 200 --height 200 --fit cover -o out/thumb.jpg
```

Halve a batch:

```bash
kimoyo image-resize photo.png photo.jpg --percent 50 -o out
```

Over MCP (`run_tool`):

```json
{
  "name": "image-resize",
  "arguments": {
    "input": [
      "photo.png"
    ],
    "width": 320,
    "output": "out/small.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `width` | integer, 1 to 100000 | no |  | Target width in pixels |
| `height` | integer, 1 to 100000 | no |  | Target height in pixels |
| `percent` | number, 1 to 1000 | no |  | Scale by this percentage instead of a size |
| `fit` | one of: contain, cover, stretch, pad | no | `contain` | With both width and height: contain keeps everything inside, cover fills and crops, stretch ignores the aspect ratio, pad letterboxes to the exact size |
| `filter` | one of: lanczos3, cubic, linear, nearest | no | `lanczos3` | Resampling filter |
| `background` | text, 1 to 32 characters | no | `transparent` | Padding color for fit=pad |
| `no_enlarge` | boolean | no | `false` | Never make an image bigger than it already is |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 92), HEIC and AVIF (default 80) outputs |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `batch-resize`, `bulk-thumbnails`, `image-thumbnail`.

## image-rotate

Rotate images by any angle (clockwise) and flip them horizontally or vertically

Quarter turn clockwise:

```bash
kimoyo image-rotate photo.jpg --angle 90 -o out/rotated.jpg
```

Tilt 15 degrees on white:

```bash
kimoyo image-rotate photo.png --angle 15 --background white -o out/tilted.png
```

Mirror horizontally:

```bash
kimoyo image-rotate photo.png --flip horizontal -o out/mirror.png
```

Over MCP (`run_tool`):

```json
{
  "name": "image-rotate",
  "arguments": {
    "input": [
      "photo.jpg"
    ],
    "angle": 90,
    "output": "out/rotated.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `angle` | number, -360 to 360 | no | `0` | Clockwise rotation in degrees; multiples of 90 are lossless pixel moves |
| `flip` | one of: none, horizontal, vertical, both | no | `none` | Mirror the image after rotating |
| `background` | text, 1 to 32 characters | no | `transparent` | Fill color for the corners exposed by non-right-angle rotations |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 92), HEIC and AVIF (default 80) outputs |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `batch-rotate`, `image-transform`, `image-flip`.

## image-split

Split an image into a grid of equal tiles, for example for Instagram carousels or puzzle grids

Two by two grid:

```bash
kimoyo image-split photo.png --rows 2 --columns 2 -o out/tiles
```

Three-part carousel:

```bash
kimoyo image-split photo.jpg -o out/carousel
```

Over MCP (`run_tool`):

```json
{
  "name": "image-split",
  "arguments": {
    "input": "photo.png",
    "rows": 2,
    "columns": 2,
    "output": "out/tiles"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `rows` | integer, 1 to 50 | no | `1` | Number of rows |
| `columns` | integer, 1 to 50 | no | `3` | Number of columns |
| `output` | output path | no |  | Output folder for the tiles |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## image-to-ascii

Turn an image into ASCII art as plain text, Unicode shade blocks or colored HTML

60 column ASCII art:

```bash
kimoyo image-to-ascii photo.png --columns 60
```

Unicode shade blocks:

```bash
kimoyo image-to-ascii logo.png --columns 40 --style blocks
```

Colored HTML:

```bash
kimoyo image-to-ascii photo.jpg --columns 40 --style html
```

Over MCP (`run_tool`):

```json
{
  "name": "image-to-ascii",
  "arguments": {
    "input": "photo.png",
    "columns": 60
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `columns` | integer, 10 to 400 | no | `100` | Characters per line |
| `style` | one of: plain, blocks, html | no | `plain` | Output style |
| `invert` | boolean | no | `false` | Use dense characters for light areas, for light text on dark backgrounds |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

## image-to-ico

Make a multi-size Windows .ico icon from an image

Every standard size:

```bash
kimoyo image-to-ico logo.png -o out/favicon.ico
```

Only 16 and 32 pixels:

```bash
kimoyo image-to-ico photo.png --sizes 16 32 -o out/small.ico
```

Over MCP (`run_tool`):

```json
{
  "name": "image-to-ico",
  "arguments": {
    "input": "logo.png",
    "output": "out/favicon.ico"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `sizes` | list of 1 to 7 strings | no | `[]` | Icon sizes in pixels, from 16, 24, 32, 48, 64, 128, 256 (default 16, 32, 48, 64, 128, 256) |
| `output` | output path | no |  | Output .ico file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## image-to-svg

Trace a bitmap into a scalable SVG: color layers for logos, icons and illustrations, or black and white for scans and line art

Trace a logo in color:

```bash
kimoyo image-to-svg logo.png -o out/logo.svg
```

Black and white line art:

```bash
kimoyo image-to-svg signature.png --mode binary -o out/signature.svg
```

Flat posterized shapes with straight edges:

```bash
kimoyo image-to-svg photo.png --colors 4 --gradient-step 48 --speckle 8 --curves polygon -o out/poster.svg
```

Over MCP (`run_tool`):

```json
{
  "name": "image-to-svg",
  "arguments": {
    "input": "logo.png",
    "output": "out/logo.svg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `mode` | one of: color, binary | no | `color` | color traces every color region; binary traces dark shapes only |
| `colors` | integer, 1 to 8 | no | `6` | Color precision: higher keeps more distinct colors (color mode) |
| `gradient_step` | integer, 0 to 255 | no | `16` | Color difference between stacked layers; higher means fewer layers (color mode) |
| `speckle` | integer, 0 to 128 | no | `4` | Drop blobs smaller than this many pixels across |
| `curves` | one of: spline, polygon, pixel | no | `spline` | spline fits smooth curves, polygon straight lines, pixel keeps the staircase |
| `corner_threshold` | integer, 0 to 180 | no | `60` | Angles sharper than this many degrees stay corners (spline mode) |
| `threshold` | integer, 1 to 254 | no | `128` | Brightness below which a pixel counts as ink (binary mode) |
| `max_size` | integer, 16 to 8000 | no | `2000` | Downscale larger images to this many pixels on the longest side first |
| `output` | output path | no |  | Output SVG file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `vectorize-image`, `png-to-svg`, `jpg-to-svg`, `image-tracer`.

## image-to-text

Recognize the text in an image (OCR) on device with Apple's Vision framework, laid out in reading order with a box and confidence for every line (macOS only)

Read the text in a screenshot:

```bash
kimoyo image-to-text photo.png
```

Fast recognition of English text:

```bash
kimoyo image-to-text signature.png --language en-US --accuracy fast
```

Over MCP (`run_tool`):

```json
{
  "name": "image-to-text",
  "arguments": {
    "input": "photo.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `language` | one of: auto, en-US, es-ES, fr-FR, de-DE, it-IT, pt-BR, nl-NL, zh-Hans, zh-Hant, ja-JP, ko-KR, ru-RU, uk-UA, ar-SA, th-TH, vi-VT | no | `auto` | Language to recognize; auto detects it |
| `accuracy` | one of: accurate, fast | no | `accurate` | accurate is slower and corrects words with a language model; fast is quicker and reads characters as they are |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Needs macOS: it runs on Apple's on-device Vision framework and reports an unsupported error on other systems.

Aliases: `ocr`, `image-ocr`, `extract-text-from-image`.

## image-upscale

Enlarge images 1.5 to 4 times with Lanczos resampling, light edge-preserving noise reduction first and gentle sharpening after; animations stay animated

Double the size of a photo:

```bash
kimoyo image-upscale photo.jpg -o out/large.jpg
```

Enlarge 3 times without denoising:

```bash
kimoyo image-upscale photo.png --scale 3 --denoise=false -o out/large.png
```

Over MCP (`run_tool`):

```json
{
  "name": "image-upscale",
  "arguments": {
    "input": [
      "photo.jpg"
    ],
    "output": "out/large.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `scale` | number, 1.5 to 4 | no | `2` | How many times larger to make each side |
| `denoise` | boolean | no | `true` | Smooth light noise before scaling, keeping edges |
| `sharpen` | boolean | no | `true` | Sharpen after scaling with an unsharp mask (radius 1.2 x scale pixels, amount 45%) |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 92), HEIC and AVIF (default 80) outputs |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `upscale-image`, `enlarge-image`.

## image-view

Show an image in the terminal using kitty, iTerm2 or sixel graphics, or colored half blocks anywhere else

Show a photo:

```bash
kimoyo image-view photo.jpg
```

Half blocks, 60 columns wide:

```bash
kimoyo image-view logo.png --width 60 --protocol blocks
```

Over MCP (`run_tool`):

```json
{
  "name": "image-view",
  "arguments": {
    "input": "photo.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image to show: PNG, JPEG, WebP, AVIF, GIF, BMP, TIFF, SVG and more |
| `width` | integer, 4 to 1000 | no |  | Columns to fill; defaults to fitting the whole image in the window |
| `protocol` | one of: auto, kitty, iterm, sixel, blocks | no | `auto` | How to draw; auto picks the best one the terminal supports |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Interactive: runs in a terminal and is not offered over MCP.

Aliases: `image-viewer`.

## image-watermark

Watermark images with text or a logo, in a corner or tiled across the whole image

Text in the corner:

```bash
kimoyo image-watermark photo.jpg --text '© Kimoyo' -o out/marked.jpg
```

Logo at the top left:

```bash
kimoyo image-watermark photo.png --logo logo.png --position top-left --opacity 80 --scale 15 -o out/branded.png
```

Tiled diagonal text:

```bash
kimoyo image-watermark photo.jpg --text CONFIDENTIAL --position tile --opacity 25 -o out/tiled.jpg
```

Over MCP (`run_tool`):

```json
{
  "name": "image-watermark",
  "arguments": {
    "input": [
      "photo.jpg"
    ],
    "text": "© Kimoyo",
    "output": "out/marked.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `text` | text, 1 to 200 characters | no |  | Watermark text |
| `logo` | path to an existing file | no |  | Watermark image, such as a transparent PNG logo |
| `position` | one of: bottom-right, bottom-left, top-right, top-left, center, top, bottom, left, right, tile | no | `bottom-right` | Where to place the watermark |
| `opacity` | number, 1 to 100 | no | `50` | Watermark opacity in percent |
| `scale` | number, 1 to 100 | no |  | Watermark width as a percentage of the image width (logo) or font size as a percentage of the image width (text) |
| `color` | text, 1 to 32 characters | no | `white` | Text color |
| `font` | text, 1 to 1000 characters | no |  | Typeface for text: sans, bold or mono for the bundled Geist faces, an installed font family, full name or PostScript name, or a path to a .ttf, .otf or .ttc file (default: the bundled face) |
| `bold` | boolean | no | `true` | Use the bold face for text |
| `angle` | number, -180 to 180 | no |  | Rotation in degrees (counter-clockwise); tiled text defaults to 30 |
| `margin` | integer, 0 to 5000 | no |  | Distance from the edges in pixels (default: 3% of the shorter side) |
| `text_width` | number, 0.5 to 100 | no |  | Make the text this wide, in percent of the image width, instead of sizing it with `scale`; it is drawn without the soft shadow |
| `tile_gap` | number, 0 to 500 | no |  | Space between tiles in percent of the mark's width, with rows at least three mark heights apart and every other row shifted by half a step; places marks to a fraction of a pixel |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 92), HEIC and AVIF (default 80) outputs |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## meme-generator

Make a classic meme: bold white text with a black outline at the top and bottom of an image

Top and bottom text:

```bash
kimoyo meme-generator photo.jpg --top 'one does not simply' --bottom 'resize a photo' -o out/meme.jpg
```

Bottom only, yellow, keep case:

```bash
kimoyo meme-generator photo.png --bottom 'When the build passes' --color '#facc15' --keep-case -o out/meme.png
```

Over MCP (`run_tool`):

```json
{
  "name": "meme-generator",
  "arguments": {
    "input": "photo.jpg",
    "top": "one does not simply",
    "bottom": "resize a photo",
    "output": "out/meme.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `top` | text, 1 to 300 characters | no |  | Top text |
| `bottom` | text, 1 to 300 characters | no |  | Bottom text |
| `size` | integer, 8 to 1000 | no |  | Font size in pixels (default: as large as fits) |
| `color` | text, 1 to 32 characters | no | `white` | Text color |
| `outline` | text, 1 to 32 characters | no | `black` | Outline color |
| `keep_case` | boolean | no | `false` | Keep the text's case instead of using capitals |
| `font` | text, 1 to 1000 characters | no |  | Typeface: sans, bold or mono for the bundled Geist faces, an installed font family, full name or PostScript name, or a path to a .ttf, .otf or .ttc file (default: the bundled bold face) |
| `margin` | integer, 0 to 5000 | no |  | Space around the captions in pixels (default: 3% of the width at the sides and 2.5% of the height at the top and bottom) |
| `max_size` | integer, 6 to 5000 | no |  | Largest font size to try when fitting, in pixels (default: a seventh of the height) |
| `max_lines` | integer, 1 to 20 | no |  | Shrink the text until it fits on this many lines |
| `stroke` | number, 0 to 20 | no |  | Outline thickness in percent of the font size (default: about 7) |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 92), HEIC and AVIF (default 80) outputs |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `output` | output path | no |  | Output image |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## pixel-art

Turn images into pixel art with chunky pixels and a limited color palette

Chunky 12 color art:

```bash
kimoyo pixel-art photo.jpg --block 10 --colors 12 -o out/pixel.png
```

One pixel per block, for sprites:

```bash
kimoyo pixel-art photo.png --block 8 --colors 16 --small -o out/sprite.png
```

Over MCP (`run_tool`):

```json
{
  "name": "pixel-art",
  "arguments": {
    "input": [
      "photo.jpg"
    ],
    "block": 10,
    "colors": 12,
    "output": "out/pixel.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `block` | integer, 2 to 256 | no | `8` | Size of each art pixel in output pixels |
| `colors` | integer, 2 to 256 | no | `16` | Number of palette colors |
| `small` | boolean | no | `false` | Output one pixel per block instead of the scaled-up image |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `pixel-art-maker`.

## remove-background

Remove an image's background: key out a flat color picked from the edges (or yours) with soft, feathered edges, or on macOS cut out people, pets and objects with Apple's on-device Vision; keep the cut-out on transparency, white, a color or the blurred original

Detect and remove a flat background:

```bash
kimoyo remove-background signature.png -o out/cut.png
```

Remove an exact color and trim:

```bash
kimoyo remove-background greenscreen.png --color '#00b140' --trim -o out/subject.png
```

Put the cut-out on white:

```bash
kimoyo remove-background greenscreen.png --color '#00b140' --fill white -o out/white.jpg
```

Over MCP (`run_tool`):

```json
{
  "name": "remove-background",
  "arguments": {
    "input": [
      "signature.png"
    ],
    "output": "out/cut.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `color` | text, 1 to 32 characters | no |  | Background color to remove (default: detected from the image border) |
| `tolerance` | number, 0 to 100 | no | `12` | How different a pixel may be from the background color and still be removed, in percent |
| `feather` | number, 0 to 50 | no | `6` | Width of the soft transition band, in percent of color distance |
| `mode` | one of: connected, global, subject | no | `connected` | connected removes only background touching the edges; global removes the color everywhere; subject finds the main subject with Apple's Vision and needs macOS |
| `fill` | one of: transparent, white, color, blur | no | `transparent` | What goes behind the cut-out: transparency, white, `fill_color` or the original image blurred |
| `fill_color` | text, 1 to 32 characters | no | `#4A90E2` | Background color for fill=color |
| `trim` | boolean | no | `false` | Crop to the cut-out afterwards (subject mode keeps a 2% margin) |
| `quality` | integer, 1 to 100 | no |  | Quality for JPEG and JPEG 2000 (default 92), HEIC and AVIF (default 80) outputs |
| `keep_metadata` | boolean | no | `false` | Copy EXIF (orientation reset because the pixels are already upright) and XMP into JPEG, PNG, WebP, HEIC, AVIF and TIFF outputs; JPEG 2000 and PSD outputs keep what ImageIO can store |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `remove-white-background`, `cut-out-subject`.

## remove-metadata

Remove EXIF (GPS location, camera serials, dates), XMP, IPTC, comments and text chunks from images before sharing them, without re-encoding JPEG, PNG, WebP, GIF, HEIC or AVIF pixels; the orientation tag and color profile are kept unless you ask

Strip a JPEG without re-encoding:

```bash
kimoyo remove-metadata photo.jpg -o out/clean.jpg
```

Clean a batch, color profiles too:

```bash
kimoyo remove-metadata photo.jpg photo.png --strip-icc -o out
```

Make a photo safe to share:

```bash
kimoyo remove-metadata photo.jpg -o out/shareable.jpg
```

Remove only the location:

```bash
kimoyo remove-metadata photo.jpg --location-only -o out/no-location.jpg
```

Over MCP (`run_tool`):

```json
{
  "name": "remove-metadata",
  "arguments": {
    "input": [
      "photo.jpg"
    ],
    "output": "out/clean.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `strip_icc` | boolean | no | `false` | Also remove the embedded color profile (colors can look paler; TIFF files are converted to sRGB instead) |
| `strip_orientation` | boolean | no | `false` | Also drop the orientation tag, which is otherwise kept so photos stay upright |
| `location_only` | boolean | no | `false` | Remove only the GPS location (the EXIF GPS block and XMP GPS fields) and keep every other tag |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `exif-remover`.

## rounded-corners

Round the corners of images with smooth, anti-aliased transparent corners

32 pixel radius:

```bash
kimoyo rounded-corners photo.png --radius 32 -o out/rounded.png
```

Percent radius on white:

```bash
kimoyo rounded-corners photo.jpg --percent 12 --background white -o out/rounded.jpg
```

Over MCP (`run_tool`):

```json
{
  "name": "rounded-corners",
  "arguments": {
    "input": [
      "photo.png"
    ],
    "radius": 32,
    "output": "out/rounded.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `radius` | integer, 1 to 5000 | no |  | Corner radius in pixels |
| `percent` | number, 0.1 to 50 | no | `8` | Corner radius as a percentage of the shorter side (used when radius is not given) |
| `background` | text, 1 to 32 characters | no |  | Fill the corners with this color instead of transparency |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## screenshot-studio

Beautify screenshots: add padding, a solid or gradient background, rounded corners, a drop shadow and an optional window frame

Padding, shadow and rounded corners:

```bash
kimoyo screenshot-studio photo.png -o out/pretty.png
```

Window frame on a gradient:

```bash
kimoyo screenshot-studio photo.png --padding 48 --background '#0ea5e9' --background2 '#6366f1' --window -o out/window.png
```

Over MCP (`run_tool`):

```json
{
  "name": "screenshot-studio",
  "arguments": {
    "input": [
      "photo.png"
    ],
    "output": "out/pretty.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `padding` | integer, 0 to 2000 | no | `64` | Space around the screenshot in pixels |
| `background` | text, 1 to 32 characters | no | `#6366f1` | Background color, or the gradient start color |
| `background2` | text, 1 to 32 characters | no |  | Gradient end color (diagonal gradient when given) |
| `radius` | integer, 0 to 500 | no | `12` | Corner radius of the screenshot in pixels |
| `shadow` | integer, 0 to 300 | no | `32` | Shadow blur in pixels; 0 disables the shadow |
| `shadow_opacity` | integer, 0 to 100 | no | `40` | Shadow opacity in percent |
| `window` | boolean | no | `false` | Draw a macOS-style title bar with traffic-light buttons above the screenshot |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.
