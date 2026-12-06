use anyhow::Result;
use serde_json::{Value, json};

use super::{bad, clean, finite, money, num, one_of, parse_number, pct, report, table};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, choice, flag, float, int, short, text};
use crate::{aliases, examples, params};

const AMOUNT: f64 = 1e12;
const COMPOUNDING: &[&str] = &[
    "annually",
    "semiannually",
    "quarterly",
    "monthly",
    "weekly",
    "daily",
    "continuously",
];

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "loan-calculator",
            Category::Utilities,
            "Monthly payment (EMI), total interest and amortization schedule for a fixed-rate loan, with optional extra payments",
            params![
                float("principal", "Loan amount", 1.0, AMOUNT),
                float("rate", "Annual interest rate in percent, e.g. 6.5", 0.0, 100.0),
                float("years", "Term in years (or give months)", 0.08, 100.0).optional(),
                int("months", "Term in months (or give years)", 1, 1200).optional(),
                float("extra_payment", "Extra amount paid toward principal every month", 0.0, AMOUNT).default("0"),
                choice("schedule", "Amortization schedule to include", &["none", "yearly", "monthly"]).default("none"),
            ],
            loan_calculator,
        )
        .examples(examples![
            example("15-year loan", r##"{"principal":200000,"rate":6.5,"years":15}"##).expect("Monthly payment:  1,742.21"),
            example("Extra payments with a monthly schedule", r##"{"principal":10000,"rate":8,"months":12,"extra_payment":100,"schedule":"monthly"}"##).expect("Interest saved:       43.17"),
        ])
        .aliases(aliases![
            alias("emi-calculator", "Equated monthly installment for a loan"),
            alias("car-loan-calculator", "Monthly payment for a car loan"),
            alias("personal-loan-calculator", "Monthly payment for a personal loan"),
            alias("amortization-calculator", "Loan amortization schedule").preset(&[("schedule", "monthly")]),
        ]),
        Tool::new(
            "mortgage-calculator",
            Category::Utilities,
            "Mortgage payment with down payment, property tax, insurance, HOA and PMI, total interest and a yearly or monthly amortization schedule",
            params![
                float("price", "Home price", 1.0, AMOUNT),
                float("rate", "Annual interest rate in percent", 0.0, 100.0),
                int("years", "Loan term in years", 1, 50).default("30"),
                float("down_payment", "Down payment amount (or give down_percent)", 0.0, AMOUNT).optional(),
                float("down_percent", "Down payment as a percent of the price; 20 when neither is given", 0.0, 100.0).optional(),
                float("property_tax", "Property tax per year, percent of the price", 0.0, 20.0).default("0"),
                float("insurance", "Home insurance per year", 0.0, 1e9).default("0"),
                float("hoa", "HOA or maintenance fees per month", 0.0, 1e8).default("0"),
                float("pmi", "PMI per year, percent of the loan, charged until the balance is 80% of the price", 0.0, 10.0).default("0"),
                float("extra_payment", "Extra principal paid every month", 0.0, AMOUNT).default("0"),
                choice("schedule", "Amortization schedule to include", &["none", "yearly", "monthly"]).default("yearly"),
            ],
            mortgage_calculator,
        )
        .examples(examples![
            example("20% down with tax and insurance", r##"{"price":400000,"rate":6.5,"down_percent":20,"property_tax":1.2,"insurance":1500,"schedule":"none"}"##).expect("Total monthly payment:   2,547.62"),
            example("5% down with PMI over 15 years", r##"{"price":300000,"rate":7,"years":15,"down_payment":15000,"pmi":0.5}"##).expect("118.75 for 3 years 9 months"),
        ])
        .aliases(aliases![
            alias("home-loan-calculator", "Monthly payment for a home loan"),
            alias("mortgage-payment-calculator", "Monthly mortgage payment with taxes and insurance"),
        ]),
        Tool::new(
            "simple-interest",
            Category::Utilities,
            "Simple interest I = P x r x t and the final amount",
            params![
                float("principal", "Principal amount", 0.0, AMOUNT),
                float("rate", "Annual interest rate in percent", 0.0, 100.0),
                float("years", "Time in years (use decimals for months, e.g. 0.5)", 0.0, 100.0),
            ],
            simple_interest,
        )
        .examples(examples![
            example("Three years at 4%", r##"{"principal":5000,"rate":4,"years":3}"##).expect("Total amount:       5,600.00"),
        ])
        .aliases(aliases![alias("simple-interest-calculator", "Interest without compounding")]),
        Tool::new(
            "compound-interest",
            Category::Utilities,
            "Compound interest with any compounding frequency and optional monthly contributions, with a yearly breakdown",
            params![
                float("principal", "Starting amount", 0.0, AMOUNT),
                float("rate", "Annual interest rate in percent", 0.0, 100.0),
                float("years", "Time in years", 0.08, 100.0),
                choice("compounding", "How often interest is added", COMPOUNDING).default("monthly"),
                float("contribution", "Amount added at the end of every month", 0.0, 1e10).default("0"),
            ],
            compound_interest,
        )
        .examples(examples![
            example("Yearly compounding", r##"{"principal":10000,"rate":5,"years":10,"compounding":"annually"}"##).expect("Final balance:          16,288.95"),
            example("Monthly contributions", r##"{"principal":1000,"rate":7,"years":20,"contribution":200}"##).expect("Final balance:          108,224.07"),
        ])
        .aliases(aliases![
            alias("compound-interest-calculator", "Growth with compounding interest"),
            alias("investment-calculator", "Future value of savings with monthly contributions"),
        ]),
        Tool::new(
            "cagr-calculator",
            Category::Utilities,
            "Compound annual growth rate between a start and end value",
            params![
                float("start", "Starting value (greater than zero)", 0.0, AMOUNT),
                float("end", "Ending value", 0.0, AMOUNT),
                float("years", "Number of years", 0.01, 1000.0),
            ],
            cagr,
        )
        .examples(examples![
            example("Doubling in five years", r##"{"start":100,"end":200,"years":5}"##).expect("CAGR:          14.87%"),
        ])
        .aliases(aliases![alias("cagr", "Compound annual growth rate")]),
        Tool::new(
            "sip-calculator",
            Category::Utilities,
            "Future value of a monthly SIP (systematic investment plan) with optional yearly step-up",
            params![
                float("monthly", "Amount invested every month", 1.0, 1e10),
                float("rate", "Expected annual return in percent", 0.0, 100.0),
                int("years", "Investment period in years", 1, 60),
                float("step_up", "Increase the monthly amount by this percent every year", 0.0, 100.0).default("0"),
            ],
            sip_calculator,
        )
        .examples(examples![
            example("Ten-year SIP", r##"{"monthly":5000,"rate":12,"years":10}"##).expect("Maturity value:   1,161,695.38"),
            example("With a 10% yearly step-up", r##"{"monthly":5000,"rate":12,"years":10,"step_up":10}"##).expect("Maturity value:   1,687,163.13"),
        ])
        .aliases(aliases![alias("mutual-fund-calculator", "Monthly investment growth")]),
        Tool::new(
            "inflation-calculator",
            Category::Utilities,
            "What an amount will cost in the future and what it will be worth, at a given inflation rate",
            params![
                float("amount", "Amount of money today", 0.0, AMOUNT),
                float("rate", "Annual inflation rate in percent (negative for deflation)", -50.0, 100.0),
                float("years", "Number of years", 0.0, 200.0),
            ],
            inflation,
        )
        .examples(examples![
            example("Ten years at 3%", r##"{"amount":1000,"rate":3,"years":10}"##).expect("Future cost of the same goods:  1,343.92"),
        ])
        .aliases(aliases![alias("purchasing-power-calculator", "Future value of money after inflation")]),
        Tool::new(
            "savings-goal",
            Category::Utilities,
            "Monthly saving needed to reach a goal by a deadline, or how long a monthly saving takes to reach it",
            params![
                float("goal", "Target amount", 1.0, AMOUNT),
                float("current", "Amount already saved", 0.0, AMOUNT).default("0"),
                float("rate", "Annual interest rate in percent, compounded monthly", 0.0, 100.0).default("0"),
                float("years", "Deadline in years (or give monthly)", 0.08, 100.0).optional(),
                float("monthly", "Amount saved every month (or give years)", 0.01, 1e10).optional(),
            ],
            savings_goal,
        )
        .examples(examples![
            example("Monthly saving for a deadline", r##"{"goal":20000,"years":3,"rate":4}"##).expect("Save every month:  523.81"),
            example("Time to reach a goal", r##"{"goal":10000,"current":1000,"monthly":500}"##).expect("Time to goal:     1 year 6 months"),
        ])
        .aliases(aliases![alias("savings-goal-calculator", "Plan monthly savings toward a target")]),
        Tool::new(
            "rule-of-72",
            Category::Utilities,
            "Years to double money at a rate, or the rate needed to double in a number of years, with the exact answer",
            params![
                float("rate", "Annual return in percent (or give years)", 0.01, 1000.0).optional(),
                float("years", "Years to double (or give rate)", 0.01, 1000.0).optional(),
            ],
            rule_of_72,
        )
        .examples(examples![
            example("Years to double at 8%", r##"{"rate":8}"##).expect("9.006468342 years"),
            example("Rate to double in 10 years", r##"{"years":10}"##).expect("Exact rate (annual compounding):  7.18%"),
        ])
        .aliases(aliases![alias("doubling-time", "How long until money doubles")]),
        Tool::new(
            "unit-price",
            Category::Utilities,
            "Compare unit prices to find the best deal; one item per line as `label: price / quantity`",
            params![
                text("items", "Lines like `Small: 2.49 / 500` or `4.99/1200`").len(1, 100_000).pos(),
                float("per", "Show the price per this many units, e.g. 100 for per 100 g", 0.0001, 1e9).default("1"),
            ],
            unit_price,
        )
        .examples(examples![
            example("Compare two pack sizes per 100 g", r##"{"items":"Small: 2.49 / 500\nLarge: 4.99 / 1200","per":100}"##).expect("+19.76%"),
        ])
        .aliases(aliases![
            alias("unit-price-calculator", "Price per unit comparison"),
            alias("price-per-unit", "Which pack size is cheaper"),
        ]),
        Tool::new(
            "discount-calculator",
            Category::Utilities,
            "Sale price after one or more stacked percent discounts, with savings, effective discount and optional tax",
            params![
                float("price", "Original price", 0.0, AMOUNT),
                short("discounts", "Percent discounts applied one after another, e.g. \"20, 10\"").len(1, 200),
                float("tax", "Sales tax percent added after discounts", 0.0, 100.0).default("0"),
            ],
            discount,
        )
        .examples(examples![
            example("Stacked discounts with tax", r##"{"price":200,"discounts":"20, 10","tax":8}"##).expect("Total with tax:      155.52"),
            example("Single discount", r##"{"price":80,"discounts":"25"}"##).expect("Sale price:          60.00"),
        ])
        .aliases(aliases![
            alias("sale-price-calculator", "Price after discount"),
            alias("percent-off-calculator", "What a percent off saves"),
        ]),
        Tool::new(
            "tip-calculator",
            Category::Utilities,
            "Tip, total and each person's share of a bill",
            params![
                float("bill", "Bill amount", 0.0, 1e10),
                float("tip", "Tip percent", 0.0, 100.0).default("15"),
                int("people", "Number of people splitting", 1, 1000).default("1"),
                flag("round_up", "Round each person's share up to a whole amount"),
            ],
            tip,
        )
        .examples(examples![
            example("Split three ways and round up", r##"{"bill":84.5,"tip":18,"people":3,"round_up":true}"##).expect("Each person pays:          34.00"),
            example("Default 15% tip", r##"{"bill":60}"##).expect("Total:  69.00"),
        ])
        .aliases(aliases![
            alias("split-bill", "Split a bill between people, optionally with a tip").preset(&[("tip", "0")]),
            alias("bill-splitter", "Each person's share of a bill").preset(&[("tip", "0")]),
        ]),
    ]
}

pub(super) fn payment(principal: f64, monthly_rate: f64, months: u32) -> f64 {
    if monthly_rate == 0.0 {
        principal / f64::from(months)
    } else {
        principal * monthly_rate / (1.0 - (1.0 + monthly_rate).powi(-(months as i32)))
    }
}

#[derive(Debug, Clone)]
struct Row {
    month: u32,
    payment: f64,
    principal: f64,
    interest: f64,
    balance: f64,
}

fn amortize(principal: f64, monthly_rate: f64, base: f64, extra: f64, months: u32) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut balance = principal;
    let mut month = 0;
    while balance > 0.005 && month < months {
        month += 1;
        let interest = balance * monthly_rate;
        let mut principal_paid = base + extra - interest;
        if principal_paid > balance || month == months {
            principal_paid = balance;
        }
        balance -= principal_paid;
        if balance.abs() < 0.005 {
            balance = 0.0;
        }
        rows.push(Row {
            month,
            payment: principal_paid + interest,
            principal: principal_paid,
            interest,
            balance,
        });
    }
    rows
}

fn schedule_output(rows: &[Row], kind: &str) -> (String, Value) {
    match kind {
        "monthly" => {
            let lines: Vec<Vec<String>> = rows
                .iter()
                .map(|row| {
                    vec![
                        row.month.to_string(),
                        money(row.payment),
                        money(row.principal),
                        money(row.interest),
                        money(row.balance),
                    ]
                })
                .collect();
            let data: Vec<Value> = rows
                .iter()
                .map(|row| json!({ "month": row.month, "payment": clean(row.payment), "principal": clean(row.principal), "interest": clean(row.interest), "balance": clean(row.balance) }))
                .collect();
            (
                table(
                    &["month", "payment", "principal", "interest", "balance"],
                    &lines,
                ),
                Value::Array(data),
            )
        }
        "yearly" => {
            let mut lines = Vec::new();
            let mut data = Vec::new();
            for (index, chunk) in rows.chunks(12).enumerate() {
                let paid: f64 = chunk.iter().map(|row| row.payment).sum();
                let principal: f64 = chunk.iter().map(|row| row.principal).sum();
                let interest: f64 = chunk.iter().map(|row| row.interest).sum();
                let balance = chunk.last().map_or(0.0, |row| row.balance);
                lines.push(vec![
                    (index + 1).to_string(),
                    money(paid),
                    money(principal),
                    money(interest),
                    money(balance),
                ]);
                data.push(json!({ "year": index + 1, "paid": clean(paid), "principal": clean(principal), "interest": clean(interest), "balance": clean(balance) }));
            }
            (
                table(
                    &["year", "paid", "principal", "interest", "balance"],
                    &lines,
                ),
                Value::Array(data),
            )
        }
        _ => (String::new(), Value::Null),
    }
}

fn term_months(args: &Args) -> Result<u32> {
    one_of(args, &["years", "months"])?;
    if let Some(months) = args.opt_int("months") {
        return Ok(months as u32);
    }
    let years = args.f64("years")?;
    let months = years * 12.0;
    if (months - months.round()).abs() > 1e-6 {
        return Err(bad(format!(
            "`years` must be a whole number of months; {} years is {} months",
            num(years),
            num(months)
        )));
    }
    Ok(months.round() as u32)
}

fn count_text(count: usize, unit: &str) -> String {
    if count == 1 {
        format!("1 {unit}")
    } else {
        format!("{count} {unit}s")
    }
}

fn duration_text(months: usize) -> String {
    let years = months / 12;
    let rest = months % 12;
    match (years, rest) {
        (0, m) => count_text(m, "month"),
        (y, 0) => count_text(y, "year"),
        (y, m) => format!("{} {}", count_text(y, "year"), count_text(m, "month")),
    }
}

fn loan_calculator(args: &Args) -> Result<Output> {
    let principal = args.f64("principal")?;
    let rate = args.f64("rate")?;
    let months = term_months(args)?;
    let extra = args.f64("extra_payment")?;
    let monthly_rate = rate / 100.0 / 12.0;
    let base = finite(payment(principal, monthly_rate, months), "the payment")?;
    let plain_total = base * f64::from(months);
    let rows = amortize(principal, monthly_rate, base, extra, months);
    let total_paid: f64 = rows.iter().map(|row| row.payment).sum();
    let total_interest = total_paid - principal;
    let plain_interest = plain_total - principal;
    let mut lines = vec![
        ("Monthly payment", money(base)),
        (
            "Payments",
            format!("{months} ({})", duration_text(months as usize)),
        ),
        (
            "Total interest",
            money(if extra > 0.0 {
                plain_interest
            } else {
                total_interest
            }),
        ),
        (
            "Total paid",
            money(if extra > 0.0 { plain_total } else { total_paid }),
        ),
        ("Interest share", pct(plain_interest / plain_total * 100.0)),
    ];
    if extra > 0.0 {
        lines.push(("With extra payment", money(base + extra)));
        lines.push(("Paid off in", duration_text(rows.len())));
        lines.push(("Interest with extra", money(total_interest)));
        lines.push(("Interest saved", money(plain_interest - total_interest)));
    }
    let kind = args.str("schedule")?;
    let (schedule_text, schedule) = schedule_output(&rows, kind);
    let mut text = report(&lines);
    if !schedule_text.is_empty() {
        text = format!("{text}\n\n{schedule_text}");
    }
    Ok(Output::with(
        text,
        json!({
            "principal": clean(principal),
            "annual_rate": clean(rate),
            "monthly_rate": clean(monthly_rate),
            "months": months,
            "monthly_payment": clean(base),
            "total_paid": clean(plain_total),
            "total_interest": clean(plain_interest),
            "extra_payment": clean(extra),
            "payoff_months": rows.len(),
            "total_paid_with_extra": clean(total_paid),
            "total_interest_with_extra": clean(total_interest),
            "interest_saved": clean(plain_interest - total_interest),
            "schedule": schedule,
        }),
    ))
}

fn mortgage_calculator(args: &Args) -> Result<Output> {
    let price = args.f64("price")?;
    let rate = args.f64("rate")?;
    let years = args.int("years")? as u32;
    if args.has("down_payment") && args.has("down_percent") {
        return Err(bad("give `down_payment` or `down_percent`, not both"));
    }
    let down = match (args.opt_f64("down_payment"), args.opt_f64("down_percent")) {
        (Some(amount), _) => amount,
        (None, Some(percent)) => price * percent / 100.0,
        (None, None) => price * 0.2,
    };
    if down >= price {
        return Err(bad(
            "the down payment covers the whole price; there is nothing to borrow",
        ));
    }
    let loan = price - down;
    let months = years * 12;
    let monthly_rate = rate / 100.0 / 12.0;
    let base = finite(payment(loan, monthly_rate, months), "the payment")?;
    let extra = args.f64("extra_payment")?;
    let rows = amortize(loan, monthly_rate, base, extra, months);
    let tax = price * args.f64("property_tax")? / 100.0 / 12.0;
    let insurance = args.f64("insurance")? / 12.0;
    let hoa = args.f64("hoa")?;
    let pmi_rate = args.f64("pmi")?;
    let pmi = loan * pmi_rate / 100.0 / 12.0;
    let pmi_months = if pmi_rate > 0.0 {
        if loan <= price * 0.8 {
            0
        } else {
            rows.iter()
                .position(|row| row.balance <= price * 0.8)
                .map_or(rows.len(), |index| index + 1)
        }
    } else {
        0
    };
    let pmi_now = if pmi_months > 0 { pmi } else { 0.0 };
    let total_monthly = base + extra + tax + insurance + hoa + pmi_now;
    let total_interest: f64 = rows.iter().map(|row| row.interest).sum();
    let total_principal_interest: f64 = rows.iter().map(|row| row.payment).sum();
    let months_paid = rows.len() as f64;
    let total_cost = total_principal_interest
        + (tax + insurance + hoa) * months_paid
        + pmi * pmi_months as f64
        + down;
    let plain_interest = base * f64::from(months) - loan;
    let mut lines = vec![
        ("Home price", money(price)),
        (
            "Down payment",
            format!("{} ({})", money(down), pct(down / price * 100.0)),
        ),
        ("Loan amount", money(loan)),
        ("Principal and interest", money(base)),
    ];
    if extra > 0.0 {
        lines.push(("Extra principal", money(extra)));
    }
    if tax > 0.0 {
        lines.push(("Property tax", money(tax)));
    }
    if insurance > 0.0 {
        lines.push(("Insurance", money(insurance)));
    }
    if hoa > 0.0 {
        lines.push(("HOA", money(hoa)));
    }
    if pmi_now > 0.0 {
        lines.push((
            "PMI",
            format!("{} for {}", money(pmi), duration_text(pmi_months)),
        ));
    }
    lines.push(("Total monthly payment", money(total_monthly)));
    lines.push(("Total interest", money(total_interest)));
    if extra > 0.0 {
        lines.push(("Interest saved", money(plain_interest - total_interest)));
    }
    lines.push(("Paid off in", duration_text(rows.len())));
    lines.push(("Total cost of home", money(total_cost)));
    let kind = args.str("schedule")?;
    let (schedule_text, schedule) = schedule_output(&rows, kind);
    let mut text = report(&lines);
    if !schedule_text.is_empty() {
        text = format!("{text}\n\n{schedule_text}");
    }
    Ok(Output::with(
        text,
        json!({
            "price": clean(price),
            "down_payment": clean(down),
            "down_percent": clean(down / price * 100.0),
            "loan_amount": clean(loan),
            "annual_rate": clean(rate),
            "months": months,
            "principal_and_interest": clean(base),
            "extra_payment": clean(extra),
            "monthly_property_tax": clean(tax),
            "monthly_insurance": clean(insurance),
            "monthly_hoa": clean(hoa),
            "monthly_pmi": clean(pmi_now),
            "pmi_months": pmi_months,
            "total_monthly_payment": clean(total_monthly),
            "total_interest": clean(total_interest),
            "interest_saved": clean(plain_interest - total_interest),
            "payoff_months": rows.len(),
            "total_cost": clean(total_cost),
            "schedule": schedule,
        }),
    ))
}

fn simple_interest(args: &Args) -> Result<Output> {
    let principal = args.f64("principal")?;
    let rate = args.f64("rate")?;
    let years = args.f64("years")?;
    let interest = principal * rate / 100.0 * years;
    let total = principal + interest;
    let text = report(&[
        ("Interest", money(interest)),
        ("Total amount", money(total)),
        ("Interest per year", money(principal * rate / 100.0)),
    ]);
    Ok(Output::with(
        text,
        json!({ "principal": clean(principal), "rate": clean(rate), "years": clean(years), "interest": clean(interest), "total": clean(total), "interest_per_year": clean(principal * rate / 100.0) }),
    ))
}

fn growth_factor(rate: f64, periods: Option<f64>, years: f64) -> f64 {
    match periods {
        Some(n) => (1.0 + rate / n).powf(n * years),
        None => (rate * years).exp(),
    }
}

fn compound_balance(
    principal: f64,
    contribution: f64,
    rate: f64,
    periods: Option<f64>,
    years: f64,
) -> (f64, f64) {
    let months = (years * 12.0 + 1e-9).floor() as u32;
    let mut balance = principal * growth_factor(rate, periods, years);
    let mut contributed = principal;
    for month in 1..=months {
        let remaining = years - f64::from(month) / 12.0;
        balance += contribution * growth_factor(rate, periods, remaining.max(0.0));
        contributed += contribution;
    }
    (balance, contributed)
}

fn compound_interest(args: &Args) -> Result<Output> {
    let principal = args.f64("principal")?;
    let rate_percent = args.f64("rate")?;
    let rate = rate_percent / 100.0;
    let years = args.f64("years")?;
    let contribution = args.f64("contribution")?;
    let compounding = args.str("compounding")?;
    let periods = match compounding {
        "annually" => Some(1.0),
        "semiannually" => Some(2.0),
        "quarterly" => Some(4.0),
        "monthly" => Some(12.0),
        "weekly" => Some(52.0),
        "daily" => Some(365.0),
        _ => None,
    };
    let (balance, contributed) = compound_balance(principal, contribution, rate, periods, years);
    let balance = finite(balance, "the final balance")?;
    let interest = balance - contributed;
    let effective = (growth_factor(rate, periods, 1.0) - 1.0) * 100.0;
    let mut rows = Vec::new();
    let mut yearly = Vec::new();
    let whole_years = years.floor() as u32;
    let mut previous = principal;
    for year in 1..=whole_years.min(100) {
        let (value, paid) =
            compound_balance(principal, contribution, rate, periods, f64::from(year));
        let earned = value - previous - contribution * 12.0;
        previous = value;
        rows.push(vec![
            year.to_string(),
            money(paid),
            money(earned),
            money(value - paid),
            money(value),
        ]);
        yearly.push(json!({ "year": year, "contributed": clean(paid), "interest_this_year": clean(earned), "total_interest": clean(value - paid), "balance": clean(value) }));
    }
    let mut text = report(&[
        ("Final balance", money(balance)),
        ("Total contributed", money(contributed)),
        ("Interest earned", money(interest)),
        ("Effective annual rate", pct(effective)),
    ]);
    if !rows.is_empty() {
        text = format!(
            "{text}\n\n{}",
            table(
                &[
                    "year",
                    "contributed",
                    "interest",
                    "total interest",
                    "balance"
                ],
                &rows
            )
        );
    }
    Ok(Output::with(
        text,
        json!({
            "principal": clean(principal),
            "rate": clean(rate_percent),
            "years": clean(years),
            "compounding": compounding,
            "monthly_contribution": clean(contribution),
            "final_balance": clean(balance),
            "total_contributed": clean(contributed),
            "interest_earned": clean(interest),
            "effective_annual_rate": clean(effective),
            "yearly": yearly,
        }),
    ))
}

fn cagr(args: &Args) -> Result<Output> {
    let start = args.f64("start")?;
    let end = args.f64("end")?;
    let years = args.f64("years")?;
    if start <= 0.0 {
        return Err(bad("`start` must be greater than zero"));
    }
    let multiple = end / start;
    let rate = (multiple.powf(1.0 / years) - 1.0) * 100.0;
    let text = report(&[
        ("CAGR", pct(rate)),
        ("Total growth", pct((multiple - 1.0) * 100.0)),
        ("Multiple", format!("{}x", num(multiple))),
    ]);
    Ok(Output::with(
        text,
        json!({ "start": clean(start), "end": clean(end), "years": clean(years), "cagr": clean(rate), "total_growth": clean((multiple - 1.0) * 100.0), "multiple": clean(multiple) }),
    ))
}

fn sip_calculator(args: &Args) -> Result<Output> {
    let monthly = args.f64("monthly")?;
    let rate = args.f64("rate")?;
    let years = args.int("years")? as u32;
    let step_up = args.f64("step_up")?;
    let i = rate / 100.0 / 12.0;
    let mut balance = 0.0;
    let mut invested = 0.0;
    let mut contribution = monthly;
    let mut rows = Vec::new();
    let mut yearly = Vec::new();
    for year in 1..=years {
        for _ in 0..12 {
            balance = (balance + contribution) * (1.0 + i);
            invested += contribution;
        }
        rows.push(vec![
            year.to_string(),
            money(contribution),
            money(invested),
            money(balance - invested),
            money(balance),
        ]);
        yearly.push(json!({ "year": year, "monthly": clean(contribution), "invested": clean(invested), "gains": clean(balance - invested), "value": clean(balance) }));
        contribution *= 1.0 + step_up / 100.0;
    }
    let balance = finite(balance, "the maturity value")?;
    let gains = balance - invested;
    let text = format!(
        "{}\n\n{}",
        report(&[
            ("Maturity value", money(balance)),
            ("Total invested", money(invested)),
            ("Estimated gains", money(gains)),
            ("Wealth gain", pct(gains / invested * 100.0)),
        ]),
        table(&["year", "monthly", "invested", "gains", "value"], &rows)
    );
    Ok(Output::with(
        text,
        json!({
            "monthly": clean(monthly),
            "rate": clean(rate),
            "years": years,
            "step_up": clean(step_up),
            "monthly_rate": clean(i),
            "maturity_value": clean(balance),
            "invested": clean(invested),
            "gains": clean(gains),
            "yearly": yearly,
        }),
    ))
}

fn inflation(args: &Args) -> Result<Output> {
    let amount = args.f64("amount")?;
    let rate = args.f64("rate")?;
    let years = args.f64("years")?;
    let factor = finite((1.0 + rate / 100.0).powf(years), "the inflation factor")?;
    let future_cost = amount * factor;
    let purchasing_power = amount / factor;
    let cumulative = (factor - 1.0) * 100.0;
    let text = report(&[
        ("Future cost of the same goods", money(future_cost)),
        ("Future value of today's money", money(purchasing_power)),
        ("Cumulative inflation", pct(cumulative)),
        if factor >= 1.0 {
            ("Purchasing power lost", pct((1.0 - 1.0 / factor) * 100.0))
        } else {
            ("Purchasing power gained", pct((1.0 / factor - 1.0) * 100.0))
        },
    ]);
    Ok(Output::with(
        text,
        json!({
            "amount": clean(amount),
            "rate": clean(rate),
            "years": clean(years),
            "factor": clean(factor),
            "future_cost": clean(future_cost),
            "purchasing_power": clean(purchasing_power),
            "cumulative_inflation": clean(cumulative),
            "purchasing_power_lost": clean((1.0 - 1.0 / factor) * 100.0),
        }),
    ))
}

fn savings_goal(args: &Args) -> Result<Output> {
    one_of(args, &["years", "monthly"])?;
    let goal = args.f64("goal")?;
    let current = args.f64("current")?;
    let rate = args.f64("rate")?;
    let i = rate / 100.0 / 12.0;
    if current >= goal {
        return Ok(Output::with(
            format!(
                "Already reached: {} saved of a {} goal",
                money(current),
                money(goal)
            ),
            json!({ "goal": clean(goal), "current": clean(current), "reached": true, "monthly_needed": 0.0, "months": 0 }),
        ));
    }
    if let Some(years) = args.opt_f64("years") {
        let months = (years * 12.0).round().max(1.0);
        let growth = (1.0 + i).powf(months);
        let grown_current = current * growth;
        let remaining = (goal - grown_current).max(0.0);
        let needed = if remaining == 0.0 {
            0.0
        } else if i == 0.0 {
            remaining / months
        } else {
            remaining * i / (growth - 1.0)
        };
        let deposits = needed * months;
        let interest = goal.max(grown_current) - current - deposits;
        let text = report(&[
            ("Save every month", money(needed)),
            ("Months", num(months)),
            ("Total deposits", money(deposits)),
            ("Interest earned", money(interest.max(0.0))),
        ]);
        return Ok(Output::with(
            text,
            json!({ "goal": clean(goal), "current": clean(current), "rate": clean(rate), "months": months as u32, "monthly_needed": clean(needed), "total_deposits": clean(deposits), "interest": clean(interest.max(0.0)), "reached": false }),
        ));
    }
    let monthly = args.f64("monthly")?;
    let mut balance = current;
    let mut months = 0u32;
    while balance < goal {
        if months >= 1200 {
            return Err(bad(
                "the goal is not reached within 100 years at that monthly amount",
            ));
        }
        balance = balance * (1.0 + i) + monthly;
        months += 1;
    }
    let deposits = monthly * f64::from(months);
    let interest = balance - current - deposits;
    let text = report(&[
        ("Time to goal", duration_text(months as usize)),
        ("Months", months.to_string()),
        ("Final balance", money(balance)),
        ("Total deposits", money(deposits)),
        ("Interest earned", money(interest)),
    ]);
    Ok(Output::with(
        text,
        json!({ "goal": clean(goal), "current": clean(current), "rate": clean(rate), "monthly": clean(monthly), "months": months, "final_balance": clean(balance), "total_deposits": clean(deposits), "interest": clean(interest), "reached": false }),
    ))
}

fn rule_of_72(args: &Args) -> Result<Output> {
    one_of(args, &["rate", "years"])?;
    if let Some(rate) = args.opt_f64("rate") {
        let exact = 2f64.ln() / (1.0 + rate / 100.0).ln();
        let text = report(&[
            ("Rule of 72", format!("{} years", num(72.0 / rate))),
            ("Rule of 70", format!("{} years", num(70.0 / rate))),
            ("Rule of 69.3", format!("{} years", num(69.3 / rate))),
            (
                "Exact (annual compounding)",
                format!("{} years", num(exact)),
            ),
        ]);
        return Ok(Output::with(
            text,
            json!({ "rate": clean(rate), "rule72": clean(72.0 / rate), "rule70": clean(70.0 / rate), "rule693": clean(69.3 / rate), "exact_years": clean(exact) }),
        ));
    }
    let years = args.f64("years")?;
    let exact = (2f64.powf(1.0 / years) - 1.0) * 100.0;
    let text = report(&[
        ("Rule of 72", pct(72.0 / years)),
        ("Exact rate (annual compounding)", pct(exact)),
    ]);
    Ok(Output::with(
        text,
        json!({ "years": clean(years), "rule72_rate": clean(72.0 / years), "exact_rate": clean(exact) }),
    ))
}

fn unit_price(args: &Args) -> Result<Output> {
    let per = args.f64("per")?;
    let mut items = Vec::new();
    for (index, line) in args
        .str("items")?
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .enumerate()
    {
        let (label, body) = match line.split_once(':') {
            Some((label, body)) => (label.trim().to_owned(), body),
            None => (format!("Item {}", index + 1), line),
        };
        let (price_text, quantity_text) = body.split_once('/').ok_or_else(|| {
            bad(format!(
                "line {}: \"{line}\" needs `price / quantity`",
                index + 1
            ))
        })?;
        let price = parse_number(
            price_text
                .trim()
                .trim_start_matches(['$', '€', '£', '¥', '₹']),
            "items",
        )?;
        let quantity_text = quantity_text.trim();
        let number_end = quantity_text
            .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '_'))
            .unwrap_or(quantity_text.len());
        let quantity = parse_number(quantity_text.get(..number_end).unwrap_or_default(), "items")?;
        let unit = quantity_text
            .get(number_end..)
            .unwrap_or_default()
            .trim()
            .to_owned();
        if price < 0.0 || quantity <= 0.0 {
            return Err(bad(format!(
                "line {}: price must not be negative and quantity must be above zero",
                index + 1
            )));
        }
        items.push((label, price, quantity, unit, price / quantity * per));
    }
    if items.is_empty() {
        return Err(bad("`items` has no lines"));
    }
    if items.len() > 1000 {
        return Err(bad("compare at most 1000 items"));
    }
    items.sort_by(|a, b| a.4.total_cmp(&b.4));
    let best = items.first().map_or(0.0, |item| item.4);
    let per_label = if per == 1.0 {
        "unit price".to_owned()
    } else {
        format!("price per {}", num(per))
    };
    let rows: Vec<Vec<String>> = items
        .iter()
        .enumerate()
        .map(|(rank, (label, price, quantity, unit, value))| {
            vec![
                (rank + 1).to_string(),
                label.clone(),
                money(*price),
                format!(
                    "{}{}{unit}",
                    num(*quantity),
                    if unit.is_empty() { "" } else { " " }
                ),
                format!("{:.4}", value),
                if rank == 0 {
                    "best".to_owned()
                } else {
                    format!("+{}", pct((value / best - 1.0) * 100.0))
                },
            ]
        })
        .collect();
    let text = table(
        &["#", "item", "price", "quantity", &per_label, "vs best"],
        &rows,
    );
    Ok(Output::with(
        text,
        json!({
            "per": clean(per),
            "best": items.first().map(|item| item.0.clone()),
            "items": items.iter().map(|(label, price, quantity, unit, value)| json!({ "label": label, "price": clean(*price), "quantity": clean(*quantity), "unit": unit, "unit_price": clean(*value), "percent_above_best": clean(if best == 0.0 { 0.0 } else { (value / best - 1.0) * 100.0 }) })).collect::<Vec<_>>(),
        }),
    ))
}

fn discount(args: &Args) -> Result<Output> {
    let price = args.f64("price")?;
    let tax = args.f64("tax")?;
    let percents = super::split_items(args.str("discounts")?)
        .into_iter()
        .map(|item| {
            let value = parse_number(item.trim_end_matches('%'), "discounts")?;
            if (0.0..=100.0).contains(&value) {
                Ok(value)
            } else {
                Err(bad(format!(
                    "`discounts`: {item} is not a percent from 0 to 100"
                )))
            }
        })
        .collect::<Result<Vec<f64>>>()?;
    if percents.is_empty() || percents.len() > 20 {
        return Err(bad("give 1 to 20 discount percents"));
    }
    let mut current = price;
    let mut steps = Vec::new();
    let mut rows = Vec::new();
    for percent in &percents {
        let off = current * percent / 100.0;
        current -= off;
        rows.push(vec![pct(*percent), money(off), money(current)]);
        steps.push(json!({ "percent": clean(*percent), "amount_off": clean(off), "price_after": clean(current) }));
    }
    let saved = price - current;
    let effective = if price == 0.0 {
        0.0
    } else {
        saved / price * 100.0
    };
    let tax_amount = current * tax / 100.0;
    let mut lines = vec![
        ("Original price", money(price)),
        ("Sale price", money(current)),
        ("You save", money(saved)),
        ("Effective discount", pct(effective)),
    ];
    if tax > 0.0 {
        lines.push(("Tax", money(tax_amount)));
        lines.push(("Total with tax", money(current + tax_amount)));
    }
    let mut text = report(&lines);
    if percents.len() > 1 {
        text = format!(
            "{text}\n\n{}",
            table(&["discount", "amount off", "price after"], &rows)
        );
    }
    Ok(Output::with(
        text,
        json!({
            "price": clean(price),
            "sale_price": clean(current),
            "saved": clean(saved),
            "effective_discount": clean(effective),
            "tax_rate": clean(tax),
            "tax": clean(tax_amount),
            "total": clean(current + tax_amount),
            "steps": steps,
        }),
    ))
}

fn tip(args: &Args) -> Result<Output> {
    let bill = args.f64("bill")?;
    let tip_percent = args.f64("tip")?;
    let people = args.int("people")? as f64;
    let tip_amount = bill * tip_percent / 100.0;
    let total = bill + tip_amount;
    let exact_share = total / people;
    let share = if args.bool("round_up") {
        (exact_share - 1e-9).ceil()
    } else {
        exact_share
    };
    let mut lines = vec![("Bill", money(bill))];
    if tip_percent > 0.0 {
        lines.push((
            "Tip",
            format!("{} ({})", money(tip_amount), pct(tip_percent)),
        ));
    }
    lines.push(("Total", money(total)));
    if people > 1.0 {
        lines.push(("Each person pays", money(share)));
        lines.push(("Tip per person", money(tip_amount / people)));
    }
    if args.bool("round_up") {
        lines.push(("Collected after rounding", money(share * people)));
    }
    Ok(Output::with(
        report(&lines),
        json!({
            "bill": clean(bill),
            "tip_percent": clean(tip_percent),
            "tip": clean(tip_amount),
            "total": clean(total),
            "people": people as u32,
            "per_person": clean(share),
            "per_person_exact": clean(exact_share),
            "tip_per_person": clean(tip_amount / people),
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
    fn mortgage_matches_reference() {
        let out = run(
            "mortgage-calculator",
            json!({ "price": 250000, "down_payment": 50000, "rate": 6.5, "years": 30 }),
        )
        .unwrap();
        close(&out.data["principal_and_interest"], 1264.14, 0.005);
        close(&out.data["total_interest"], 255088.98, 1.0);
        assert_eq!(out.data["schedule"].as_array().unwrap().len(), 30);
        close(&out.data["schedule"][29]["balance"], 0.0, 1e-9);
        let out = run(
            "mortgage-calculator",
            json!({ "price": 250000, "down_payment": 50000, "rate": 6.5, "extra_payment": 200 }),
        )
        .unwrap();
        assert!(out.data["payoff_months"].as_u64().unwrap() < 360);
        assert!(out.data["interest_saved"].as_f64().unwrap() > 50000.0);
    }

    #[test]
    fn loans() {
        let out = run(
            "loan-calculator",
            json!({ "principal": 100000, "rate": 6, "years": 30 }),
        )
        .unwrap();
        close(&out.data["monthly_payment"], 599.55, 0.005);
        let out = run(
            "emi-calculator",
            json!({ "principal": 1000000, "rate": 10.5, "months": 240, "schedule": "monthly" }),
        )
        .unwrap();
        close(&out.data["monthly_payment"], 9983.80, 0.01);
        assert_eq!(out.data["schedule"].as_array().unwrap().len(), 240);
        let out = run(
            "loan-calculator",
            json!({ "principal": 1200, "rate": 0, "months": 12 }),
        )
        .unwrap();
        close(&out.data["monthly_payment"], 100.0, 1e-9);
        assert!(run("loan-calculator", json!({ "principal": 1000, "rate": 5 })).is_err());
        assert!(
            run(
                "loan-calculator",
                json!({ "principal": 1000, "rate": 5, "years": 1.01 })
            )
            .is_err()
        );
        assert!(
            run(
                "loan-calculator",
                json!({ "principal": -5, "rate": 5, "years": 1 })
            )
            .is_err()
        );
    }

    #[test]
    fn growth() {
        let out = run(
            "compound-interest",
            json!({ "principal": 1000, "rate": 5, "years": 10, "compounding": "annually" }),
        )
        .unwrap();
        close(&out.data["final_balance"], 1628.894627, 1e-5);
        let out = run(
            "compound-interest",
            json!({ "principal": 1000, "rate": 5, "years": 10, "compounding": "continuously" }),
        )
        .unwrap();
        close(&out.data["final_balance"], 1648.721271, 1e-5);
        let out = run("compound-interest", json!({ "principal": 0, "rate": 12, "years": 1, "compounding": "monthly", "contribution": 100 })).unwrap();
        close(&out.data["final_balance"], 1268.250301, 1e-5);
        let out = run(
            "cagr-calculator",
            json!({ "start": 10000, "end": 19500, "years": 3 }),
        )
        .unwrap();
        close(&out.data["cagr"], 24.9333, 1e-4);
        let out = run(
            "sip-calculator",
            json!({ "monthly": 10000, "rate": 12, "years": 10 }),
        )
        .unwrap();
        close(&out.data["maturity_value"], 2323390.76, 0.5);
        close(&out.data["invested"], 1200000.0, 1e-6);
        let out = run(
            "simple-interest",
            json!({ "principal": 5000, "rate": 4, "years": 3 }),
        )
        .unwrap();
        close(&out.data["interest"], 600.0, 1e-9);
        let out = run(
            "inflation-calculator",
            json!({ "amount": 100, "rate": 3, "years": 10 }),
        )
        .unwrap();
        close(&out.data["future_cost"], 134.391638, 1e-5);
        let out = run("rule-of-72", json!({ "rate": 8 })).unwrap();
        close(&out.data["rule72"], 9.0, 1e-12);
        close(&out.data["exact_years"], 9.00646, 1e-5);
        let out = run("savings-goal", json!({ "goal": 12000, "years": 1 })).unwrap();
        close(&out.data["monthly_needed"], 1000.0, 1e-9);
        let out = run("savings-goal", json!({ "goal": 1000, "monthly": 300 })).unwrap();
        assert_eq!(out.data["months"], 4);
    }

    #[test]
    fn shopping() {
        let out = run(
            "discount-calculator",
            json!({ "price": 100, "discounts": "20, 10" }),
        )
        .unwrap();
        close(&out.data["sale_price"], 72.0, 1e-9);
        close(&out.data["effective_discount"], 28.0, 1e-9);
        let out = run(
            "tip-calculator",
            json!({ "bill": 80, "tip": 20, "people": 3 }),
        )
        .unwrap();
        close(&out.data["total"], 96.0, 1e-9);
        close(&out.data["per_person"], 32.0, 1e-9);
        let out = run(
            "split-bill",
            json!({ "bill": 100, "people": 3, "round_up": true }),
        )
        .unwrap();
        close(&out.data["per_person"], 34.0, 1e-9);
        let out = run(
            "unit-price",
            json!({ "items": "Small: 2.49 / 500 g\nLarge: 4.29/1000 g", "per": 100 }),
        )
        .unwrap();
        assert_eq!(out.data["best"], "Large");
        close(&out.data["items"][0]["unit_price"], 0.429, 1e-9);
        assert!(run("unit-price", json!({ "items": "2.49" })).is_err());
    }

    #[test]
    fn exact_reference_values() {
        let out = run(
            "loan-calculator",
            json!({ "principal": 200000, "rate": 6.5, "years": 15 }),
        )
        .unwrap();
        close(&out.data["monthly_payment"], 1742.21473059, 1e-6);
        close(&out.data["total_interest"], 113598.651507, 1e-4);
        assert!(
            out.text.contains("Payments:         180 (15 years)"),
            "{}",
            out.text
        );
        let out = run(
            "loan-calculator",
            json!({ "principal": 1, "rate": 0.0001, "months": 1 }),
        )
        .unwrap();
        assert!(out.text.contains("1 (1 month)"), "{}", out.text);
        let out = run(
            "compound-interest",
            json!({ "principal": 10000, "rate": 5, "years": 10, "compounding": "annually" }),
        )
        .unwrap();
        close(&out.data["final_balance"], 16288.946267774, 1e-6);
        let out = run(
            "compound-interest",
            json!({ "principal": 1000, "rate": 5, "years": 1, "compounding": "continuously" }),
        )
        .unwrap();
        close(&out.data["final_balance"], 1000.0 * 0.05f64.exp(), 1e-6);
        let out = run("rule-of-72", json!({ "rate": 8 })).unwrap();
        assert!(out.text.contains("9.006468342 years"), "{}", out.text);
        let out = run(
            "savings-goal",
            json!({ "goal": 10000, "current": 1000, "monthly": 500 }),
        )
        .unwrap();
        assert!(
            out.text.contains("Time to goal:     1 year 6 months"),
            "{}",
            out.text
        );
        let out = run(
            "mortgage-calculator",
            json!({ "price": 300000, "rate": 7, "years": 15, "down_payment": 15000, "pmi": 0.5 }),
        )
        .unwrap();
        assert!(
            out.text.contains("118.75 for 3 years 9 months"),
            "{}",
            out.text
        );
        assert!(
            run(
                "mortgage-calculator",
                json!({ "price": 100000, "rate": 5, "down_percent": 100 })
            )
            .is_err()
        );
    }

    #[test]
    fn extreme_but_valid_inputs_stay_finite() {
        let out = run(
            "loan-calculator",
            json!({ "principal": 1e12, "rate": 100, "months": 1200 }),
        )
        .unwrap();
        close(&out.data["monthly_payment"], 1e12 / 12.0, 1.0);
        let out = run(
            "compound-interest",
            json!({ "principal": 1e12, "rate": 100, "years": 100, "compounding": "daily" }),
        )
        .unwrap();
        assert!(out.data["final_balance"].as_f64().unwrap().is_finite());
        let out = run(
            "sip-calculator",
            json!({ "monthly": 1e10, "rate": 100, "years": 60, "step_up": 100 }),
        )
        .unwrap();
        assert!(out.data["maturity_value"].as_f64().unwrap().is_finite());
        let out = run(
            "inflation-calculator",
            json!({ "amount": 1000, "rate": -50, "years": 10 }),
        )
        .unwrap();
        close(&out.data["future_cost"], 0.9765625, 1e-12);
        assert!(
            out.text
                .contains("Purchasing power gained:        102,300%"),
            "{}",
            out.text
        );
        let out = run(
            "inflation-calculator",
            json!({ "amount": 1000, "rate": 3, "years": 0 }),
        )
        .unwrap();
        close(&out.data["future_cost"], 1000.0, 1e-9);
        let out = run(
            "discount-calculator",
            json!({ "price": 100, "discounts": "100, 50" }),
        )
        .unwrap();
        close(&out.data["sale_price"], 0.0, 1e-12);
        assert!(
            run(
                "discount-calculator",
                json!({ "price": 100, "discounts": "150" })
            )
            .is_err()
        );
        assert!(run("savings-goal", json!({ "goal": 1e12, "monthly": 0.01 })).is_err());
        assert!(
            run(
                "cagr-calculator",
                json!({ "start": 0, "end": 100, "years": 1 })
            )
            .is_err()
        );
        let out = run(
            "cagr-calculator",
            json!({ "start": 100, "end": 0, "years": 1 }),
        )
        .unwrap();
        close(&out.data["cagr"], -100.0, 1e-9);
    }
}
