# Calculators and converters

55 tools.

- [`add-days`](#add-days): Add or subtract years, months, weeks, days, hours and minutes to a date
- [`age-calculator`](#age-calculator): Exact age in years, months and days, totals in months, weeks and days, and the next birthday
- [`amount-in-words`](#amount-in-words): Write a money amount in words for cheques and invoices, in many currencies with international or Indian grouping
- [`aspect-ratio`](#aspect-ratio): Simplify width x height to an aspect ratio, find the nearest standard ratio, and solve a new width or height
- [`average-calculator`](#average-calculator): Mean, median, mode, range, sum, standard deviation, variance, geometric and harmonic mean of a list of numbers
- [`bmi-calculator`](#bmi-calculator): Body mass index with the WHO category and the healthy weight range for your height
- [`cagr-calculator`](#cagr-calculator): Compound annual growth rate between a start and end value
- [`calorie-calculator`](#calorie-calculator): Daily calories with the Mifflin-St Jeor equation: BMR, maintenance (TDEE) and targets to lose or gain weight
- [`compound-interest`](#compound-interest): Compound interest with any compounding frequency and optional monthly contributions, with a yearly breakdown
- [`countdown-timer`](#countdown-timer): Time remaining until a date, or elapsed since it, in days, hours, minutes and seconds
- [`date-difference`](#date-difference): Time between two dates or date-times in years, months and days, plus total days, weeks, hours, minutes and weekdays
- [`dice-roller`](#dice-roller): Roll dice in standard notation (3d6+2, 2d20kh1, 4d6kh3, d%) or flip coins
- [`discount-calculator`](#discount-calculator): Sale price after one or more stacked percent discounts, with savings, effective discount and optional tax
- [`dpi-calculator`](#dpi-calculator): Pixel density (PPI) of a screen from its resolution and diagonal, or print size from pixels and DPI
- [`duration-calculator`](#duration-calculator): Add and subtract durations like 1h 30m + 2:20:00 - PT15M, multiply or divide them, and show the total in every unit
- [`electricity-cost-calculator`](#electricity-cost-calculator): Energy use and running cost of an appliance per day, month and year
- [`exponent-calculator`](#exponent-calculator): Raise a base to a power, exactly for whole numbers (big integers) and in floating point otherwise
- [`factorial-calculator`](#factorial-calculator): Exact factorial n! for n up to 20000, with digit count and trailing zeros
- [`fraction-calculator`](#fraction-calculator): Exact fraction arithmetic: add, subtract, multiply, divide and raise fractions, with the simplified fraction, mixed number and repeating decimal
- [`fuel-cost-calculator`](#fuel-cost-calculator): Fuel needed and trip cost from distance, fuel economy and fuel price, split between passengers
- [`gcd-lcm`](#gcd-lcm): Greatest common divisor and least common multiple of whole numbers
- [`inflation-calculator`](#inflation-calculator): What an amount will cost in the future and what it will be worth, at a given inflation rate
- [`iso-8601-formatter`](#iso-8601-formatter): Show a date-time as ISO 8601, RFC 3339, RFC 9557, RFC 2822, HTTP date, week date, ordinal date and Unix time
- [`loan-calculator`](#loan-calculator): Monthly payment (EMI), total interest and amortization schedule for a fixed-rate loan, with optional extra payments
- [`logarithm-calculator`](#logarithm-calculator): Logarithm of a number in any base, plus ln, log10 and log2
- [`modulo-calculator`](#modulo-calculator): Remainder and modulo of a division, with truncated, floored and Euclidean conventions
- [`mortgage-calculator`](#mortgage-calculator): Mortgage payment with down payment, property tax, insurance, HOA and PMI, total interest and a yearly or monthly amortization schedule
- [`number-to-words`](#number-to-words): Spell out a number in English words, including decimals, negatives, ordinals and numbers up to 66 digits
- [`pace-calculator`](#pace-calculator): Running pace, finish time or distance from the other two, with speed and race time predictions
- [`percentage-calculator`](#percentage-calculator): Work out X% of Y, X as a percent of Y, Y increased or decreased by X%, or the whole when X is P% of it
- [`percentage-change`](#percentage-change): Percent change and percent difference between an old and a new value
- [`prime-checker`](#prime-checker): Check whether a number is prime, factorize it, count divisors and find the next and previous primes
- [`proportion-calculator`](#proportion-calculator): Solve A/B = C/X for X (the rule of three)
- [`qr-generator`](#qr-generator): Make a QR code for text, a URL, Wi-Fi, a vCard contact, email, SMS or a phone number, as PNG, SVG, JPG or WebP
- [`qr-scanner`](#qr-scanner): Read QR codes from images
- [`quadratic-solver`](#quadratic-solver): Solve ax^2 + bx + c = 0 with real or complex roots, discriminant and vertex
- [`random-number`](#random-number): Secure random numbers in a range: integers or decimals, one or many, optionally unique and sorted
- [`random-picker`](#random-picker): Pick random winners from a list or shuffle it, using a secure random source
- [`ratio-calculator`](#ratio-calculator): Simplify a ratio A:B and scale it to a new A or B
- [`relative-time`](#relative-time): Describe a date relative to now (or another moment): 3 days ago, in 2 hours
- [`resolution-calculator`](#resolution-calculator): Megapixels, aspect ratio, standard name, print size and uncompressed size of a resolution, with optional scaling
- [`roman-numerals`](#roman-numerals): Convert numbers 1 to 3999 to Roman numerals and Roman numerals back to numbers
- [`rule-of-72`](#rule-of-72): Years to double money at a rate, or the rate needed to double in a number of years, with the exact answer
- [`savings-goal`](#savings-goal): Monthly saving needed to reach a goal by a deadline, or how long a monthly saving takes to reach it
- [`scientific-calculator`](#scientific-calculator): Evaluate math safely: + - \* / % ^ !, parentheses, sin cos tan and inverses, logs, roots, nCr, constants pi e tau phi, degrees or radians, and variables across lines
- [`simple-interest`](#simple-interest): Simple interest I = P x r x t and the final amount
- [`sip-calculator`](#sip-calculator): Future value of a monthly SIP (systematic investment plan) with optional yearly step-up
- [`timezone-converter`](#timezone-converter): Convert a date-time from one time zone to others (IANA zones, city names or offsets)
- [`tip-calculator`](#tip-calculator): Tip, total and each person's share of a bill
- [`unit-converter`](#unit-converter): Convert length, weight, temperature, speed, area, volume, data size (SI and IEC), time, pressure, energy, power, data rate, fuel economy, angle and frequency
- [`unit-price`](#unit-price): Compare unit prices to find the best deal; one item per line as `label: price / quantity`
- [`week-number`](#week-number): ISO 8601 week number and week-numbering year of a date, with the week's dates, day of year and US week number
- [`weighted-average`](#weighted-average): Weighted mean of values, for grades, prices or portfolio returns
- [`working-days`](#working-days): Count business days between dates, skipping weekends and holidays, or add a number of working days to a date
- [`world-clock`](#world-clock): Current time (or any moment) in major cities or the zones you choose

## add-days

Add or subtract years, months, weeks, days, hours and minutes to a date

```bash
kimoyo add-days
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `date` | text, 1 to 100 characters | no | `today` | Date or date-time: 2026-12-06, 2026-12-06 14:30, an RFC 3339 or RFC 9557 timestamp, Dec 6 2026, a Unix timestamp, now, today, tomorrow or yesterday |
| `years` | integer, -1000 to 1000 | no | `0` | Years to add (negative subtracts) |
| `months` | integer, -12000 to 12000 | no | `0` | Months to add |
| `weeks` | integer, -52000 to 52000 | no | `0` | Weeks to add |
| `days` | integer, -365000 to 365000 | no | `0` | Days to add |
| `hours` | integer, -8760000 to 8760000 | no | `0` | Hours to add |
| `minutes` | integer, -525600000 to 525600000 | no | `0` | Minutes to add |
| `timezone` | text, 1 to 64 characters | no |  | IANA time zone such as Europe/London, a city like Tokyo, or an offset like +05:30; defaults to this computer's zone |

Aliases: `date-calculator`, `add-subtract-days`, `date-add`.

## age-calculator

Exact age in years, months and days, totals in months, weeks and days, and the next birthday

```bash
kimoyo age-calculator "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `birth` | text, 1 to 100 characters | yes |  | Date of birth, e.g. 1990-05-17 |
| `at` | text, 1 to 100 characters | no | `today` | Date to measure the age at |
| `timezone` | text, 1 to 64 characters | no |  | IANA time zone such as Europe/London, a city like Tokyo, or an offset like +05:30; defaults to this computer's zone |

Aliases: `birthday-calculator`.

## amount-in-words

Write a money amount in words for cheques and invoices, in many currencies with international or Indian grouping

```bash
kimoyo amount-in-words "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `amount` | text, 1 to 60 characters | yes |  | Amount such as 1234.50; commas are ignored |
| `currency` | one of: usd, eur, gbp, inr, cad, aud, nzd, sgd, chf, jpy, cny, aed, zar, mxn, brl, pkr, none | no | `usd` | Currency |
| `style` | one of: words, cheque | no | `words` | words: ... Dollars and Fifty Cents; cheque: ... and 50/100 dollars |
| `system` | one of: auto, international, indian | no | `auto` | Grouping; auto uses lakh and crore for INR and PKR |
| `only` | boolean | no | `false` | End with "Only", as cheques often do |

Aliases: `check-writer`, `cheque-amount-in-words`, `currency-to-words`.

## aspect-ratio

Simplify width x height to an aspect ratio, find the nearest standard ratio, and solve a new width or height

```bash
kimoyo aspect-ratio --width 1 --height 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `width` | integer, 1 to 1000000 | yes |  | Width in pixels or any unit |
| `height` | integer, 1 to 1000000 | yes |  | Height |
| `new_width` | number, 0.001 to 10000000 | no |  | Resize to this width and solve the height |
| `new_height` | number, 0.001 to 10000000 | no |  | Resize to this height and solve the width |

Aliases: `aspect-ratio-calculator`, `image-aspect-ratio`.

## average-calculator

Mean, median, mode, range, sum, standard deviation, variance, geometric and harmonic mean of a list of numbers

```bash
kimoyo average-calculator "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `values` or `values_file` | text, 1 to 1000000 characters | yes |  | Numbers separated by commas, spaces or new lines |

Aliases: `mean-median-mode`.

## bmi-calculator

Body mass index with the WHO category and the healthy weight range for your height

```bash
kimoyo bmi-calculator --weight 1 --height 10
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `weight` | number, 1 to 1500 | yes |  | Body weight in kg (metric) or lb (imperial) |
| `height` | number, 10 to 300 | yes |  | Height in cm (metric) or inches (imperial) |
| `units` | one of: metric, imperial | no | `metric` | Unit system |

Aliases: `body-mass-index`.

## cagr-calculator

Compound annual growth rate between a start and end value

```bash
kimoyo cagr-calculator --start 1 --end 1 --years 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `start` | number, 0 to 1000000000000 | yes |  | Starting value (greater than zero) |
| `end` | number, 0 to 1000000000000 | yes |  | Ending value |
| `years` | number, 0.01 to 1000 | yes |  | Number of years |

Aliases: `cagr`.

## calorie-calculator

Daily calories with the Mifflin-St Jeor equation: BMR, maintenance (TDEE) and targets to lose or gain weight

```bash
kimoyo calorie-calculator --sex male --age 15 --weight 20 --height 30
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `sex` | one of: male, female | yes |  | Sex used by the equation |
| `age` | integer, 15 to 100 | yes |  | Age in years |
| `weight` | number, 20 to 1000 | yes |  | Weight in kg (metric) or lb (imperial) |
| `height` | number, 30 to 280 | yes |  | Height in cm (metric) or inches (imperial) |
| `units` | one of: metric, imperial | no | `metric` | Unit system |
| `activity` | one of: sedentary, light, moderate, active, very-active | no | `sedentary` | Activity level |

Aliases: `tdee-calculator`, `bmr-calculator`.

## compound-interest

Compound interest with any compounding frequency and optional monthly contributions, with a yearly breakdown

```bash
kimoyo compound-interest --principal 1 --rate 1 --years 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `principal` | number, 0 to 1000000000000 | yes |  | Starting amount |
| `rate` | number, 0 to 100 | yes |  | Annual interest rate in percent |
| `years` | number, 0.08 to 100 | yes |  | Time in years |
| `compounding` | one of: annually, semiannually, quarterly, monthly, weekly, daily, continuously | no | `monthly` | How often interest is added |
| `contribution` | number, 0 to 10000000000 | no | `0` | Amount added at the end of every month |

Aliases: `compound-interest-calculator`, `investment-calculator`.

## countdown-timer

Time remaining until a date, or elapsed since it, in days, hours, minutes and seconds

```bash
kimoyo countdown-timer "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `target` | text, 1 to 100 characters | yes |  | Date or date-time: 2026-12-06, 2026-12-06 14:30, an RFC 3339 or RFC 9557 timestamp, Dec 6 2026, a Unix timestamp, now, today, tomorrow or yesterday |
| `from` | text, 1 to 100 characters | no | `now` | Moment to count from |
| `timezone` | text, 1 to 64 characters | no |  | IANA time zone such as Europe/London, a city like Tokyo, or an offset like +05:30; defaults to this computer's zone |

Aliases: `days-until`, `days-since`, `countdown`.

## date-difference

Time between two dates or date-times in years, months and days, plus total days, weeks, hours, minutes and weekdays

```bash
kimoyo date-difference --from "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `from` | text, 1 to 100 characters | yes |  | Date or date-time: 2026-12-06, 2026-12-06 14:30, an RFC 3339 or RFC 9557 timestamp, Dec 6 2026, a Unix timestamp, now, today, tomorrow or yesterday |
| `to` | text, 1 to 100 characters | no | `now` | Date or date-time: 2026-12-06, 2026-12-06 14:30, an RFC 3339 or RFC 9557 timestamp, Dec 6 2026, a Unix timestamp, now, today, tomorrow or yesterday |
| `timezone` | text, 1 to 64 characters | no |  | IANA time zone such as Europe/London, a city like Tokyo, or an offset like +05:30; defaults to this computer's zone |

Aliases: `days-between-dates`, `date-duration`, `time-between-dates`.

## dice-roller

Roll dice in standard notation (3d6+2, 2d20kh1, 4d6kh3, d%) or flip coins

```bash
kimoyo dice-roller
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `notation` | text, 1 to 200 characters | no | `1d6` | Dice like 3d6+2, 1d20+1d4-1, 4d6kh3 (keep highest), 2d20kl1 (keep lowest), d% or coin |
| `times` | integer, 1 to 1000 | no | `1` | How many times to roll the whole notation (or coins to flip) |

Aliases: `roll-dice`, `coin-flip`, `coin-flipper`.

## discount-calculator

Sale price after one or more stacked percent discounts, with savings, effective discount and optional tax

```bash
kimoyo discount-calculator --price 1 --discounts "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `price` | number, 0 to 1000000000000 | yes |  | Original price |
| `discounts` | text, 1 to 200 characters | yes |  | Percent discounts applied one after another, e.g. "20, 10" |
| `tax` | number, 0 to 100 | no | `0` | Sales tax percent added after discounts |

Aliases: `sale-price-calculator`, `percent-off-calculator`.

## dpi-calculator

Pixel density (PPI) of a screen from its resolution and diagonal, or print size from pixels and DPI

```bash
kimoyo dpi-calculator --width 1 --height 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `width` | integer, 1 to 1000000 | yes |  | Width in pixels |
| `height` | integer, 1 to 1000000 | yes |  | Height in pixels |
| `diagonal` | number, 0.1 to 1000 | no |  | Screen diagonal in inches (or give dpi) |
| `dpi` | number, 1 to 10000 | no |  | Print resolution in dots per inch (or give diagonal) |

Aliases: `ppi-calculator`, `print-size-calculator`.

## duration-calculator

Add and subtract durations like 1h 30m + 2:20:00 - PT15M, multiply or divide them, and show the total in every unit

```bash
kimoyo duration-calculator "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `expression` | text, 1 to 2000 characters | yes |  | Durations joined by + or -: 1h 30m, 2:20:00 (h:mm:ss), 1:30 (h:mm), PT1H30M, 2 days; a term may end in \* n or / n |

Aliases: `time-calculator`, `hours-calculator`, `iso-8601-duration`.

## electricity-cost-calculator

Energy use and running cost of an appliance per day, month and year

```bash
kimoyo electricity-cost-calculator --watts 1 --rate 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `watts` | number, 0.01 to 10000000 | yes |  | Power draw in watts |
| `hours` | number, 0 to 24 | no | `24` | Hours used per day |
| `rate` | number, 0 to 100 | yes |  | Electricity price per kWh |
| `quantity` | integer, 1 to 100000 | no | `1` | Number of identical devices |

Aliases: `power-cost-calculator`, `energy-cost-calculator`.

## exponent-calculator

Raise a base to a power, exactly for whole numbers (big integers) and in floating point otherwise

```bash
kimoyo exponent-calculator --base 1 --exponent 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `base` | number, -1000000000000000 to 1000000000000000 | yes |  | Base |
| `exponent` | number, -1000000 to 1000000 | yes |  | Exponent |

Aliases: `power-calculator`, `exponents`.

## factorial-calculator

Exact factorial n! for n up to 20000, with digit count and trailing zeros

```bash
kimoyo factorial-calculator 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `n` | integer, 0 to 20000 | yes |  | Whole number |

Aliases: `factorial`.

## fraction-calculator

Exact fraction arithmetic: add, subtract, multiply, divide and raise fractions, with the simplified fraction, mixed number and repeating decimal

```bash
kimoyo fraction-calculator "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `expression` | text, 1 to 2000 characters | yes |  | Expression such as 1/2 + 3/4 \* (2/3)^2; decimals like 0.25 are exact |

Aliases: `fraction-simplifier`, `decimal-to-fraction`.

## fuel-cost-calculator

Fuel needed and trip cost from distance, fuel economy and fuel price, split between passengers

```bash
kimoyo fuel-cost-calculator --distance 1 --economy 1 --price 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `distance` | number, 0.01 to 10000000 | yes |  | Trip distance |
| `distance_unit` | one of: km, mi | no | `km` | Distance unit |
| `economy` | number, 0.1 to 1000 | yes |  | Fuel economy of the vehicle |
| `economy_unit` | one of: L/100km, km/L, mpg, mpg-uk | no | `L/100km` | Fuel economy unit |
| `price` | number, 0 to 10000 | yes |  | Fuel price per liter or gallon |
| `price_unit` | one of: liter, gallon, imp-gallon | no | `liter` | Volume the price is quoted per |
| `round_trip` | boolean | no | `false` | Double the distance for a return trip |
| `passengers` | integer, 1 to 100 | no | `1` | People sharing the cost |

Aliases: `trip-cost-calculator`, `gas-cost-calculator`.

## gcd-lcm

Greatest common divisor and least common multiple of whole numbers

```bash
kimoyo gcd-lcm "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `numbers` | text, 1 to 5000 characters | yes |  | Two or more whole numbers separated by commas or spaces |

Aliases: `gcd-calculator`, `lcm-calculator`, `hcf-calculator`.

## inflation-calculator

What an amount will cost in the future and what it will be worth, at a given inflation rate

```bash
kimoyo inflation-calculator --amount 1 --rate 1 --years 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `amount` | number, 0 to 1000000000000 | yes |  | Amount of money today |
| `rate` | number, -50 to 100 | yes |  | Annual inflation rate in percent (negative for deflation) |
| `years` | number, 0 to 200 | yes |  | Number of years |

Aliases: `purchasing-power-calculator`.

## iso-8601-formatter

Show a date-time as ISO 8601, RFC 3339, RFC 9557, RFC 2822, HTTP date, week date, ordinal date and Unix time

```bash
kimoyo iso-8601-formatter
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `date` | text, 1 to 100 characters | no | `now` | Date or date-time: 2026-12-06, 2026-12-06 14:30, an RFC 3339 or RFC 9557 timestamp, Dec 6 2026, a Unix timestamp, now, today, tomorrow or yesterday |
| `timezone` | text, 1 to 64 characters | no |  | IANA time zone such as Europe/London, a city like Tokyo, or an offset like +05:30; defaults to this computer's zone |

Aliases: `iso-date-formatter`, `date-format-converter`.

## loan-calculator

Monthly payment (EMI), total interest and amortization schedule for a fixed-rate loan, with optional extra payments

```bash
kimoyo loan-calculator --principal 1 --rate 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `principal` | number, 1 to 1000000000000 | yes |  | Loan amount |
| `rate` | number, 0 to 100 | yes |  | Annual interest rate in percent, e.g. 6.5 |
| `years` | number, 0.08 to 100 | no |  | Term in years (or give months) |
| `months` | integer, 1 to 1200 | no |  | Term in months (or give years) |
| `extra_payment` | number, 0 to 1000000000000 | no | `0` | Extra amount paid toward principal every month |
| `schedule` | one of: none, yearly, monthly | no | `none` | Amortization schedule to include |

Aliases: `emi-calculator`, `car-loan-calculator`, `personal-loan-calculator`, `amortization-calculator`.

## logarithm-calculator

Logarithm of a number in any base, plus ln, log10 and log2

```bash
kimoyo logarithm-calculator 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `value` | number, 0 to 1000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000 | yes |  | Positive number to take the logarithm of |
| `base` | number, 0 to 1000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000 | no | `10` | Logarithm base (positive, not 1) |

Aliases: `log-calculator`.

## modulo-calculator

Remainder and modulo of a division, with truncated, floored and Euclidean conventions

```bash
kimoyo modulo-calculator --a 1 --b 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `a` | integer, -1000000000000000000 to 1000000000000000000 | yes |  | Dividend |
| `b` | integer, -1000000000000000000 to 1000000000000000000 | yes |  | Divisor (not zero) |

Aliases: `mod-calculator`.

## mortgage-calculator

Mortgage payment with down payment, property tax, insurance, HOA and PMI, total interest and a yearly or monthly amortization schedule

```bash
kimoyo mortgage-calculator --price 1 --rate 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `price` | number, 1 to 1000000000000 | yes |  | Home price |
| `rate` | number, 0 to 100 | yes |  | Annual interest rate in percent |
| `years` | integer, 1 to 50 | no | `30` | Loan term in years |
| `down_payment` | number, 0 to 1000000000000 | no |  | Down payment amount (or give down\_percent) |
| `down_percent` | number, 0 to 100 | no |  | Down payment as a percent of the price; 20 when neither is given |
| `property_tax` | number, 0 to 20 | no | `0` | Property tax per year, percent of the price |
| `insurance` | number, 0 to 1000000000 | no | `0` | Home insurance per year |
| `hoa` | number, 0 to 100000000 | no | `0` | HOA or maintenance fees per month |
| `pmi` | number, 0 to 10 | no | `0` | PMI per year, percent of the loan, charged until the balance is 80% of the price |
| `extra_payment` | number, 0 to 1000000000000 | no | `0` | Extra principal paid every month |
| `schedule` | one of: none, yearly, monthly | no | `yearly` | Amortization schedule to include |

Aliases: `home-loan-calculator`, `mortgage-payment-calculator`.

## number-to-words

Spell out a number in English words, including decimals, negatives, ordinals and numbers up to 66 digits

```bash
kimoyo number-to-words "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `number` | text, 1 to 100 characters | yes |  | Number such as 1234567.89 or -42; commas are ignored |
| `system` | one of: international, indian | no | `international` | Grouping: international (million, billion) or indian (lakh, crore) |
| `case` | one of: lower, title, upper, sentence | no | `lower` | Letter case |
| `ordinal` | boolean | no | `false` | Write an ordinal (twenty-first) instead of a cardinal number |
| `and` | boolean | no | `false` | British style: one hundred and twenty-three |

Aliases: `number-speller`.

## pace-calculator

Running pace, finish time or distance from the other two, with speed and race time predictions

```bash
kimoyo pace-calculator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `distance` | number, 0.001 to 10000 | no |  | Distance (or leave out to solve it) |
| `unit` | one of: km, mi | no | `km` | Distance unit for distance and pace |
| `time` | text, 1 to 30 characters | no |  | Finish time like 1:45:00, 25:30 or 1h 5m (or leave out to solve it) |
| `pace` | text, 1 to 30 characters | no |  | Pace per unit like 5:30 (or leave out to solve it) |

Aliases: `running-pace-calculator`, `race-time-predictor`.

## percentage-calculator

Work out X% of Y, X as a percent of Y, Y increased or decreased by X%, or the whole when X is P% of it

```bash
kimoyo percentage-calculator --x 1 --y 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `mode` | one of: of, what-percent, increase, decrease, whole | no | `of` | of: X% of Y; what-percent: X is what % of Y; increase/decrease: Y changed by X%; whole: X is Y% of what |
| `x` | number, -1000000000000000 to 1000000000000000 | yes |  | First number (the percent for of/increase/decrease, the part for what-percent/whole) |
| `y` | number, -1000000000000000 to 1000000000000000 | yes |  | Second number (the base, or the percent for whole) |

Aliases: `percent-calculator`, `percent-of`, `what-percent`, `percentage-increase`, `percentage-decrease`.

## percentage-change

Percent change and percent difference between an old and a new value

```bash
kimoyo percentage-change --from 1 --to 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `from` | number, -1000000000000000 to 1000000000000000 | yes |  | Old value |
| `to` | number, -1000000000000000 to 1000000000000000 | yes |  | New value |

Aliases: `percent-change`, `percentage-difference`.

## prime-checker

Check whether a number is prime, factorize it, count divisors and find the next and previous primes

```bash
kimoyo prime-checker 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `number` | integer, 0 to 9223372036854775807 | yes |  | Whole number to check |

Aliases: `prime-factorization`, `next-prime`.

## proportion-calculator

Solve A/B = C/X for X (the rule of three)

```bash
kimoyo proportion-calculator --a 1 --b 1 --c 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `a` | number, -1000000000000000 to 1000000000000000 | yes |  | A in A/B = C/X |
| `b` | number, -1000000000000000 to 1000000000000000 | yes |  | B in A/B = C/X |
| `c` | number, -1000000000000000 to 1000000000000000 | yes |  | C in A/B = C/X |

Aliases: `rule-of-three`.

## qr-generator

Make a QR code for text, a URL, Wi-Fi, a vCard contact, email, SMS or a phone number, as PNG, SVG, JPG or WebP

```bash
kimoyo qr-generator
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `text` or `text_file` | text, 1 to 2900 characters | no |  | Text or URL to encode (for kind text or url) |
| `kind` | one of: text, url, wifi, vcard, email, sms, phone | no | `text` | What the code holds |
| `ssid` | text, 1 to 32 characters | no |  | Wi-Fi network name |
| `password` | text, 1 to 63 characters | no |  | Wi-Fi password |
| `security` | one of: wpa, wep, none | no | `wpa` | Wi-Fi security |
| `hidden` | boolean | no | `false` | The Wi-Fi network is hidden |
| `name` | text, 1 to 100 characters | no |  | Contact full name (vCard) |
| `org` | text, 1 to 100 characters | no |  | Company (vCard) |
| `job_title` | text, 1 to 100 characters | no |  | Job title (vCard) |
| `phone` | text, 3 to 32 characters | no |  | Phone number (vCard, SMS, phone) |
| `email` | text, 3 to 254 characters | no |  | Email address (vCard, email) |
| `website` | text, 3 to 300 characters | no |  | Website (vCard) |
| `address` | text, 1 to 300 characters | no |  | Street address (vCard) |
| `subject` | text, 1 to 200 characters | no |  | Email subject |
| `message` | text, 1 to 1000 characters | no |  | Email body or SMS text |
| `format` | one of: png, jpg, webp, svg | no |  | Image format (defaults to the output extension, else png) |
| `size` | integer, 64 to 4096 | no | `512` | Image width and height in pixels |
| `margin` | integer, 0 to 20 | no | `4` | Quiet zone around the code, in modules |
| `ecc` | one of: low, medium, quartile, high | no | `medium` | Error correction level |
| `fg` | text, 1 to 40 characters | no | `#000000` | Module color |
| `bg` | text, 1 to 40 characters | no | `#ffffff` | Background color (transparent allowed) |
| `output` | output path | no |  | Output image file |

Writes files.

Aliases: `qr-code`, `wifi-qr`, `vcard-qr`, `url-qr`.

## qr-scanner

Read QR codes from images

```bash
kimoyo qr-scanner <file>
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | 1 to 100 paths to existing files | yes |  | Images that contain QR codes |

Aliases: `qr-reader`, `qr-decoder`.

## quadratic-solver

Solve ax^2 + bx + c = 0 with real or complex roots, discriminant and vertex

```bash
kimoyo quadratic-solver --a 1 --b 1 --c 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `a` | number, -1000000000000 to 1000000000000 | yes |  | Coefficient of x^2 (not zero) |
| `b` | number, -1000000000000 to 1000000000000 | yes |  | Coefficient of x |
| `c` | number, -1000000000000 to 1000000000000 | yes |  | Constant term |

Aliases: `quadratic-equation-solver`.

## random-number

Secure random numbers in a range: integers or decimals, one or many, optionally unique and sorted

```bash
kimoyo random-number
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `min` | number, -1000000000000000 to 1000000000000000 | no | `1` | Smallest possible value |
| `max` | number, -1000000000000000 to 1000000000000000 | no | `100` | Largest possible value |
| `count` | integer, 1 to 10000 | no | `1` | How many numbers |
| `decimals` | integer, 0 to 10 | no | `0` | Decimal places; 0 gives whole numbers |
| `unique` | boolean | no | `false` | No repeated numbers |
| `sort` | boolean | no | `false` | Sort the results in ascending order |

Aliases: `random-number-generator`, `lottery-numbers`.

## random-picker

Pick random winners from a list or shuffle it, using a secure random source

```bash
kimoyo random-picker "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `items` or `items_file` | text, 1 to 1000000 characters | yes |  | Items, one per line (or separated by commas when on one line) |
| `mode` | one of: pick, shuffle, teams | no | `pick` | pick: choose winners without repeats; shuffle: reorder the whole list; teams: split into groups |
| `count` | integer, 1 to 10000 | no | `1` | Winners to pick, or number of teams |
| `keep_duplicates` | boolean | no | `false` | Treat repeated entries as separate tickets |

Aliases: `random-name-picker`, `raffle-picker`, `list-randomizer`, `team-generator`.

## ratio-calculator

Simplify a ratio A:B and scale it to a new A or B

```bash
kimoyo ratio-calculator --a 1 --b 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `a` | number, 0 to 1000000000000000 | yes |  | First term |
| `b` | number, 0 to 1000000000000000 | yes |  | Second term |
| `scale_a` | number, 0 to 1000000000000000 | no |  | Scale so the first term becomes this, and solve the second |
| `scale_b` | number, 0 to 1000000000000000 | no |  | Scale so the second term becomes this, and solve the first |

Aliases: `ratio-simplifier`.

## relative-time

Describe a date relative to now (or another moment): 3 days ago, in 2 hours

```bash
kimoyo relative-time "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `date` | text, 1 to 100 characters | yes |  | Date or date-time: 2026-12-06, 2026-12-06 14:30, an RFC 3339 or RFC 9557 timestamp, Dec 6 2026, a Unix timestamp, now, today, tomorrow or yesterday |
| `now` | text, 1 to 100 characters | no | `now` | Reference moment |
| `timezone` | text, 1 to 64 characters | no |  | IANA time zone such as Europe/London, a city like Tokyo, or an offset like +05:30; defaults to this computer's zone |

Aliases: `time-ago`.

## resolution-calculator

Megapixels, aspect ratio, standard name, print size and uncompressed size of a resolution, with optional scaling

```bash
kimoyo resolution-calculator --width 1 --height 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `width` | integer, 1 to 1000000 | yes |  | Width in pixels |
| `height` | integer, 1 to 1000000 | yes |  | Height in pixels |
| `scale` | number, 1 to 10000 | no |  | Scale both sides by this percent |
| `dpi` | integer, 1 to 10000 | no | `300` | Print resolution for the print size |

Aliases: `megapixel-calculator`, `screen-resolution-calculator`.

## roman-numerals

Convert numbers 1 to 3999 to Roman numerals and Roman numerals back to numbers

```bash
kimoyo roman-numerals "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `input` | text, 1 to 20 characters | yes |  | A number like 2026 or a numeral like MMXXVI |

Aliases: `roman-numeral-converter`, `roman-to-number`, `number-to-roman`.

## rule-of-72

Years to double money at a rate, or the rate needed to double in a number of years, with the exact answer

```bash
kimoyo rule-of-72
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `rate` | number, 0.01 to 1000 | no |  | Annual return in percent (or give years) |
| `years` | number, 0.01 to 1000 | no |  | Years to double (or give rate) |

Aliases: `doubling-time`.

## savings-goal

Monthly saving needed to reach a goal by a deadline, or how long a monthly saving takes to reach it

```bash
kimoyo savings-goal --goal 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `goal` | number, 1 to 1000000000000 | yes |  | Target amount |
| `current` | number, 0 to 1000000000000 | no | `0` | Amount already saved |
| `rate` | number, 0 to 100 | no | `0` | Annual interest rate in percent, compounded monthly |
| `years` | number, 0.08 to 100 | no |  | Deadline in years (or give monthly) |
| `monthly` | number, 0.01 to 10000000000 | no |  | Amount saved every month (or give years) |

Aliases: `savings-goal-calculator`.

## scientific-calculator

Evaluate math safely: + - \* / % ^ !, parentheses, sin cos tan and inverses, logs, roots, nCr, constants pi e tau phi, degrees or radians, and variables across lines

```bash
kimoyo scientific-calculator "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `expression` or `expression_file` | text, 1 to 10000 characters | yes |  | Expression such as 2^10 + sqrt(16) \* sin(30); separate several with ; or new lines and assign with x = ... |
| `angle` | one of: deg, rad, grad | no | `deg` | Angle unit for trigonometry |

Aliases: `scientific-calculator-pro`, `calculator`, `math-evaluator`.

## simple-interest

Simple interest I = P x r x t and the final amount

```bash
kimoyo simple-interest --principal 1 --rate 1 --years 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `principal` | number, 0 to 1000000000000 | yes |  | Principal amount |
| `rate` | number, 0 to 100 | yes |  | Annual interest rate in percent |
| `years` | number, 0 to 100 | yes |  | Time in years (use decimals for months, e.g. 0.5) |

Aliases: `simple-interest-calculator`.

## sip-calculator

Future value of a monthly SIP (systematic investment plan) with optional yearly step-up

```bash
kimoyo sip-calculator --monthly 1 --rate 1 --years 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `monthly` | number, 1 to 10000000000 | yes |  | Amount invested every month |
| `rate` | number, 0 to 100 | yes |  | Expected annual return in percent |
| `years` | integer, 1 to 60 | yes |  | Investment period in years |
| `step_up` | number, 0 to 100 | no | `0` | Increase the monthly amount by this percent every year |

Aliases: `mutual-fund-calculator`.

## timezone-converter

Convert a date-time from one time zone to others (IANA zones, city names or offsets)

```bash
kimoyo timezone-converter --to "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `time` | text, 1 to 100 characters | no | `now` | Date or date-time: 2026-12-06, 2026-12-06 14:30, an RFC 3339 or RFC 9557 timestamp, Dec 6 2026, a Unix timestamp, now, today, tomorrow or yesterday |
| `from` | text, 1 to 64 characters | no |  | Zone the time is in; defaults to this computer's zone |
| `to` | text, 1 to 2000 characters | yes |  | Target zones separated by commas, e.g. Asia/Tokyo, Europe/Berlin, UTC |

Aliases: `tz-converter`, `time-zone-converter`, `meeting-time-converter`.

## tip-calculator

Tip, total and each person's share of a bill

```bash
kimoyo tip-calculator --bill 1
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `bill` | number, 0 to 10000000000 | yes |  | Bill amount |
| `tip` | number, 0 to 100 | no | `15` | Tip percent |
| `people` | integer, 1 to 1000 | no | `1` | Number of people splitting |
| `round_up` | boolean | no | `false` | Round each person's share up to a whole amount |

Aliases: `split-bill`, `bill-splitter`.

## unit-converter

Convert length, weight, temperature, speed, area, volume, data size (SI and IEC), time, pressure, energy, power, data rate, fuel economy, angle and frequency

```bash
kimoyo unit-converter 1 --from "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `value` | number, -1000000000000000000 to 1000000000000000000 | yes |  | Amount to convert |
| `from` | text, 1 to 40 characters | yes |  | Unit to convert from, e.g. km, lb, F, GiB, mph, L/100km |
| `to` | text, 1 to 40 characters | no |  | Unit to convert to; leave out to see the value in every unit of that quantity |
| `quantity` | one of: auto, length, mass, temperature, speed, area, volume, data, time, pressure, energy, power, data-rate, fuel-economy, angle, frequency | no | `auto` | Kind of quantity; auto detects it from the units |

Aliases: `unit-convert`, `length-converter`, `distance-converter`, `weight-converter`, `mass-converter`, `temperature-converter`, `speed-converter`, `area-converter`, `volume-converter`, `bytes-converter`, `data-storage-converter`, `time-converter`, `pressure-converter`, `energy-converter`, `power-converter`, `data-rate-converter`, `bandwidth-converter`, `fuel-economy-converter`, `angle-converter`, `frequency-converter`.

## unit-price

Compare unit prices to find the best deal; one item per line as `label: price / quantity`

```bash
kimoyo unit-price "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `items` or `items_file` | text, 1 to 100000 characters | yes |  | Lines like `Small: 2.49 / 500` or `4.99/1200` |
| `per` | number, 0.0001 to 1000000000 | no | `1` | Show the price per this many units, e.g. 100 for per 100 g |

Aliases: `unit-price-calculator`, `price-per-unit`.

## week-number

ISO 8601 week number and week-numbering year of a date, with the week's dates, day of year and US week number

```bash
kimoyo week-number
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `date` | text, 1 to 100 characters | no | `today` | Date or date-time: 2026-12-06, 2026-12-06 14:30, an RFC 3339 or RFC 9557 timestamp, Dec 6 2026, a Unix timestamp, now, today, tomorrow or yesterday |
| `timezone` | text, 1 to 64 characters | no |  | IANA time zone such as Europe/London, a city like Tokyo, or an offset like +05:30; defaults to this computer's zone |

Aliases: `iso-week-number`, `what-week-is-it`.

## weighted-average

Weighted mean of values, for grades, prices or portfolio returns

```bash
kimoyo weighted-average "..." --weights "..."
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `values` | text, 1 to 20000 characters | yes |  | Values separated by commas or spaces |
| `weights` | text, 1 to 20000 characters | yes |  | Weights in the same order, as many as values |

Aliases: `weighted-average-calculator`.

## working-days

Count business days between dates, skipping weekends and holidays, or add a number of working days to a date

```bash
kimoyo working-days
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `start` | text, 1 to 100 characters | no | `today` | Date or date-time: 2026-12-06, 2026-12-06 14:30, an RFC 3339 or RFC 9557 timestamp, Dec 6 2026, a Unix timestamp, now, today, tomorrow or yesterday |
| `end` | text, 1 to 100 characters | no |  | End date, counted inclusively (or give add) |
| `add` | integer, -100000 to 100000 | no |  | Working days to add to start; negative goes back (or give end) |
| `holidays` | text, 1 to 20000 characters | no |  | Holiday dates to skip, separated by commas or spaces, e.g. 2026-12-25, 2027-01-01 |
| `weekend` | one of: sat-sun, fri-sat, sun, sat, none | no | `sat-sun` | Which days are the weekend |

Aliases: `business-days-calculator`, `workday-calculator`.

## world-clock

Current time (or any moment) in major cities or the zones you choose

```bash
kimoyo world-clock
```

| Argument | Type | Required | Default | Description |
| --- | --- | --- | --- | --- |
| `zones` | text, 1 to 2000 characters | no |  | Zones separated by commas; defaults to major cities |
| `at` | text, 1 to 100 characters | no | `now` | Moment to show |

Aliases: `world-time`.
