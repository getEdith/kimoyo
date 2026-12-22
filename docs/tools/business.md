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

EAN-13 with its check digit:

```bash
kimoyo barcode-generator 590123412345 --symbology ean13 -o out/ean.png
```

Code 128 as SVG:

```bash
kimoyo barcode-generator KIMOYO-2026 -o out/code128.svg
```

UPC-A without text:

```bash
kimoyo barcode-generator 03600029145 --symbology upca --module 2 --height 80 --no-text -o out/upc.png
```

Over MCP (`run_tool`):

```json
{
  "name": "barcode-generator",
  "arguments": {
    "data": "590123412345",
    "symbology": "ean13",
    "output": "out/ean.png"
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `ean-barcode`, `upc-barcode`, `code128-barcode`.

## break-even-calculator

Units and revenue needed to break even, contribution margin, and units for a target profit

Units to break even:

```bash
kimoyo break-even-calculator --fixed-costs 10000 --price 50 --variable-cost 30
```

Units for a profit target:

```bash
kimoyo break-even-calculator --fixed-costs 10000 --price 50 --variable-cost 30 --target-profit 5000
```

Over MCP (`run_tool`):

```json
{
  "name": "break-even-calculator",
  "arguments": {
    "fixed_costs": 10000,
    "price": 50,
    "variable_cost": 30
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `fixed_costs` | number, 0 to 1000000000000 | yes |  | Total fixed costs for the period |
| `price` | number, 0 to 1000000000000 | yes |  | Selling price per unit |
| `variable_cost` | number, 0 to 1000000000000 | yes |  | Variable cost per unit |
| `target_profit` | number, 0 to 1000000000000 | no | `0` | Profit you want on top of breaking even |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `break-even-point`.

## business-document

Create a professional invoice, receipt, quote, bill, expense report, packing slip, purchase order, proforma or credit note as PDF

Invoice with tax and due date:

```bash
kimoyo business-document --seller '{"name":"Acme Studio","address":"1 Main St\nSpringfield","email":"billing@acme.test"}' --client '{"name":"Globex Corp"}' --items '[{"description":"Design work","quantity":10,"unit_price":120},{"description":"Hosting","quantity":1,"unit_price":30}]' --number INV-1001 --date 2026-12-01 --due-days 30 --tax-rate 10 -o out/invoice.pdf
```

Paid receipt in euros:

```bash
kimoyo business-document --kind receipt --seller '{"name":"Corner Cafe"}' --client '{"name":"Walk-in customer"}' --items '[{"description":"Coffee","quantity":2,"unit_price":3.5}]' --number R-42 --date 2026-12-06 --currency EUR --paid 7 --logo logo.png -o out/receipt.pdf
```

Hourly invoice from a timesheet:

```bash
kimoyo business-document --kind timesheet --seller '{"name":"Jo Freelancer"}' --client '{"name":"Initech"}' --items '[{"description":"Backend work","hours":12.5,"rate":95,"date":"2026-11-03"}]' --number TS-7 --date 2026-12-01 -o out/hours.pdf
```

Over MCP (`run_tool`):

```json
{
  "name": "business-document",
  "arguments": {
    "seller": {
      "name": "Acme Studio",
      "address": "1 Main St\nSpringfield",
      "email": "billing@acme.test"
    },
    "client": {
      "name": "Globex Corp"
    },
    "items": [
      {
        "description": "Design work",
        "quantity": 10,
        "unit_price": 120
      },
      {
        "description": "Hosting",
        "quantity": 1,
        "unit_price": 30
      }
    ],
    "number": "INV-1001",
    "date": "2026-12-01",
    "due_days": 30,
    "tax_rate": 10,
    "output": "out/invoice.pdf"
  }
}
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
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

Aliases: `invoice-generator`, `receipt-generator`, `quote-generator`, `bill-generator`, `expense-report`, `packing-slip`, `invoice-hours`, `purchase-order`, `proforma-invoice`, `credit-note`.

## commission-calculator

Sales commission at a flat rate or in tiers, plus base pay

Tiered commission with base pay:

```bash
kimoyo commission-calculator --sales 80000 --tiers '10000:5, 50000:7, 10' --base 2000
```

Flat 4% commission:

```bash
kimoyo commission-calculator --sales 50000 --rate 4 --base 3000
```

Over MCP (`run_tool`):

```json
{
  "name": "commission-calculator",
  "arguments": {
    "sales": 80000,
    "tiers": "10000:5, 50000:7, 10",
    "base": 2000
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `sales` | number, 0 to 1000000000000 | yes |  | Total sales |
| `rate` | number, 0 to 100 | no |  | Flat commission percent (or give tiers) |
| `tiers` | text, 1 to 500 characters | no |  | Tiered rates like "10000:5, 50000:7, 10": 5% up to 10000, 7% up to 50000, 10% above |
| `base` | number, 0 to 1000000000000 | no | `0` | Base salary for the period |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `sales-commission-calculator`.

## conversion-rate

Conversion rate from conversions and visitors, with cost per conversion

Landing page conversions:

```bash
kimoyo conversion-rate --conversions 45 --visitors 1500 --cost 900
```

Over MCP (`run_tool`):

```json
{
  "name": "conversion-rate",
  "arguments": {
    "conversions": 45,
    "visitors": 1500,
    "cost": 900
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `conversions` | number, 0 to 10000000000000 | yes |  | Conversions (sales, sign-ups) |
| `visitors` | number, 0 to 10000000000000 | yes |  | Visitors, sessions or clicks |
| `cost` | number, 0 to 1000000000000 | no |  | Total cost, for cost per conversion |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `conversion-rate-calculator`.

## cpc-calculator

Cost per click: give any two of cost, clicks and CPC to get the third

CPC from cost and clicks:

```bash
kimoyo cpc-calculator --cost 300 --clicks 600
```

Clicks a budget buys:

```bash
kimoyo cpc-calculator --cost 1500 --cpc 0.75
```

Over MCP (`run_tool`):

```json
{
  "name": "cpc-calculator",
  "arguments": {
    "cost": 300,
    "clicks": 600
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `cost` | number, 0 to 1000000000000 | no |  | Total ad cost |
| `clicks` | number, 0 to 10000000000000 | no |  | Clicks |
| `cpc` | number, 0 to 1000000000000 | no |  | Cost per click |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `cost-per-click`.

## cpm-calculator

Cost per thousand impressions: give any two of cost, impressions and CPM to get the third

CPM from cost and impressions:

```bash
kimoyo cpm-calculator --cost 500 --impressions 200000
```

Impressions a budget buys:

```bash
kimoyo cpm-calculator --cost 1000 --cpm 5
```

Over MCP (`run_tool`):

```json
{
  "name": "cpm-calculator",
  "arguments": {
    "cost": 500,
    "impressions": 200000
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `cost` | number, 0 to 1000000000000 | no |  | Total campaign cost |
| `impressions` | number, 0 to 10000000000000 | no |  | Impressions |
| `cpm` | number, 0 to 1000000000000 | no |  | Cost per 1000 impressions |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `cost-per-mille`.

## ctr-calculator

Click-through rate from clicks and impressions

CTR of an ad:

```bash
kimoyo ctr-calculator --clicks 250 --impressions 10000
```

Over MCP (`run_tool`):

```json
{
  "name": "ctr-calculator",
  "arguments": {
    "clicks": 250,
    "impressions": 10000
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `clicks` | number, 0 to 10000000000000 | yes |  | Clicks |
| `impressions` | number, 0 to 10000000000000 | yes |  | Impressions |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `click-through-rate`.

## freelance-rate-calculator

Hourly and day rate needed to reach a take-home income after expenses, taxes, time off and non-billable hours

Rate for an 80k take-home:

```bash
kimoyo freelance-rate-calculator --income 80000 --expenses 10000
```

Part-time with a buffer:

```bash
kimoyo freelance-rate-calculator --income 60000 --tax 30 --hours-per-week 25 --weeks-off 8 --profit 10
```

Over MCP (`run_tool`):

```json
{
  "name": "freelance-rate-calculator",
  "arguments": {
    "income": 80000,
    "expenses": 10000
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `income` | number, 0 to 1000000000000 | yes |  | Take-home income you want per year |
| `expenses` | number, 0 to 1000000000000 | no | `0` | Business expenses per year |
| `tax` | number, 0 to 90 | no | `25` | Tax rate on profit in percent |
| `hours_per_week` | number, 1 to 100 | no | `30` | Billable hours per week |
| `weeks_off` | number, 0 to 51 | no | `6` | Weeks off per year (holidays, sick days) |
| `profit` | number, 0 to 100 | no | `0` | Extra margin or savings buffer percent on top |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `hourly-rate-calculator`.

## markup-calculator

Selling price from cost and a markup percent, or from a target margin

Price from a 50% markup:

```bash
kimoyo markup-calculator --cost 40 --markup 50
```

Price for a 60% margin:

```bash
kimoyo markup-calculator --cost 40 --margin 60
```

Over MCP (`run_tool`):

```json
{
  "name": "markup-calculator",
  "arguments": {
    "cost": 40,
    "markup": 50
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `cost` | number, 0 to 1000000000000 | yes |  | Cost of the item |
| `markup` | number, 0 to 100000 | no |  | Markup percent over cost (or give margin) |
| `margin` | number, 0 to 99.99 | no |  | Target gross margin percent of the price (or give markup) |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `price-from-margin`.

## profit-margin

Profit, gross margin and markup from cost and selling price

Margin on a sale:

```bash
kimoyo profit-margin --cost 60 --price 100
```

Markup when cost is 25:

```bash
kimoyo profit-margin --cost 25 --price 40
```

Over MCP (`run_tool`):

```json
{
  "name": "profit-margin",
  "arguments": {
    "cost": 60,
    "price": 100
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `cost` | number, 0 to 1000000000000 | yes |  | Cost of the item |
| `price` | number, 0 to 1000000000000 | yes |  | Selling price (revenue) |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `profit-margin-calculator`, `margin-calculator`.

## revenue-calculator

Revenue from price and units sold, with optional cost per unit for gross profit

Revenue and gross profit:

```bash
kimoyo revenue-calculator --price 25 --units 1200 --cost-per-unit 10 --discount 5
```

Revenue only:

```bash
kimoyo revenue-calculator --price 19.99 --units 350
```

Over MCP (`run_tool`):

```json
{
  "name": "revenue-calculator",
  "arguments": {
    "price": 25,
    "units": 1200,
    "cost_per_unit": 10,
    "discount": 5
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `price` | number, 0 to 1000000000000 | yes |  | Price per unit |
| `units` | number, 0 to 10000000000000 | yes |  | Units sold |
| `cost_per_unit` | number, 0 to 1000000000000 | no |  | Cost per unit, for gross profit |
| `discount` | number, 0 to 100 | no | `0` | Average discount percent |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `sales-revenue-calculator`.

## roas-calculator

Return on ad spend, with break-even ROAS from your profit margin

ROAS with break-even:

```bash
kimoyo roas-calculator --revenue 5000 --spend 1000 --margin 40
```

Over MCP (`run_tool`):

```json
{
  "name": "roas-calculator",
  "arguments": {
    "revenue": 5000,
    "spend": 1000,
    "margin": 40
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `revenue` | number, 0 to 1000000000000 | yes |  | Revenue from ads |
| `spend` | number, 0 to 1000000000000 | yes |  | Ad spend |
| `margin` | number, 0 to 100 | no |  | Profit margin percent, for break-even ROAS |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `return-on-ad-spend`.

## roi-calculator

Return on investment, net gain and annualized ROI

ROI over three years:

```bash
kimoyo roi-calculator --invested 10000 --returned 15000 --years 3
```

ROI of a loss:

```bash
kimoyo roi-calculator --invested 2000 --returned 1500
```

Over MCP (`run_tool`):

```json
{
  "name": "roi-calculator",
  "arguments": {
    "invested": 10000,
    "returned": 15000,
    "years": 3
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `invested` | number, 0 to 1000000000000 | yes |  | Amount invested |
| `returned` | number, 0 to 1000000000000 | yes |  | Final value or amount returned |
| `years` | number, 0.01 to 1000 | no |  | Holding period in years, for annualized ROI |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `return-on-investment`.

## salary-calculator

Convert pay between hourly, daily, weekly, biweekly, semimonthly, monthly and annual

Hourly to annual:

```bash
kimoyo salary-calculator --amount 30 --period hourly
```

Annual to hourly:

```bash
kimoyo salary-calculator --amount 85000
```

Over MCP (`run_tool`):

```json
{
  "name": "salary-calculator",
  "arguments": {
    "amount": 30,
    "period": "hourly"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `amount` | number, 0 to 1000000000000 | yes |  | Pay amount |
| `period` | one of: hourly, daily, weekly, biweekly, semimonthly, monthly, annual | no | `annual` | What the amount is per |
| `hours_per_week` | number, 1 to 168 | no | `40` | Hours worked per week |
| `days_per_week` | number, 1 to 7 | no | `5` | Days worked per week |
| `weeks_per_year` | number, 1 to 52.18 | no | `52` | Paid weeks per year |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `hourly-to-salary`, `salary-to-hourly`, `wage-calculator`.

## signature-extractor

Lift a handwritten signature off a photo or scan onto a transparent background, cropped tight

Lift a signature off paper:

```bash
kimoyo signature-extractor signature.png -o out/signature.png
```

Recolor the ink blue:

```bash
kimoyo signature-extractor signature.png --color '#1a3a8f' --padding 4 -o out/blue.png
```

Over MCP (`run_tool`):

```json
{
  "name": "signature-extractor",
  "arguments": {
    "input": [
      "signature.png"
    ],
    "output": "out/signature.png"
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 1000 paths to existing files | yes |  | One or more image files |
| `threshold` | integer, 1 to 254 | no |  | Brightness below which a pixel counts as ink (default: automatic) |
| `color` | text, 1 to 32 characters | no |  | Recolor the ink, for example #000000 or #1a3a8f (default: keep the ink's own color) |
| `padding` | integer, 0 to 500 | no | `12` | Transparent margin kept around the signature in pixels |
| `no_trim` | boolean | no | `false` | Keep the full canvas instead of cropping to the signature |
| `output` | output path | no |  | Output file, or a folder when several inputs are given |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Writes files.

## vat-calculator

Add VAT, GST or sales tax to a net price, or remove it from a gross price

Add 20% VAT:

```bash
kimoyo vat-calculator --amount 100 --rate 20
```

Remove 18% GST from a gross price:

```bash
kimoyo vat-calculator --amount 118 --rate 18 --mode remove
```

Over MCP (`run_tool`):

```json
{
  "name": "vat-calculator",
  "arguments": {
    "amount": 100,
    "rate": 20
  }
}
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `amount` | number, 0 to 1000000000000 | yes |  | Price |
| `rate` | number, 0 to 100 | yes |  | Tax rate in percent |
| `mode` | one of: add, remove | no | `add` | add: amount is before tax; remove: amount already includes tax |
| `output` | output path | no |  | Save the result to this file instead of returning it inline; a .json name saves the structured result |
| `overwrite` | boolean | no | `false` | Replace `output` when it already exists, including when it is the input file |

Aliases: `gst-calculator`, `sales-tax-calculator`, `tax-calculator`, `reverse-vat`.
