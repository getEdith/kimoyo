# Images

30 tools.

- [`add-caption`](#add-caption): Add a caption bar with text above or below images
- [`add-text`](#add-text): Draw text anywhere on images, with size, color, opacity, outline and wrapping
- [`circle-crop`](#circle-crop): Cut a centered circle out of images, for avatars and profile pictures
- [`gif-frames`](#gif-frames): Extract every frame of an animated GIF, WebP or PNG as separate PNG images
- [`gif-maker`](#gif-maker): Make an animated GIF from a sequence of images
- [`green-screen-remover`](#green-screen-remover): Remove a green or blue screen (chroma key) with soft edges and color spill suppression
- [`halftone`](#halftone): Recreate images as a halftone dot pattern, in black and white or color
- [`image-adjust`](#image-adjust): Adjust brightness, contrast, saturation, vibrance, exposure, temperature, tint, highlights and shadows
- [`image-border`](#image-border): Add a solid border around images
- [`image-combine`](#image-combine): Join images side by side, stacked vertically or in a grid, with optional gaps
- [`image-compare`](#image-compare): Compare two images pixel by pixel: count differences, compute PSNR and write a highlighted difference image
- [`image-compress`](#image-compress): Shrink image files: re-encode JPEG at a chosen quality, recompress PNG losslessly or reduce it to a palette, optionally downscale
- [`image-convert`](#image-convert): Convert images between PNG, JPEG, WebP (lossless), GIF, BMP, TIFF, ICO and QOI, optionally shrinking them
- [`image-crop`](#image-crop): Crop images to a rectangle or to an aspect ratio such as 16:9 or 1:1
- [`image-filter`](#image-filter): Apply a photo filter or effect: grayscale, sepia, invert, posterize, threshold, emboss, edges, sketch, solarize, blur, sharpen, gamma, hue shift, vignette, film grain, colorize or duotone
- [`image-metadata`](#image-metadata): Show an image's format, dimensions, color type, file size, EXIF fields and other embedded metadata
- [`image-pixelate`](#image-pixelate): Pixelate whole images into large square blocks
- [`image-redact`](#image-redact): Hide sensitive areas of images with solid boxes, pixelation or blur
- [`image-resize`](#image-resize): Resize images by width, height or percentage with high-quality Lanczos resampling
- [`image-rotate`](#image-rotate): Rotate images by any angle (clockwise) and flip them horizontally or vertically
- [`image-split`](#image-split): Split an image into a grid of equal tiles, for example for Instagram carousels or puzzle grids
- [`image-to-ascii`](#image-to-ascii): Turn an image into ASCII art as plain text, Unicode shade blocks or colored HTML
- [`image-to-ico`](#image-to-ico): Make a multi-size Windows .ico icon from an image
- [`image-watermark`](#image-watermark): Watermark images with text or a logo, in a corner or tiled across the whole image
- [`meme-generator`](#meme-generator): Make a classic meme: bold white text with a black outline at the top and bottom of an image
- [`pixel-art`](#pixel-art): Turn images into pixel art with chunky pixels and a limited color palette
- [`remove-background`](#remove-background): Make a flat background transparent: picks the color from the image edges (or uses yours) and keys it out with soft, feathered edges
- [`remove-metadata`](#remove-metadata): Remove EXIF, XMP, IPTC, comments and text chunks from images without re-encoding JPEG, PNG, WebP or GIF pixels
- [`rounded-corners`](#rounded-corners): Round the corners of images with smooth, anti-aliased transparent corners
- [`screenshot-studio`](#screenshot-studio): Beautify screenshots: add padding, a solid or gradient background, rounded corners, a drop shadow and an optional window frame

## add-caption

Add a caption bar with text above or below images

```bash
kimoyo add-caption <file> --text "..."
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

Writes files.

## add-text

Draw text anywhere on images, with size, color, opacity, outline and wrapping

```bash
kimoyo add-text <file> --text "..."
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
| `font` | one of: sans, bold, mono | no | `bold` | Typeface |
| `margin` | integer, 0 to 5000 | no |  | Distance from the edges in pixels (default: 4% of the shorter side) |
| `max_width` | integer, 10 to 20000 | no |  | Wrap lines longer than this many pixels (default: the image width minus margins) |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

Aliases: `add-text-to-image`.

## circle-crop

Cut a centered circle out of images, for avatars and profile pictures

```bash
kimoyo circle-crop <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `size` | integer, 8 to 10000 | no |  | Output diameter in pixels (default: the shorter side) |
| `border` | integer, 0 to 500 | no | `0` | Ring thickness in pixels |
| `border_color` | text, 1 to 32 characters | no | `white` | Ring color |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

## gif-frames

Extract every frame of an animated GIF, WebP or PNG as separate PNG images

```bash
kimoyo gif-frames <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `every` | integer, 1 to 1000 | no | `1` | Keep only every Nth frame |
| `max_frames` | integer, 1 to 10000 | no | `1000` | Stop after this many frames |
| `output` | output path | no |  | Output folder |

Writes files.

## gif-maker

Make an animated GIF from a sequence of images

```bash
kimoyo gif-maker <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 500 paths to existing files | yes |  | Frames in order |
| `delay` | integer, 10 to 60000 | no | `500` | Time each frame is shown, in milliseconds |
| `loops` | integer, 0 to 65535 | no | `0` | How many times to play; 0 loops forever |
| `width` | integer, 16 to 4000 | no |  | Frame width in pixels (default: the first frame's width, at most 800) |
| `quality` | integer, 1 to 30 | no | `10` | Color quantization effort, 1 (best, slowest) to 30 (fastest) |
| `background` | text, 1 to 32 characters | no | `white` | Fill color around frames with a different aspect ratio |
| `boomerang` | boolean | no | `false` | Play forward then backward |
| `output` | output path | no |  | Output GIF (default: beside the first frame) |

Writes files.

Aliases: `gif-maker-media`.

## green-screen-remover

Remove a green or blue screen (chroma key) with soft edges and color spill suppression

```bash
kimoyo green-screen-remover <file>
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

Writes files.

## halftone

Recreate images as a halftone dot pattern, in black and white or color

```bash
kimoyo halftone <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `cell` | integer, 3 to 200 | no | `10` | Dot grid spacing in pixels |
| `angle` | number, 0 to 90 | no | `45` | Grid angle in degrees |
| `mode` | one of: mono, color | no | `mono` | Black dots on white, or dots in each area's color |
| `background` | text, 1 to 32 characters | no | `white` | Paper color |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

Aliases: `halftone-generator`.

## image-adjust

Adjust brightness, contrast, saturation, vibrance, exposure, temperature, tint, highlights and shadows

```bash
kimoyo image-adjust <file>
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
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

Aliases: `photo-editor`.

## image-border

Add a solid border around images

```bash
kimoyo image-border <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `width` | integer, 1 to 2000 | no | `20` | Border thickness in pixels |
| `color` | text, 1 to 32 characters | no | `white` | Border color |
| `radius` | integer, 0 to 5000 | no | `0` | Round the outer corners by this many pixels |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

## image-combine

Join images side by side, stacked vertically or in a grid, with optional gaps

```bash
kimoyo image-combine <file>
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
| `output` | output path | no |  | Output image (default: PNG beside the first input) |

Writes files.

Aliases: `screenshot-stitch-vertical`, `screenshot-stitch-horizontal`.

## image-compare

Compare two images pixel by pixel: count differences, compute PSNR and write a highlighted difference image

```bash
kimoyo image-compare <file> --other <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | The original image |
| `other` | path to an existing file | yes |  | The image to compare against |
| `mode` | one of: diff, side-by-side | no | `diff` | Difference overlay, or before, after and difference side by side |
| `tolerance` | integer, 0 to 255 | no | `0` | Ignore per-channel differences up to this amount |
| `highlight` | text, 1 to 32 characters | no | `#ff0055` | Color used to mark changed pixels |
| `resize` | boolean | no | `false` | Scale the second image to the first one's size when they differ |
| `output` | output path | no |  | Output difference image |

Writes files.

## image-compress

Shrink image files: re-encode JPEG at a chosen quality, recompress PNG losslessly or reduce it to a palette, optionally downscale

```bash
kimoyo image-compress <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Images to compress |
| `quality` | integer, 1 to 100 | no | `80` | JPEG quality; lower means smaller files |
| `colors` | integer, 2 to 256 | no |  | Reduce PNG output to this many colors (lossy, much smaller) |
| `format` | one of: keep, jpeg, png, webp | no | `keep` | Output format; keep leaves each file in its own format |
| `max_width` | integer, 1 to 20000 | no |  | Shrink wider images to this width |
| `max_height` | integer, 1 to 20000 | no |  | Shrink taller images to this height |
| `allow_larger` | boolean | no | `false` | Write the re-encoded file even when it is larger than the original |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

Aliases: `image-optimizer`, `batch-compress`.

## image-convert

Convert images between PNG, JPEG, WebP (lossless), GIF, BMP, TIFF, ICO and QOI, optionally shrinking them

```bash
kimoyo image-convert <file> --format png
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | Images to convert |
| `format` | one of: png, jpeg, webp, gif, bmp, tiff, ico, qoi | yes |  | Target format |
| `quality` | integer, 1 to 100 | no | `90` | JPEG quality |
| `background` | text, 1 to 32 characters | no | `white` | Color behind transparent areas when the target has no alpha (JPEG) |
| `max_width` | integer, 1 to 20000 | no |  | Shrink wider images to this width, keeping the aspect ratio |
| `max_height` | integer, 1 to 20000 | no |  | Shrink taller images to this height, keeping the aspect ratio |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

Aliases: `batch-convert`, `batch-images`, `jpg-to-png`, `png-to-jpg`, `jpg-to-webp`, `png-to-webp`, `webp-to-jpg`, `webp-to-png`, `bmp-to-png`, `gif-to-png`.

## image-crop

Crop images to a rectangle or to an aspect ratio such as 16:9 or 1:1

```bash
kimoyo image-crop <file>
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
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

Aliases: `batch-crop`.

## image-filter

Apply a photo filter or effect: grayscale, sepia, invert, posterize, threshold, emboss, edges, sketch, solarize, blur, sharpen, gamma, hue shift, vignette, film grain, colorize or duotone

```bash
kimoyo image-filter <file> --filter grayscale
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

Writes files.

Aliases: `image-filters`, `image-effects`, `grayscale-image`, `sepia-filter`, `invert-image`, `posterize-image`, `threshold-image`, `emboss-image`, `edge-detection`, `photo-to-sketch`, `solarize-image`, `blur-image`, `sharpen-image`, `gamma-correction`, `hue-shift`, `vignette-effect`, `film-grain`, `colorize-image`, `duotone-generator`.

## image-metadata

Show an image's format, dimensions, color type, file size, EXIF fields and other embedded metadata

```bash
kimoyo image-metadata <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |

Aliases: `image-dimensions`.

## image-pixelate

Pixelate whole images into large square blocks

```bash
kimoyo image-pixelate <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `block` | integer, 2 to 1000 | no | `16` | Block size in pixels |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

## image-redact

Hide sensitive areas of images with solid boxes, pixelation or blur

```bash
kimoyo image-redact <file> --regions a b c
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `regions` | list of 1 to 100 strings | yes |  | Rectangles to hide as x,y,width,height in pixels, for example 10,20,200,40 |
| `style` | one of: box, pixelate, blur | no | `box` | How to hide each region |
| `color` | text, 1 to 32 characters | no | `black` | Box color |
| `strength` | integer, 2 to 200 | no | `16` | Pixel block size or blur radius |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

## image-resize

Resize images by width, height or percentage with high-quality Lanczos resampling

```bash
kimoyo image-resize <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `width` | integer, 1 to 20000 | no |  | Target width in pixels |
| `height` | integer, 1 to 20000 | no |  | Target height in pixels |
| `percent` | number, 1 to 1000 | no |  | Scale by this percentage instead of a size |
| `fit` | one of: contain, cover, stretch, pad | no | `contain` | With both width and height: contain keeps everything inside, cover fills and crops, stretch ignores the aspect ratio, pad letterboxes to the exact size |
| `filter` | one of: lanczos3, cubic, linear, nearest | no | `lanczos3` | Resampling filter |
| `background` | text, 1 to 32 characters | no | `transparent` | Padding color for fit=pad |
| `no_enlarge` | boolean | no | `false` | Never make an image bigger than it already is |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

Aliases: `batch-resize`.

## image-rotate

Rotate images by any angle (clockwise) and flip them horizontally or vertically

```bash
kimoyo image-rotate <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `angle` | number, -360 to 360 | no | `0` | Clockwise rotation in degrees; multiples of 90 are lossless pixel moves |
| `flip` | one of: none, horizontal, vertical, both | no | `none` | Mirror the image after rotating |
| `background` | text, 1 to 32 characters | no | `transparent` | Fill color for the corners exposed by non-right-angle rotations |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

Aliases: `batch-rotate`, `image-transform`, `image-flip`.

## image-split

Split an image into a grid of equal tiles, for example for Instagram carousels or puzzle grids

```bash
kimoyo image-split <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `rows` | integer, 1 to 50 | no | `1` | Number of rows |
| `columns` | integer, 1 to 50 | no | `3` | Number of columns |
| `output` | output path | no |  | Output folder for the tiles |

Writes files.

## image-to-ascii

Turn an image into ASCII art as plain text, Unicode shade blocks or colored HTML

```bash
kimoyo image-to-ascii <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `columns` | integer, 10 to 400 | no | `100` | Characters per line |
| `style` | one of: plain, blocks, html | no | `plain` | Output style |
| `invert` | boolean | no | `false` | Use dense characters for light areas, for light text on dark backgrounds |

## image-to-ico

Make a multi-size Windows .ico icon from an image

```bash
kimoyo image-to-ico <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Image file |
| `sizes` | list of 1 to 7 strings | no | `` | Icon sizes in pixels, from 16, 24, 32, 48, 64, 128, 256 (default 16, 32, 48, 64, 128, 256) |
| `output` | output path | no |  | Output .ico file |

Writes files.

## image-watermark

Watermark images with text or a logo, in a corner or tiled across the whole image

```bash
kimoyo image-watermark <file>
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
| `angle` | number, -90 to 90 | no |  | Rotation in degrees (counter-clockwise); tiled text defaults to 30 |
| `margin` | integer, 0 to 5000 | no |  | Distance from the edges in pixels (default: 3% of the shorter side) |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

## meme-generator

Make a classic meme: bold white text with a black outline at the top and bottom of an image

```bash
kimoyo meme-generator <file>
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
| `output` | output path | no |  | Output image |

Writes files.

## pixel-art

Turn images into pixel art with chunky pixels and a limited color palette

```bash
kimoyo pixel-art <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `block` | integer, 2 to 256 | no | `8` | Size of each art pixel in output pixels |
| `colors` | integer, 2 to 256 | no | `16` | Number of palette colors |
| `small` | boolean | no | `false` | Output one pixel per block instead of the scaled-up image |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

Aliases: `pixel-art-maker`.

## remove-background

Make a flat background transparent: picks the color from the image edges (or uses yours) and keys it out with soft, feathered edges

```bash
kimoyo remove-background <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `color` | text, 1 to 32 characters | no |  | Background color to remove (default: detected from the image border) |
| `tolerance` | number, 0 to 100 | no | `12` | How different a pixel may be from the background color and still be removed, in percent |
| `feather` | number, 0 to 50 | no | `6` | Width of the soft transition band, in percent of color distance |
| `mode` | one of: connected, global | no | `connected` | connected removes only background touching the edges; global removes the color everywhere |
| `trim` | boolean | no | `false` | Crop away the transparent margin afterwards |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

Aliases: `remove-white-background`.

## remove-metadata

Remove EXIF, XMP, IPTC, comments and text chunks from images without re-encoding JPEG, PNG, WebP or GIF pixels

```bash
kimoyo remove-metadata <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `strip_icc` | boolean | no | `false` | Also remove the embedded color profile (colors may shift slightly) |
| `strip_orientation` | boolean | no | `false` | Also drop the orientation tag, which is otherwise kept so photos stay upright |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

## rounded-corners

Round the corners of images with smooth, anti-aliased transparent corners

```bash
kimoyo rounded-corners <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `radius` | integer, 1 to 5000 | no |  | Corner radius in pixels |
| `percent` | number, 0.1 to 50 | no | `8` | Corner radius as a percentage of the shorter side (used when radius is not given) |
| `background` | text, 1 to 32 characters | no |  | Fill the corners with this color instead of transparency |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

## screenshot-studio

Beautify screenshots: add padding, a solid or gradient background, rounded corners, a drop shadow and an optional window frame

```bash
kimoyo screenshot-studio <file>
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

Writes files.
