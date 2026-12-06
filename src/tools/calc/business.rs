use anyhow::Result;
use serde_json::{Value, json};

use super::{bad, clean, money, num, one_of, parse_number, pct, report, table};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, float, short};
use crate::{aliases, examples, params};

const AMOUNT: f64 = 1e12;
const COUNT: f64 = 1e13;

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "vat-calculator",
            Category::Business,
            "Add VAT, GST or sales tax to a net price, or remove it from a gross price",
            params![
                float("amount", "Price", 0.0, AMOUNT),
                float("rate", "Tax rate in percent", 0.0, 100.0),
                choice("mode", "add: amount is before tax; remove: amount already includes tax", &["add", "remove"]).default("add"),
            ],
            vat,
        )
        .examples(examples![
            example("Add 20% VAT", r##"{"amount":100,"rate":20}"##).expect("Gross (with tax):  120.00"),
            example("Remove 18% GST from a gross price", r##"{"amount":118,"rate":18,"mode":"remove"}"##).expect("Net (before tax):  100.00"),
        ])
        .aliases(aliases![
            alias("gst-calculator", "Add or remove GST"),
            alias("sales-tax-calculator", "Price with sales tax"),
            alias("tax-calculator", "Add or remove a percentage tax"),
            alias("reverse-vat", "Remove VAT from a gross price").preset(&[("mode", "remove")]),
        ]),
        Tool::new(
            "profit-margin",
            Category::Business,
            "Profit, gross margin and markup from cost and selling price",
            params![
                float("cost", "Cost of the item", 0.0, AMOUNT),
                float("price", "Selling price (revenue)", 0.0, AMOUNT),
            ],
            profit_margin,
        )
        .examples(examples![
            example("Margin on a sale", r##"{"cost":60,"price":100}"##).expect("Gross margin:  40%"),
            example("Markup when cost is 25", r##"{"cost":25,"price":40}"##).expect("Markup:        60%"),
        ])
        .aliases(aliases![
            alias("profit-margin-calculator", "Margin from cost and price"),
            alias("margin-calculator", "Gross margin and markup"),
        ]),
        Tool::new(
            "markup-calculator",
            Category::Business,
            "Selling price from cost and a markup percent, or from a target margin",
            params![
                float("cost", "Cost of the item", 0.0, AMOUNT),
                float("markup", "Markup percent over cost (or give margin)", 0.0, 100_000.0).optional(),
                float("margin", "Target gross margin percent of the price (or give markup)", 0.0, 99.99).optional(),
            ],
            markup,
        )
        .examples(examples![
            example("Price from a 50% markup", r##"{"cost":40,"markup":50}"##).expect("Selling price:  60.00"),
            example("Price for a 60% margin", r##"{"cost":40,"margin":60}"##).expect("Selling price:  100.00"),
        ])
        .aliases(aliases![alias("price-from-margin", "Selling price for a target margin")]),
        Tool::new(
            "break-even-calculator",
            Category::Business,
            "Units and revenue needed to break even, contribution margin, and units for a target profit",
            params![
                float("fixed_costs", "Total fixed costs for the period", 0.0, AMOUNT),
                float("price", "Selling price per unit", 0.0, AMOUNT),
                float("variable_cost", "Variable cost per unit", 0.0, AMOUNT),
                float("target_profit", "Profit you want on top of breaking even", 0.0, AMOUNT).default("0"),
            ],
            break_even,
        )
        .examples(examples![
            example("Units to break even", r##"{"fixed_costs":10000,"price":50,"variable_cost":30}"##).expect("500 (exactly 500)"),
            example("Units for a profit target", r##"{"fixed_costs":10000,"price":50,"variable_cost":30,"target_profit":5000}"##).expect("37,500.00"),
        ])
        .aliases(aliases![alias("break-even-point", "Break-even units and revenue")]),
        Tool::new(
            "revenue-calculator",
            Category::Business,
            "Revenue from price and units sold, with optional cost per unit for gross profit",
            params![
                float("price", "Price per unit", 0.0, AMOUNT),
                float("units", "Units sold", 0.0, COUNT),
                float("cost_per_unit", "Cost per unit, for gross profit", 0.0, AMOUNT).optional(),
                float("discount", "Average discount percent", 0.0, 100.0).default("0"),
            ],
            revenue,
        )
        .examples(examples![
            example("Revenue and gross profit", r##"{"price":25,"units":1200,"cost_per_unit":10,"discount":5}"##).expect("Gross profit:   16,500.00"),
            example("Revenue only", r##"{"price":19.99,"units":350}"##).expect("6,996.50"),
        ])
        .aliases(aliases![alias("sales-revenue-calculator", "Revenue from units and price")]),
        Tool::new(
            "commission-calculator",
            Category::Business,
            "Sales commission at a flat rate or in tiers, plus base pay",
            params![
                float("sales", "Total sales", 0.0, AMOUNT),
                float("rate", "Flat commission percent (or give tiers)", 0.0, 100.0).optional(),
                short("tiers", "Tiered rates like \"10000:5, 50000:7, 10\": 5% up to 10000, 7% up to 50000, 10% above").len(1, 500).optional(),
                float("base", "Base salary for the period", 0.0, AMOUNT).default("0"),
            ],
            commission,
        )
        .examples(examples![
            example("Tiered commission with base pay", r##"{"sales":80000,"tiers":"10000:5, 50000:7, 10","base":2000}"##).expect("Total earnings:  8,300.00"),
            example("Flat 4% commission", r##"{"sales":50000,"rate":4,"base":3000}"##).expect("Total earnings:  5,000.00"),
        ])
        .aliases(aliases![alias("sales-commission-calculator", "Commission on sales")]),
        Tool::new(
            "salary-calculator",
            Category::Business,
            "Convert pay between hourly, daily, weekly, biweekly, semimonthly, monthly and annual",
            params![
                float("amount", "Pay amount", 0.0, AMOUNT),
                choice("period", "What the amount is per", &["hourly", "daily", "weekly", "biweekly", "semimonthly", "monthly", "annual"]).default("annual"),
                float("hours_per_week", "Hours worked per week", 1.0, 168.0).default("40"),
                float("days_per_week", "Days worked per week", 1.0, 7.0).default("5"),
                float("weeks_per_year", "Paid weeks per year", 1.0, 52.18).default("52"),
            ],
            salary,
        )
        .examples(examples![
            example("Hourly to annual", r##"{"amount":30,"period":"hourly"}"##).expect("annual       62,400.00"),
            example("Annual to hourly", r##"{"amount":85000}"##).expect("hourly           40.87"),
        ])
        .aliases(aliases![
            alias("hourly-to-salary", "Annual pay from an hourly rate").preset(&[("period", "hourly")]),
            alias("salary-to-hourly", "Hourly rate from an annual salary").preset(&[("period", "annual")]),
            alias("wage-calculator", "Pay per hour, week, month and year"),
        ]),
        Tool::new(
            "roi-calculator",
            Category::Business,
            "Return on investment, net gain and annualized ROI",
            params![
                float("invested", "Amount invested", 0.0, AMOUNT),
                float("returned", "Final value or amount returned", 0.0, AMOUNT),
                float("years", "Holding period in years, for annualized ROI", 0.01, 1000.0).optional(),
            ],
            roi,
        )
        .examples(examples![
            example("ROI over three years", r##"{"invested":10000,"returned":15000,"years":3}"##).expect("Annualized ROI:  14.47%"),
            example("ROI of a loss", r##"{"invested":2000,"returned":1500}"##).expect("ROI:       -25%"),
        ])
        .aliases(aliases![alias("return-on-investment", "ROI percent and annualized ROI")]),
        Tool::new(
            "roas-calculator",
            Category::Business,
            "Return on ad spend, with break-even ROAS from your profit margin",
            params![
                float("revenue", "Revenue from ads", 0.0, AMOUNT),
                float("spend", "Ad spend", 0.0, AMOUNT),
                float("margin", "Profit margin percent, for break-even ROAS", 0.0, 100.0).optional(),
            ],
            roas,
        )
        .examples(examples![
            example("ROAS with break-even", r##"{"revenue":5000,"spend":1000,"margin":40}"##).expect("5x (500%)"),
        ])
        .aliases(aliases![alias("return-on-ad-spend", "Revenue per unit of ad spend")]),
        Tool::new(
            "conversion-rate",
            Category::Business,
            "Conversion rate from conversions and visitors, with cost per conversion",
            params![
                float("conversions", "Conversions (sales, sign-ups)", 0.0, COUNT),
                float("visitors", "Visitors, sessions or clicks", 0.0, COUNT),
                float("cost", "Total cost, for cost per conversion", 0.0, AMOUNT).optional(),
            ],
            conversion_rate,
        )
        .examples(examples![
            example("Landing page conversions", r##"{"conversions":45,"visitors":1500,"cost":900}"##).expect("Cost per conversion:  20.00"),
        ])
        .aliases(aliases![alias("conversion-rate-calculator", "Percent of visitors who convert")]),
        Tool::new(
            "ctr-calculator",
            Category::Business,
            "Click-through rate from clicks and impressions",
            params![
                float("clicks", "Clicks", 0.0, COUNT),
                float("impressions", "Impressions", 0.0, COUNT),
            ],
            ctr,
        )
        .examples(examples![
            example("CTR of an ad", r##"{"clicks":250,"impressions":10000}"##).expect("CTR: 2.5%"),
        ])
        .aliases(aliases![alias("click-through-rate", "CTR percent")]),
        Tool::new(
            "cpm-calculator",
            Category::Business,
            "Cost per thousand impressions: give any two of cost, impressions and CPM to get the third",
            params![
                float("cost", "Total campaign cost", 0.0, AMOUNT).optional(),
                float("impressions", "Impressions", 0.0, COUNT).optional(),
                float("cpm", "Cost per 1000 impressions", 0.0, AMOUNT).optional(),
            ],
            cpm,
        )
        .examples(examples![
            example("CPM from cost and impressions", r##"{"cost":500,"impressions":200000}"##).expect("CPM:          2.50"),
            example("Impressions a budget buys", r##"{"cost":1000,"cpm":5}"##).expect("Impressions:  200,000"),
        ])
        .aliases(aliases![alias("cost-per-mille", "CPM, cost or impressions")]),
        Tool::new(
            "cpc-calculator",
            Category::Business,
            "Cost per click: give any two of cost, clicks and CPC to get the third",
            params![
                float("cost", "Total ad cost", 0.0, AMOUNT).optional(),
                float("clicks", "Clicks", 0.0, COUNT).optional(),
                float("cpc", "Cost per click", 0.0, AMOUNT).optional(),
            ],
            cpc,
        )
        .examples(examples![
            example("CPC from cost and clicks", r##"{"cost":300,"clicks":600}"##).expect("CPC:     0.50"),
            example("Clicks a budget buys", r##"{"cpc":0.75,"cost":1500}"##).expect("Clicks:  2000"),
        ])
        .aliases(aliases![alias("cost-per-click", "CPC, cost or clicks")]),
        Tool::new(
            "freelance-rate-calculator",
            Category::Business,
            "Hourly and day rate needed to reach a take-home income after expenses, taxes, time off and non-billable hours",
            params![
                float("income", "Take-home income you want per year", 0.0, AMOUNT),
                float("expenses", "Business expenses per year", 0.0, AMOUNT).default("0"),
                float("tax", "Tax rate on profit in percent", 0.0, 90.0).default("25"),
                float("hours_per_week", "Billable hours per week", 1.0, 100.0).default("30"),
                float("weeks_off", "Weeks off per year (holidays, sick days)", 0.0, 51.0).default("6"),
                float("profit", "Extra margin or savings buffer percent on top", 0.0, 100.0).default("0"),
            ],
            freelance_rate,
        )
        .examples(examples![
            example("Rate for an 80k take-home", r##"{"income":80000,"expenses":10000}"##).expect("Hourly rate:              84.54"),
            example("Part-time with a buffer", r##"{"income":60000,"tax":30,"hours_per_week":25,"weeks_off":8,"profit":10}"##).expect("Hourly rate:              85.71"),
        ])
        .aliases(aliases![alias("hourly-rate-calculator", "What to charge per hour as a freelancer")]),
    ]
}

fn vat(args: &Args) -> Result<Output> {
    let amount = args.f64("amount")?;
    let rate = args.f64("rate")?;
    let mode = args.str("mode")?;
    let (net, tax, gross) = if mode == "add" {
        let tax = amount * rate / 100.0;
        (amount, tax, amount + tax)
    } else {
        let net = amount / (1.0 + rate / 100.0);
        (net, amount - net, amount)
    };
    let text = report(&[
        ("Net (before tax)", money(net)),
        (&format!("Tax at {}", pct(rate)), money(tax)),
        ("Gross (with tax)", money(gross)),
    ]);
    Ok(Output::with(
        text,
        json!({ "mode": mode, "rate": clean(rate), "net": clean(net), "tax": clean(tax), "gross": clean(gross) }),
    ))
}

fn margins(cost: f64, price: f64) -> (f64, Option<f64>, Option<f64>) {
    let profit = price - cost;
    let margin = if price == 0.0 {
        None
    } else {
        Some(profit / price * 100.0)
    };
    let markup = if cost == 0.0 {
        None
    } else {
        Some(profit / cost * 100.0)
    };
    (profit, margin, markup)
}

fn opt_pct(value: Option<f64>) -> String {
    value.map_or_else(|| "n/a".to_owned(), pct)
}

fn opt_clean(value: Option<f64>) -> Value {
    value.map_or(Value::Null, clean)
}

fn profit_margin(args: &Args) -> Result<Output> {
    let cost = args.f64("cost")?;
    let price = args.f64("price")?;
    let (profit, margin, markup) = margins(cost, price);
    let text = report(&[
        ("Profit", money(profit)),
        ("Gross margin", opt_pct(margin)),
        ("Markup", opt_pct(markup)),
    ]);
    Ok(Output::with(
        text,
        json!({ "cost": clean(cost), "price": clean(price), "profit": clean(profit), "margin": opt_clean(margin), "markup": opt_clean(markup) }),
    ))
}

fn markup(args: &Args) -> Result<Output> {
    one_of(args, &["markup", "margin"])?;
    let cost = args.f64("cost")?;
    let price = match (args.opt_f64("markup"), args.opt_f64("margin")) {
        (Some(markup), _) => cost * (1.0 + markup / 100.0),
        (None, Some(margin)) => cost / (1.0 - margin / 100.0),
        (None, None) => return Err(bad("give `markup` or `margin`")),
    };
    let (profit, margin, markup) = margins(cost, price);
    let text = report(&[
        ("Selling price", money(price)),
        ("Profit", money(profit)),
        ("Markup", opt_pct(markup)),
        ("Gross margin", opt_pct(margin)),
    ]);
    Ok(Output::with(
        text,
        json!({ "cost": clean(cost), "price": clean(price), "profit": clean(profit), "markup": opt_clean(markup), "margin": opt_clean(margin) }),
    ))
}

fn break_even(args: &Args) -> Result<Output> {
    let fixed = args.f64("fixed_costs")?;
    let price = args.f64("price")?;
    let variable = args.f64("variable_cost")?;
    let target = args.f64("target_profit")?;
    if price <= variable {
        return Err(bad(
            "`price` must be higher than `variable_cost`, or every sale loses money and there is no break-even point",
        ));
    }
    let contribution = price - variable;
    let ratio = contribution / price;
    let units = fixed / contribution;
    let units_whole = units.ceil();
    let revenue = units * price;
    let target_units = (fixed + target) / contribution;
    let mut lines = vec![
        (
            "Break-even units",
            format!("{} (exactly {})", num(units_whole), num(units)),
        ),
        ("Break-even revenue", money(revenue)),
        ("Contribution margin per unit", money(contribution)),
        ("Contribution margin ratio", pct(ratio * 100.0)),
    ];
    if target > 0.0 {
        lines.push(("Units for target profit", num(target_units.ceil())));
        lines.push(("Revenue for target profit", money(target_units * price)));
    }
    Ok(Output::with(
        report(&lines),
        json!({
            "fixed_costs": clean(fixed),
            "price": clean(price),
            "variable_cost": clean(variable),
            "contribution_margin": clean(contribution),
            "contribution_margin_ratio": clean(ratio * 100.0),
            "break_even_units": clean(units),
            "break_even_units_whole": clean(units_whole),
            "break_even_revenue": clean(revenue),
            "target_profit": clean(target),
            "target_units": clean(target_units),
            "target_revenue": clean(target_units * price),
        }),
    ))
}

fn revenue(args: &Args) -> Result<Output> {
    let price = args.f64("price")?;
    let units = args.f64("units")?;
    let discount = args.f64("discount")?;
    let gross = price * units;
    let net = gross * (1.0 - discount / 100.0);
    let mut lines = vec![("Gross revenue", money(gross))];
    if discount > 0.0 {
        lines.push(("Discounts", money(gross - net)));
        lines.push(("Net revenue", money(net)));
    }
    let mut data = json!({ "price": clean(price), "units": clean(units), "discount": clean(discount), "gross_revenue": clean(gross), "net_revenue": clean(net) });
    if let Some(unit_cost) = args.opt_f64("cost_per_unit") {
        let cost = unit_cost * units;
        let profit = net - cost;
        lines.push(("Total cost", money(cost)));
        lines.push(("Gross profit", money(profit)));
        lines.push((
            "Gross margin",
            if net == 0.0 {
                "n/a".to_owned()
            } else {
                pct(profit / net * 100.0)
            },
        ));
        if let Some(object) = data.as_object_mut() {
            drop(object.insert("total_cost".to_owned(), clean(cost)));
            drop(object.insert("gross_profit".to_owned(), clean(profit)));
            drop(object.insert(
                "gross_margin".to_owned(),
                if net == 0.0 {
                    Value::Null
                } else {
                    clean(profit / net * 100.0)
                },
            ));
        }
    }
    Ok(Output::with(report(&lines), data))
}

fn parse_tiers(text: &str) -> Result<Vec<(Option<f64>, f64)>> {
    let mut tiers = Vec::new();
    let parts: Vec<&str> = text
        .split([',', ';', '\n'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    for (index, part) in parts.iter().enumerate() {
        let tier = if let Some((limit, rate)) = part.split_once(':') {
            (
                Some(parse_number(limit, "tiers")?),
                parse_number(rate.trim_end_matches('%'), "tiers")?,
            )
        } else {
            if index + 1 != parts.len() {
                return Err(bad(
                    "`tiers`: only the last tier may leave out its upper limit",
                ));
            }
            (None, parse_number(part.trim_end_matches('%'), "tiers")?)
        };
        if !(0.0..=100.0).contains(&tier.1) {
            return Err(bad(format!(
                "`tiers`: rate {} is not a percent from 0 to 100",
                num(tier.1)
            )));
        }
        if let (Some(limit), Some((Some(previous), _))) = (tier.0, tiers.last()) {
            if limit <= *previous {
                return Err(bad("`tiers`: upper limits must increase"));
            }
        }
        tiers.push(tier);
    }
    if tiers.is_empty() || tiers.len() > 20 {
        return Err(bad("`tiers` must hold 1 to 20 tiers"));
    }
    Ok(tiers)
}

fn commission(args: &Args) -> Result<Output> {
    one_of(args, &["rate", "tiers"])?;
    let sales = args.f64("sales")?;
    let base = args.f64("base")?;
    let mut rows = Vec::new();
    let mut breakdown = Vec::new();
    let total = if let Some(rate) = args.opt_f64("rate") {
        sales * rate / 100.0
    } else {
        let tiers = parse_tiers(args.str("tiers")?)?;
        let mut lower = 0.0;
        let mut total = 0.0;
        for (limit, rate) in tiers {
            let upper = limit.unwrap_or(f64::INFINITY);
            let portion = (sales.min(upper) - lower).max(0.0);
            let earned = portion * rate / 100.0;
            total += earned;
            let range = match limit {
                Some(limit) => format!("{} to {}", money(lower), money(limit)),
                None => format!("above {}", money(lower)),
            };
            rows.push(vec![
                range.clone(),
                pct(rate),
                money(portion),
                money(earned),
            ]);
            breakdown.push(json!({ "range": range, "rate": clean(rate), "amount": clean(portion), "commission": clean(earned) }));
            lower = upper;
            if sales <= upper {
                break;
            }
        }
        if sales > lower {
            return Err(bad(
                "`tiers`: the last tier needs no upper limit so every sale is covered",
            ));
        }
        total
    };
    let effective = if sales == 0.0 {
        0.0
    } else {
        total / sales * 100.0
    };
    let mut text = report(&[
        ("Commission", money(total)),
        ("Effective rate", pct(effective)),
        ("Base pay", money(base)),
        ("Total earnings", money(base + total)),
    ]);
    if !rows.is_empty() {
        text = format!(
            "{text}\n\n{}",
            table(&["tier", "rate", "sales", "commission"], &rows)
        );
    }
    Ok(Output::with(
        text,
        json!({ "sales": clean(sales), "commission": clean(total), "effective_rate": clean(effective), "base": clean(base), "total_earnings": clean(base + total), "tiers": breakdown }),
    ))
}

fn salary(args: &Args) -> Result<Output> {
    let amount = args.f64("amount")?;
    let period = args.str("period")?;
    let hours = args.f64("hours_per_week")?;
    let days = args.f64("days_per_week")?;
    let weeks = args.f64("weeks_per_year")?;
    let per_year = |name: &str| match name {
        "hourly" => hours * weeks,
        "daily" => days * weeks,
        "weekly" => weeks,
        "biweekly" => weeks / 2.0,
        "semimonthly" => 24.0,
        "monthly" => 12.0,
        _ => 1.0,
    };
    let annual = amount * per_year(period);
    let periods = [
        "hourly",
        "daily",
        "weekly",
        "biweekly",
        "semimonthly",
        "monthly",
        "annual",
    ];
    let mut rows = Vec::new();
    let mut data = serde_json::Map::new();
    for name in periods {
        let value = annual / per_year(name);
        rows.push(vec![name.to_owned(), money(value)]);
        drop(data.insert(name.to_owned(), clean(value)));
    }
    let text = table(&["period", "pay"], &rows);
    Ok(Output::with(
        text,
        json!({ "amount": clean(amount), "period": period, "hours_per_week": clean(hours), "days_per_week": clean(days), "weeks_per_year": clean(weeks), "pay": data }),
    ))
}

fn roi(args: &Args) -> Result<Output> {
    let invested = args.f64("invested")?;
    let returned = args.f64("returned")?;
    if invested == 0.0 {
        return Err(bad("`invested` must be greater than zero"));
    }
    let gain = returned - invested;
    let roi = gain / invested * 100.0;
    let mut lines = vec![
        ("Net gain", money(gain)),
        ("ROI", pct(roi)),
        ("Multiple", format!("{}x", num(returned / invested))),
    ];
    let annualized = args
        .opt_f64("years")
        .map(|years| ((returned / invested).powf(1.0 / years) - 1.0) * 100.0);
    if let Some(annual) = annualized {
        lines.push(("Annualized ROI", pct(annual)));
    }
    Ok(Output::with(
        report(&lines),
        json!({ "invested": clean(invested), "returned": clean(returned), "gain": clean(gain), "roi": clean(roi), "multiple": clean(returned / invested), "annualized_roi": opt_clean(annualized) }),
    ))
}

fn roas(args: &Args) -> Result<Output> {
    let revenue = args.f64("revenue")?;
    let spend = args.f64("spend")?;
    if spend == 0.0 {
        return Err(bad("`spend` must be greater than zero"));
    }
    let ratio = revenue / spend;
    let mut lines = vec![("ROAS", format!("{}x ({})", num(ratio), pct(ratio * 100.0)))];
    let break_even = match args.opt_f64("margin") {
        Some(margin) if margin > 0.0 => {
            let value = 100.0 / margin;
            lines.push(("Break-even ROAS", format!("{}x", num(value))));
            lines.push((
                "Profit after ad spend",
                money(revenue * margin / 100.0 - spend),
            ));
            Some(value)
        }
        Some(_) => {
            return Err(bad(
                "`margin` must be greater than zero for break-even ROAS",
            ));
        }
        None => None,
    };
    Ok(Output::with(
        report(&lines),
        json!({ "revenue": clean(revenue), "spend": clean(spend), "roas": clean(ratio), "roas_percent": clean(ratio * 100.0), "break_even_roas": opt_clean(break_even), "profitable": break_even.map(|value| ratio >= value) }),
    ))
}

fn conversion_rate(args: &Args) -> Result<Output> {
    let conversions = args.f64("conversions")?;
    let visitors = args.f64("visitors")?;
    if visitors == 0.0 {
        return Err(bad("`visitors` must be greater than zero"));
    }
    if conversions > visitors {
        return Err(bad("`conversions` cannot exceed `visitors`"));
    }
    let rate = conversions / visitors * 100.0;
    let mut lines = vec![("Conversion rate", pct(rate))];
    let cost_per = match args.opt_f64("cost") {
        Some(cost) if conversions > 0.0 => {
            lines.push(("Cost per conversion", money(cost / conversions)));
            lines.push(("Cost per visitor", money(cost / visitors)));
            Some(cost / conversions)
        }
        _ => None,
    };
    Ok(Output::with(
        report(&lines),
        json!({ "conversions": clean(conversions), "visitors": clean(visitors), "rate": clean(rate), "cost_per_conversion": opt_clean(cost_per) }),
    ))
}

fn ctr(args: &Args) -> Result<Output> {
    let clicks = args.f64("clicks")?;
    let impressions = args.f64("impressions")?;
    if impressions == 0.0 {
        return Err(bad("`impressions` must be greater than zero"));
    }
    if clicks > impressions {
        return Err(bad("`clicks` cannot exceed `impressions`"));
    }
    let rate = clicks / impressions * 100.0;
    Ok(Output::with(
        format!("CTR: {}", pct(rate)),
        json!({ "clicks": clean(clicks), "impressions": clean(impressions), "ctr": clean(rate) }),
    ))
}

fn solve_three(args: &Args, names: [&str; 3], per: f64) -> Result<(f64, f64, f64)> {
    let given: Vec<Option<f64>> = names.iter().map(|name| args.opt_f64(name)).collect();
    let count = given.iter().filter(|value| value.is_some()).count();
    if count != 2 {
        return Err(bad(format!(
            "give exactly two of `{}`, `{}` and `{}`",
            names[0], names[1], names[2]
        )));
    }
    match (
        given.first().copied().flatten(),
        given.get(1).copied().flatten(),
        given.get(2).copied().flatten(),
    ) {
        (Some(cost), Some(volume), None) => {
            if volume == 0.0 {
                return Err(bad(format!("`{}` must be greater than zero", names[1])));
            }
            Ok((cost, volume, cost / volume * per))
        }
        (Some(cost), None, Some(rate)) => {
            if rate == 0.0 {
                return Err(bad(format!("`{}` must be greater than zero", names[2])));
            }
            Ok((cost, cost / rate * per, rate))
        }
        (None, Some(volume), Some(rate)) => Ok((rate * volume / per, volume, rate)),
        _ => Err(bad("give exactly two values")),
    }
}

fn cpm(args: &Args) -> Result<Output> {
    let (cost, impressions, rate) = solve_three(args, ["cost", "impressions", "cpm"], 1000.0)?;
    let text = report(&[
        ("Cost", money(cost)),
        ("Impressions", num(impressions.round())),
        ("CPM", money(rate)),
    ]);
    Ok(Output::with(
        text,
        json!({ "cost": clean(cost), "impressions": clean(impressions), "cpm": clean(rate) }),
    ))
}

fn cpc(args: &Args) -> Result<Output> {
    let (cost, clicks, rate) = solve_three(args, ["cost", "clicks", "cpc"], 1.0)?;
    let text = report(&[
        ("Cost", money(cost)),
        ("Clicks", num(clicks.round())),
        ("CPC", money(rate)),
    ]);
    Ok(Output::with(
        text,
        json!({ "cost": clean(cost), "clicks": clean(clicks), "cpc": clean(rate) }),
    ))
}

fn freelance_rate(args: &Args) -> Result<Output> {
    let income = args.f64("income")?;
    let expenses = args.f64("expenses")?;
    let tax = args.f64("tax")?;
    let hours = args.f64("hours_per_week")?;
    let weeks_off = args.f64("weeks_off")?;
    let profit = args.f64("profit")?;
    let working_weeks = 52.0 - weeks_off;
    let pre_tax = income / (1.0 - tax / 100.0);
    let needed = (pre_tax + expenses) * (1.0 + profit / 100.0);
    let billable_hours = hours * working_weeks;
    let hourly = needed / billable_hours;
    let day = hourly * hours / 5.0;
    let text = report(&[
        ("Hourly rate", money(hourly)),
        ("Day rate", money(day)),
        ("Weekly revenue", money(needed / working_weeks)),
        ("Monthly revenue", money(needed / 12.0)),
        ("Annual revenue needed", money(needed)),
        ("Billable hours per year", num(billable_hours)),
        ("Income before tax", money(pre_tax)),
    ]);
    Ok(Output::with(
        text,
        json!({
            "income": clean(income),
            "expenses": clean(expenses),
            "tax_rate": clean(tax),
            "profit_buffer": clean(profit),
            "working_weeks": clean(working_weeks),
            "billable_hours": clean(billable_hours),
            "pre_tax_income": clean(pre_tax),
            "annual_revenue": clean(needed),
            "hourly_rate": clean(hourly),
            "day_rate": clean(day),
            "monthly_revenue": clean(needed / 12.0),
        }),
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::tools::calc::testing::{close, run_in};

    fn run(name: &str, args: serde_json::Value) -> anyhow::Result<Output> {
        run_in(&tools(), name, args)
    }

    #[test]
    fn taxes_and_margins() {
        let out = run("vat-calculator", json!({ "amount": 100, "rate": 20 })).unwrap();
        close(&out.data["gross"], 120.0, 1e-9);
        let out = run("reverse-vat", json!({ "amount": 120, "rate": 20 })).unwrap();
        close(&out.data["net"], 100.0, 1e-9);
        close(&out.data["tax"], 20.0, 1e-9);
        let out = run("profit-margin", json!({ "cost": 60, "price": 100 })).unwrap();
        close(&out.data["margin"], 40.0, 1e-9);
        close(&out.data["markup"], 66.6666666667, 1e-6);
        let out = run("markup-calculator", json!({ "cost": 60, "margin": 40 })).unwrap();
        close(&out.data["price"], 100.0, 1e-9);
        let out = run("markup-calculator", json!({ "cost": 50, "markup": 50 })).unwrap();
        close(&out.data["price"], 75.0, 1e-9);
        assert!(run("markup-calculator", json!({ "cost": 50 })).is_err());
    }

    #[test]
    fn break_even_and_commission() {
        let out = run(
            "break-even-calculator",
            json!({ "fixed_costs": 10000, "price": 50, "variable_cost": 30 }),
        )
        .unwrap();
        close(&out.data["break_even_units"], 500.0, 1e-9);
        close(&out.data["break_even_revenue"], 25000.0, 1e-9);
        assert!(
            run(
                "break-even-calculator",
                json!({ "fixed_costs": 1, "price": 5, "variable_cost": 5 })
            )
            .is_err()
        );
        let out = run(
            "commission-calculator",
            json!({ "sales": 60000, "tiers": "10000:5, 50000:7, 10" }),
        )
        .unwrap();
        close(&out.data["commission"], 500.0 + 2800.0 + 1000.0, 1e-9);
        let out = run(
            "commission-calculator",
            json!({ "sales": 20000, "rate": 5, "base": 3000 }),
        )
        .unwrap();
        close(&out.data["total_earnings"], 4000.0, 1e-9);
        assert!(
            run(
                "commission-calculator",
                json!({ "sales": 60000, "tiers": "10000:5, 50000:7" })
            )
            .is_err()
        );
    }

    #[test]
    fn pay_and_marketing() {
        let out = run("hourly-to-salary", json!({ "amount": 25 })).unwrap();
        close(&out.data["pay"]["annual"], 52000.0, 1e-9);
        close(&out.data["pay"]["monthly"], 52000.0 / 12.0, 1e-6);
        let out = run(
            "roi-calculator",
            json!({ "invested": 1000, "returned": 1500, "years": 2 }),
        )
        .unwrap();
        close(&out.data["roi"], 50.0, 1e-9);
        close(&out.data["annualized_roi"], 22.4744871392, 1e-8);
        let out = run(
            "roas-calculator",
            json!({ "revenue": 5000, "spend": 1000, "margin": 40 }),
        )
        .unwrap();
        close(&out.data["roas"], 5.0, 1e-9);
        close(&out.data["break_even_roas"], 2.5, 1e-9);
        let out = run(
            "cpm-calculator",
            json!({ "cost": 500, "impressions": 100000 }),
        )
        .unwrap();
        close(&out.data["cpm"], 5.0, 1e-9);
        let out = run("cpc-calculator", json!({ "clicks": 200, "cpc": 0.75 })).unwrap();
        close(&out.data["cost"], 150.0, 1e-9);
        assert!(run("cpc-calculator", json!({ "clicks": 200 })).is_err());
        let out = run(
            "ctr-calculator",
            json!({ "clicks": 25, "impressions": 1000 }),
        )
        .unwrap();
        close(&out.data["ctr"], 2.5, 1e-9);
        let out = run(
            "conversion-rate",
            json!({ "conversions": 30, "visitors": 1200 }),
        )
        .unwrap();
        close(&out.data["rate"], 2.5, 1e-9);
        let out = run("freelance-rate-calculator", json!({ "income": 75000, "expenses": 5000, "tax": 25, "hours_per_week": 30, "weeks_off": 6 })).unwrap();
        close(&out.data["hourly_rate"], 105000.0 / 1380.0, 1e-9);
    }

    #[test]
    fn business_edge_cases() {
        let out = run(
            "break-even-calculator",
            json!({ "fixed_costs": 1000, "price": 7, "variable_cost": 4 }),
        )
        .unwrap();
        assert!(
            out.text.contains("334 (exactly 333.333333333)"),
            "{}",
            out.text
        );
        let out = run(
            "break-even-calculator",
            json!({ "fixed_costs": 0, "price": 10, "variable_cost": 5 }),
        )
        .unwrap();
        assert!(out.text.contains("0 (exactly 0)"), "{}", out.text);
        assert!(
            run(
                "break-even-calculator",
                json!({ "fixed_costs": 100, "price": 5, "variable_cost": 5 })
            )
            .is_err()
        );
        let out = run("profit-margin", json!({ "cost": 100, "price": 0 })).unwrap();
        assert!(out.text.contains("Gross margin:  n/a"), "{}", out.text);
        let out = run("profit-margin", json!({ "cost": 0, "price": 50 })).unwrap();
        assert!(out.text.contains("Markup:        n/a"), "{}", out.text);
        let out = run(
            "commission-calculator",
            json!({ "sales": 20000, "tiers": "10000:5, 20000:7" }),
        )
        .unwrap();
        close(&out.data["commission"], 1200.0, 1e-9);
        assert!(
            run(
                "commission-calculator",
                json!({ "sales": 20000, "tiers": "10000:5" })
            )
            .is_err()
        );
        assert!(
            run(
                "commission-calculator",
                json!({ "sales": 100, "tiers": "50:5, 40:7, 10" })
            )
            .is_err()
        );
        assert!(run("commission-calculator", json!({ "sales": 100 })).is_err());
        let out = run(
            "commission-calculator",
            json!({ "sales": 1e12, "tiers": "10000:5, 10" }),
        )
        .unwrap();
        close(&out.data["commission"], 99_999_999_500.0, 1e-3);
        assert!(
            run(
                "conversion-rate",
                json!({ "conversions": 20, "visitors": 10 })
            )
            .is_err()
        );
        assert!(run("ctr-calculator", json!({ "clicks": 0, "impressions": 0 })).is_err());
        assert!(run("cpm-calculator", json!({ "cost": 10 })).is_err());
        assert!(
            run(
                "cpc-calculator",
                json!({ "cost": 1, "clicks": 1, "cpc": 1 })
            )
            .is_err()
        );
        assert!(run("roi-calculator", json!({ "invested": 0, "returned": 100 })).is_err());
        let out = run(
            "roi-calculator",
            json!({ "invested": 2000, "returned": 1500 }),
        )
        .unwrap();
        close(&out.data["roi"], -25.0, 1e-9);
        let out = run(
            "vat-calculator",
            json!({ "amount": 118, "rate": 18, "mode": "remove" }),
        )
        .unwrap();
        close(&out.data["net"], 100.0, 1e-9);
        close(&out.data["tax"], 18.0, 1e-9);
        let out = run("vat-calculator", json!({ "amount": 1e12, "rate": 100 })).unwrap();
        close(&out.data["gross"], 2e12, 1e-3);
    }
}
