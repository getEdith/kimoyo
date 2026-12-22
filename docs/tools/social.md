# Social media

8 tools.

- [`fancy-text`](#fancy-text): Style text with Unicode letters (bold, italic, script, bubble, small caps, upside down...) that paste anywhere
- [`hashtags`](#hashtags): Turn words or phrases into clean, unique #CamelCase hashtags
- [`line-break-formatter`](#line-break-formatter): Keep blank lines in Instagram and LinkedIn posts by filling them with an invisible character
- [`profile-picture-maker`](#profile-picture-maker): Crop a photo into a circle, rounded or square profile picture with optional ring and background
- [`social-count`](#social-count): Count characters the way X, Threads, Bluesky, Mastodon, Instagram, LinkedIn and others do, with limits
- [`social-image-maker`](#social-image-maker): Design Open Graph, Instagram, X, LinkedIn, YouTube and other social graphics from a title, subtitle, logo and background (a background photo is darkened so the text stays legible); to only resize or crop a photo to a platform size without text, use social-image-resizer
- [`social-image-resizer`](#social-image-resizer): Fit a photo to a social platform size (Instagram post or story, X, LinkedIn, YouTube and more) with a blurred or solid background, or crop it, keeping the photo unchanged otherwise, with optional safe-area guides; to add a headline or logo, use social-image-maker
- [`thread-splitter`](#thread-splitter): Split long text into numbered posts that fit a platform's limit

## fancy-text

Style text with Unicode letters (bold, italic, script, bubble, small caps, upside down...) that paste anywhere

All styles:

```bash
kimoyo fancy-text Kimoyo
```

Bold only:

```bash
kimoyo fancy-text Hi --style bold
```

Over MCP (`run_tool`):

```json
{
  "name": "fancy-text",
  "arguments": {
    "text": "Kimoyo"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 10000 characters | yes |  | The input text |
| `style` | one of: all, bold, italic, bold-italic, script, bold-script, fraktur, double-struck, sans, sans-bold, sans-italic, monospace, circled, squared, fullwidth, small-caps, upside-down, strikethrough, underline | no | `all` | Unicode style, or `all` to see every style |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `fancy-text-generator`, `bold-text-generator`, `italic-text-generator`, `cursive-text-generator`, `strikethrough-text`, `upside-down-text`, `small-caps-text`, `bubble-text`.

## hashtags

Turn words or phrases into clean, unique #CamelCase hashtags

Make hashtags:

```bash
kimoyo hashtags 'rust lang, open source, rust lang'
```

Over MCP (`run_tool`):

```json
{
  "name": "hashtags",
  "arguments": {
    "text": "rust lang, open source, rust lang"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 100000 characters | yes |  | The input text |
| `lowercase` | boolean | no | `false` | Keep hashtags lowercase instead of CamelCase |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `hashtag-formatter`.

## line-break-formatter

Keep blank lines in Instagram and LinkedIn posts by filling them with an invisible character

Keep blank lines:

```bash
kimoyo line-break-formatter $'Line one\n\nLine two'
```

Over MCP (`run_tool`):

```json
{
  "name": "line-break-formatter",
  "arguments": {
    "text": "Line one\n\nLine two"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `caption-formatter`.

## profile-picture-maker

Crop a photo into a circle, rounded or square profile picture with optional ring and background

Round 512 pixel avatar:

```bash
kimoyo profile-picture-maker photo.jpg --size 512 -o out/avatar.png
```

Rounded square with a ring, zoomed:

```bash
kimoyo profile-picture-maker photo.png --size 256 --shape rounded --zoom 1.5 --focus-x 0.4 --ring '#6366f1' -o out/profile.webp
```

Over MCP (`run_tool`):

```json
{
  "name": "profile-picture-maker",
  "arguments": {
    "input": "photo.jpg",
    "size": 512,
    "output": "out/avatar.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Photo |
| `size` | integer, 64 to 4096 | no | `1024` | Output width and height in pixels |
| `shape` | one of: circle, rounded, square | no | `circle` | Picture shape |
| `zoom` | number, 1 to 5 | no | `1` | Zoom into the photo |
| `focus_x` | number, 0 to 1 | no | `0.5` | Horizontal center of the crop, 0 left to 1 right |
| `focus_y` | number, 0 to 1 | no | `0.5` | Vertical center of the crop, 0 top to 1 bottom |
| `background` | text, 1 to 40 characters | no |  | Fill behind the photo and outside the shape |
| `ring` | text, 1 to 40 characters | no |  | Ring color around the picture |
| `ring_width` | integer, 1 to 20 | no | `4` | Ring width in percent of the size |
| `format` | one of: png, jpg, webp | no |  | Image format (defaults to the output extension, else png) |
| `output` | output path | no |  | Output image file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `avatar-maker`.

## social-count

Count characters the way X, Threads, Bluesky, Mastodon, Instagram, LinkedIn and others do, with limits

Check platform limits:

```bash
kimoyo social-count 'Shipping kimoyo today'
```

Over MCP (`run_tool`):

```json
{
  "name": "social-count",
  "arguments": {
    "text": "Shipping kimoyo today"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 1000000 characters | yes |  | The input text |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `social-character-counter`.

## social-image-maker

Design Open Graph, Instagram, X, LinkedIn, YouTube and other social graphics from a title, subtitle, logo and background (a background photo is darkened so the text stays legible); to only resize or crop a photo to a platform size without text, use social-image-resizer

Open Graph card:

```bash
kimoyo social-image-maker 'Ship faster with Kimoyo' --subtitle '383 local tools in one binary' --label Release --footer kimoyo.pulkit.page --logo logo.png -o out/og.png
```

Instagram post with a photo and logo:

```bash
kimoyo social-image-maker 'Big news' --platform instagram-post --image photo.jpg --logo icon.svg --align center -o out/post.jpg
```

YouTube thumbnail with a custom gradient:

```bash
kimoyo social-image-maker 'I tried 383 tools' --platform youtube-thumbnail --background '#7c3aed' --background2 '#db2777' --color '#ffffff' --format svg -o out/thumb.svg
```

Over MCP (`run_tool`):

```json
{
  "name": "social-image-maker",
  "arguments": {
    "title": "Ship faster with Kimoyo",
    "subtitle": "383 local tools in one binary",
    "label": "Release",
    "footer": "kimoyo.pulkit.page",
    "logo": "logo.png",
    "output": "out/og.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `title` | text, 1 to 200 characters | yes |  | Headline |
| `platform` | one of: og, instagram-post, instagram-portrait, instagram-story, x-post, x-header, linkedin-post, linkedin-banner, youtube-thumbnail, youtube-banner, facebook-cover, pinterest-pin | no | `og` | Target size and safe area |
| `subtitle` | text, 1 to 300 characters | no |  | Smaller text under the title |
| `label` | text, 1 to 60 characters | no |  | Small label above the title, such as a site or category |
| `footer` | text, 1 to 80 characters | no |  | Text at the bottom, such as a domain or handle |
| `theme` | one of: midnight, light, sunset, ocean, forest, grape, mono | no | `midnight` | Color theme |
| `background` | text, 1 to 40 characters | no |  | Background color (overrides the theme) |
| `background2` | text, 1 to 40 characters | no |  | Second background color for a gradient |
| `color` | text, 1 to 40 characters | no |  | Text color (overrides the theme) |
| `accent` | text, 1 to 40 characters | no |  | Accent color for the label and rule |
| `image` | path to an existing file | no |  | Background photo, darkened for legibility |
| `logo` | path to an existing file | no |  | Logo image or SVG shown above the text |
| `align` | one of: left, center | no | `left` | Text alignment |
| `format` | one of: png, jpg, webp, svg | no |  | Image format (defaults to the output extension, else png) |
| `output` | output path | no |  | Output image file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `og-image-maker`, `instagram-post-image`, `instagram-story-image`, `x-post-image`, `x-header-image`, `linkedin-post-image`, `linkedin-banner-image`, `youtube-thumbnail-image`, `youtube-banner-image`, `open-graph-image`.

## social-image-resizer

Fit a photo to a social platform size (Instagram post or story, X, LinkedIn, YouTube and more) with a blurred or solid background, or crop it, keeping the photo unchanged otherwise, with optional safe-area guides; to add a headline or logo, use social-image-maker

Instagram story with a blurred fill:

```bash
kimoyo social-image-resizer photo.jpg --platform instagram-story -o out/story.jpg
```

YouTube thumbnail by cropping, with guides:

```bash
kimoyo social-image-resizer photo.png --platform youtube-thumbnail --mode crop --guides -o out/thumb.png
```

Over MCP (`run_tool`):

```json
{
  "name": "social-image-resizer",
  "arguments": {
    "input": "photo.jpg",
    "platform": "instagram-story",
    "output": "out/story.jpg"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | path to an existing file | yes |  | Photo to fit |
| `platform` | one of: og, instagram-post, instagram-portrait, instagram-story, x-post, x-header, linkedin-post, linkedin-banner, youtube-thumbnail, youtube-banner, facebook-cover, pinterest-pin | no | `instagram-post` | Target size |
| `mode` | one of: blur, solid, crop | no | `blur` | blur fills with a blurred copy, solid with a color, crop fills by cropping |
| `background` | text, 1 to 40 characters | no | `#000000` | Fill color for solid mode |
| `guides` | boolean | no | `false` | Draw the platform safe area |
| `format` | one of: png, jpg, webp | no |  | Image format (defaults to the output extension, else jpg) |
| `output` | output path | no |  | Output image file |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `social-media-resizer`.

## thread-splitter

Split long text into numbered posts that fit a platform's limit

Split for X:

```bash
kimoyo thread-splitter --platform x --text-file notes.txt
```

Over MCP (`run_tool`):

```json
{
  "name": "thread-splitter",
  "arguments": {
    "text_file": "notes.txt",
    "platform": "x"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 16777216 characters | yes |  | The input text |
| `platform` | one of: x, threads, bluesky, mastodon, linkedin | no | `x` | Platform whose limit to use |
| `no_numbers` | boolean | no | `false` | Do not add 1/n counters |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |
