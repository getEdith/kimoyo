# Business and documents

17 tools.

- [`barcode-generator`](#barcode-generator): Make Code 128, EAN-13, UPC-A, EAN-8 or Code 39 barcodes with check digits, as PNG, SVG, JPG or WebP
- [`break-even-calculator`](#break-even-calculator): Units and revenue needed to break even, contribution margin, and units for a target profit
- [`business-document`](#business-document): Create a professional invoice, receipt, quote, bill, expense report, packing slip, purchase order, proforma or credit note as PDF
- [`commission-calculator`](#commission-calculator): Sales commission at a flat rate or in tiers, plus base pay
- [`conversion-rate`](#conversion-rate): Conversion rate from conversions and visitors, with cost per conversion
- [`cpc-calculator`](#cpc-calculator): Cost per click: give any two of cost, clicks and CPC to get the third
- [`cpm-calculator`](#cpm-calculator): Cost per thousand impressions: give any two of cost, impressions and CPM to get the third
- [`ctr-calculator`](#ctr-calculator): Click-through rate from clicks and impressions
- [`freelance-rate-calculator`](#freelance-rate-calculator): Hourly and day rate needed to reach a take-home income after expenses, taxes, time off and non-billable hours
- [`markup-calculator`](#markup-calculator): Selling price from cost and a markup percent, or from a target margin
- [`profit-margin`](#profit-margin): Profit, gross margin and markup from cost and selling price
- [`revenue-calculator`](#revenue-calculator): Revenue from price and units sold, with optional cost per unit for gross profit
- [`roas-calculator`](#roas-calculator): Return on ad spend, with break-even ROAS from your profit margin
- [`roi-calculator`](#roi-calculator): Return on investment, net gain and annualized ROI
- [`salary-calculator`](#salary-calculator): Convert pay between hourly, daily, weekly, biweekly, semimonthly, monthly and annual
- [`signature-extractor`](#signature-extractor): Lift a handwritten signature off a photo or scan onto a transparent background, cropped tight
- [`vat-calculator`](#vat-calculator): Add VAT, GST or sales tax to a net price, or remove it from a gross price

## barcode-generator

Make Code 128, EAN-13, UPC-A, EAN-8 or Code 39 barcodes with check digits, as PNG, SVG, JPG or WebP

```bash
kimoyo barcode-generator "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `data` | text, 1 to 80 characters | yes |  | Value to encode; EAN and UPC check digits are added or verified |
| `symbology` | one of: code128, ean13, upca, ean8, code39 | no | `code128` | Barcode type |
| `checksum` | boolean | no | `false` | Add the optional mod 43 check character to Code 39 |
| `module` | integer, 1 to 20 | no | `3` | Width of the thinnest bar in pixels |
| `height` | integer, 10 to 2000 | no | `150` | Bar height in pixels |
| `margin` | integer, 0 to 50 | no | `10` | Quiet zone on each side, in modules |
| `no_text` | boolean | no | `false` | Leave out the human-readable text |
| `format` | one of: png, jpg, webp, svg | no |  | Image format (defaults to the output extension, else png) |
| `fg` | text, 1 to 40 characters | no | `#000000` | Bar color |
| `bg` | text, 1 to 40 characters | no | `#ffffff` | Background color (transparent allowed) |
| `output` | output path | no |  | Output image file |

Writes files.

Aliases: `ean-barcode`, `upc-barcode`, `code128-barcode`.

## break-even-calculator

Units and revenue needed to break even, contribution margin, and units for a target profit

```bash
kimoyo break-even-calculator --fixed-costs 1 --price 1 --variable-cost 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `fixed_costs` | number, 0 to 1000000000000 | yes |  | Total fixed costs for the period |
| `price` | number, 0 to 1000000000000 | yes |  | Selling price per unit |
| `variable_cost` | number, 0 to 1000000000000 | yes |  | Variable cost per unit |
| `target_profit` | number, 0 to 1000000000000 | no | `0` | Profit you want on top of breaking even |

Aliases: `break-even-point`.

## business-document

Create a professional invoice, receipt, quote, bill, expense report, packing slip, purchase order, proforma or credit note as PDF

```bash
kimoyo business-document --seller '{...}' --items '{...}'
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `kind` | one of: invoice, receipt, quote, bill, expense-report, packing-slip, timesheet, purchase-order, proforma, credit-note | no | `invoice` | Document type |
| `seller` | JSON value | yes |  | Issuer: {"name", "address", "email", "phone", "tax\_id", "website", "contact"}; address may be a string with newlines or a list of lines |
| `client` | JSON value | no |  | Recipient, same fields as seller (optional for expense reports) |
| `ship_to` | JSON value | no |  | Shipping address, same fields as seller |
| `items` | JSON value | yes |  | Line items: \[{"description", "quantity" or "hours", "unit\_price" or "rate", "unit", "sku", "date", "category", "tax\_rate", "note"}\] |
| `number` | text, 1 to 60 characters | no |  | Document number (default: prefix and date, like INV-20260131) |
| `date` | text, 10 to 10 characters | no |  | Issue date as YYYY-MM-DD (default: today) |
| `due_date` | text, 10 to 10 characters | no |  | Due or expiry date as YYYY-MM-DD |
| `due_days` | integer, 0 to 3650 | no |  | Due this many days after the date |
| `reference` | text, 1 to 100 characters | no |  | Purchase order or project reference |
| `currency` | text, 3 to 3 characters | no | `USD` | ISO currency code, like USD, EUR, GBP or INR |
| `tax_rate` | number, 0 to 100 | no | `0` | Tax percent applied to items without their own tax\_rate |
| `tax_label` | text, 1 to 40 characters | no | `Tax` | Name of the tax, like VAT or GST |
| `discount` | number, 0 to 100 | no | `0` | Discount percent on the subtotal |
| `discount_amount` | number, 0 to 1000000000000 | no |  | Fixed discount amount instead of a percent |
| `shipping` | number, 0 to 1000000000000 | no | `0` | Shipping charge |
| `paid` | number, 0 to 1000000000000 | no |  | Amount already paid |
| `notes` | text, 1 to 2000 characters | no |  | Notes shown under the items |
| `terms` | text, 1 to 2000 characters | no |  | Terms and conditions |
| `payment` | text, 1 to 2000 characters | no |  | Payment details such as bank account or payment link |
| `title` | text, 1 to 60 characters | no |  | Override the document title |
| `footer` | text, 1 to 200 characters | no |  | Footer line |
| `accent` | text, 3 to 7 characters | no | `#1f3a5f` | Accent color as hex |
| `logo` | path to an existing file | no |  | Logo image |
| `paper` | one of: a4, letter | no | `a4` | Paper size |
| `output` | output path | no |  | Output PDF file |

Writes files.

Aliases: `invoice-generator`, `receipt-generator`, `quote-generator`, `bill-generator`, `expense-report`, `packing-slip`, `invoice-hours`, `purchase-order`, `proforma-invoice`, `credit-note`.

## commission-calculator

Sales commission at a flat rate or in tiers, plus base pay

```bash
kimoyo commission-calculator --sales 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `sales` | number, 0 to 1000000000000 | yes |  | Total sales |
| `rate` | number, 0 to 100 | no |  | Flat commission percent (or give tiers) |
| `tiers` | text, 1 to 500 characters | no |  | Tiered rates like "10000:5, 50000:7, 10": 5% up to 10000, 7% up to 50000, 10% above |
| `base` | number, 0 to 1000000000000 | no | `0` | Base salary for the period |

Aliases: `sales-commission-calculator`.

## conversion-rate

Conversion rate from conversions and visitors, with cost per conversion

```bash
kimoyo conversion-rate --conversions 1 --visitors 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `conversions` | number, 0 to 10000000000000 | yes |  | Conversions (sales, sign-ups) |
| `visitors` | number, 0 to 10000000000000 | yes |  | Visitors, sessions or clicks |
| `cost` | number, 0 to 1000000000000 | no |  | Total cost, for cost per conversion |

Aliases: `conversion-rate-calculator`.

## cpc-calculator

Cost per click: give any two of cost, clicks and CPC to get the third

```bash
kimoyo cpc-calculator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `cost` | number, 0 to 1000000000000 | no |  | Total ad cost |
| `clicks` | number, 0 to 10000000000000 | no |  | Clicks |
| `cpc` | number, 0 to 1000000000000 | no |  | Cost per click |

Aliases: `cost-per-click`.

## cpm-calculator

Cost per thousand impressions: give any two of cost, impressions and CPM to get the third

```bash
kimoyo cpm-calculator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `cost` | number, 0 to 1000000000000 | no |  | Total campaign cost |
| `impressions` | number, 0 to 10000000000000 | no |  | Impressions |
| `cpm` | number, 0 to 1000000000000 | no |  | Cost per 1000 impressions |

Aliases: `cost-per-mille`.

## ctr-calculator

Click-through rate from clicks and impressions

```bash
kimoyo ctr-calculator --clicks 1 --impressions 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `clicks` | number, 0 to 10000000000000 | yes |  | Clicks |
| `impressions` | number, 0 to 10000000000000 | yes |  | Impressions |

Aliases: `click-through-rate`.

## freelance-rate-calculator

Hourly and day rate needed to reach a take-home income after expenses, taxes, time off and non-billable hours

```bash
kimoyo freelance-rate-calculator --income 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `income` | number, 0 to 1000000000000 | yes |  | Take-home income you want per year |
| `expenses` | number, 0 to 1000000000000 | no | `0` | Business expenses per year |
| `tax` | number, 0 to 90 | no | `25` | Tax rate on profit in percent |
| `hours_per_week` | number, 1 to 100 | no | `30` | Billable hours per week |
| `weeks_off` | number, 0 to 51 | no | `6` | Weeks off per year (holidays, sick days) |
| `profit` | number, 0 to 100 | no | `0` | Extra margin or savings buffer percent on top |

Aliases: `hourly-rate-calculator`.

## markup-calculator

Selling price from cost and a markup percent, or from a target margin

```bash
kimoyo markup-calculator --cost 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `cost` | number, 0 to 1000000000000 | yes |  | Cost of the item |
| `markup` | number, 0 to 100000 | no |  | Markup percent over cost (or give margin) |
| `margin` | number, 0 to 99.99 | no |  | Target gross margin percent of the price (or give markup) |

Aliases: `price-from-margin`.

## profit-margin

Profit, gross margin and markup from cost and selling price

```bash
kimoyo profit-margin --cost 1 --price 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `cost` | number, 0 to 1000000000000 | yes |  | Cost of the item |
| `price` | number, 0 to 1000000000000 | yes |  | Selling price (revenue) |

Aliases: `profit-margin-calculator`, `margin-calculator`.

## revenue-calculator

Revenue from price and units sold, with optional cost per unit for gross profit

```bash
kimoyo revenue-calculator --price 1 --units 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `price` | number, 0 to 1000000000000 | yes |  | Price per unit |
| `units` | number, 0 to 10000000000000 | yes |  | Units sold |
| `cost_per_unit` | number, 0 to 1000000000000 | no |  | Cost per unit, for gross profit |
| `discount` | number, 0 to 100 | no | `0` | Average discount percent |

Aliases: `sales-revenue-calculator`.

## roas-calculator

Return on ad spend, with break-even ROAS from your profit margin

```bash
kimoyo roas-calculator --revenue 1 --spend 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `revenue` | number, 0 to 1000000000000 | yes |  | Revenue from ads |
| `spend` | number, 0 to 1000000000000 | yes |  | Ad spend |
| `margin` | number, 0 to 100 | no |  | Profit margin percent, for break-even ROAS |

Aliases: `return-on-ad-spend`.

## roi-calculator

Return on investment, net gain and annualized ROI

```bash
kimoyo roi-calculator --invested 1 --returned 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `invested` | number, 0 to 1000000000000 | yes |  | Amount invested |
| `returned` | number, 0 to 1000000000000 | yes |  | Final value or amount returned |
| `years` | number, 0.01 to 1000 | no |  | Holding period in years, for annualized ROI |

Aliases: `return-on-investment`.

## salary-calculator

Convert pay between hourly, daily, weekly, biweekly, semimonthly, monthly and annual

```bash
kimoyo salary-calculator --amount 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `amount` | number, 0 to 1000000000000 | yes |  | Pay amount |
| `period` | one of: hourly, daily, weekly, biweekly, semimonthly, monthly, annual | no | `annual` | What the amount is per |
| `hours_per_week` | number, 1 to 168 | no | `40` | Hours worked per week |
| `days_per_week` | number, 1 to 7 | no | `5` | Days worked per week |
| `weeks_per_year` | number, 1 to 52.18 | no | `52` | Paid weeks per year |

Aliases: `hourly-to-salary`, `salary-to-hourly`, `wage-calculator`.

## signature-extractor

Lift a handwritten signature off a photo or scan onto a transparent background, cropped tight

```bash
kimoyo signature-extractor <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `threshold` | integer, 1 to 254 | no |  | Brightness below which a pixel counts as ink (default: automatic) |
| `color` | text, 1 to 32 characters | no |  | Recolor the ink, for example #000000 or #1a3a8f (default: keep the ink's own color) |
| `padding` | integer, 0 to 500 | no | `12` | Transparent margin kept around the signature in pixels |
| `no_trim` | boolean | no | `false` | Keep the full canvas instead of cropping to the signature |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |

Writes files.

## vat-calculator

Add VAT, GST or sales tax to a net price, or remove it from a gross price

```bash
kimoyo vat-calculator --amount 1 --rate 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `amount` | number, 0 to 1000000000000 | yes |  | Price |
| `rate` | number, 0 to 100 | yes |  | Tax rate in percent |
| `mode` | one of: add, remove | no | `add` | add: amount is before tax; remove: amount already includes tax |

Aliases: `gst-calculator`, `sales-tax-calculator`, `tax-calculator`, `reverse-vat`.
