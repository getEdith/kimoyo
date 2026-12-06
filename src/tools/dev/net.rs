use std::fmt::Write as _;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use anyhow::Result;
use ipnet::{IpNet, Ipv4Net, Ipv4Subnets, Ipv6Net, Ipv6Subnets};
use num_bigint::BigUint;
use serde_json::{Value, json};

use super::invalid;
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, int, short};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "subnet",
            Category::Developer,
            "IPv4 and IPv6 subnet calculator: network, broadcast, masks, host range, address count and type",
            params![
                short("address", "CIDR (192.168.1.10/24, 2001:db8::/48), IP plus netmask (10.0.0.5 255.255.255.0), or a bare IP")
                    .len(2, 100)
                    .pos(),
                int("prefix", "Prefix length when `address` has none (0 to 32 for IPv4, 0 to 128 for IPv6)", 0, 128).optional(),
            ],
            subnet,
        )
        .examples(examples![
            example("IPv4 CIDR", r##"{"address":"192.168.1.130/26"}"##).expect("broadcast            192.168.1.191"),
            example("Address with a netmask", r##"{"address":"10.20.30.40 255.255.240.0"}"##).expect("cidr                 10.20.16.0/20"),
            example("IPv6 prefix", r##"{"address":"2001:db8:abcd:12::1/48"}"##).expect("subnets64            65536"),
        ])
        .aliases(aliases![
            alias("subnet-calculator", "Calculate subnet details"),
            alias("ip-subnet-calculator", "IP subnet calculator"),
            alias("cidr-calculator", "CIDR block details"),
            alias("ipv6-calculator", "IPv6 prefix and address calculator"),
        ]),
        Tool::new(
            "cidr-split",
            Category::Developer,
            "Split a CIDR block into smaller subnets by new prefix length or by count",
            params![
                short("cidr", "Network to split, such as 10.0.0.0/16 or 2001:db8::/48").len(2, 100).pos(),
                int("new_prefix", "Prefix length of each piece", 0, 128).optional(),
                int("count", "Number of pieces wanted (rounded up to a power of two)", 2, 4096).optional(),
            ],
            cidr_split,
        )
        .examples(examples![
            example("Four equal subnets", r##"{"cidr":"10.0.0.0/24","count":4}"##).expect("10.0.0.192/26"),
            example("IPv6 by prefix length", r##"{"cidr":"2001:db8::/32","new_prefix":34}"##).expect("2001:db8:4000::/34"),
        ])
        .aliases(aliases![
            alias("cidr-splitter", "Divide a network into subnets"),
            alias("subnet-divider", "Divide a subnet into smaller ones"),
        ]),
        Tool::new(
            "ip-range-to-cidr",
            Category::Developer,
            "Turn an IP range (start and end) into the smallest list of CIDR blocks",
            params![
                short("start", "First address, or a whole range like 10.0.0.0 - 10.0.3.255").len(2, 200).pos(),
                short("end", "Last address").len(2, 100).optional(),
            ],
            ip_range_to_cidr,
        )
        .examples(examples![
            example("Range in one argument", r##"{"start":"192.168.0.10 - 192.168.0.20"}"##).expect("192.168.0.10/31\n192.168.0.12/30\n192.168.0.16/30\n192.168.0.20/32"),
            example("Start and end", r##"{"start":"10.0.0.0","end":"10.0.3.255"}"##).expect("10.0.0.0/22"),
        ])
        .aliases(aliases![alias("range-to-cidr", "IP range to CIDR blocks")]),
        Tool::new(
            "ip-convert",
            Category::Developer,
            "Convert an IP address between dotted, integer, hex, binary, IPv4-mapped IPv6 and reverse-DNS forms",
            params![short("ip", "IPv4 or IPv6 address, an integer, 0x hex, or dotted binary").len(1, 200).pos()],
            ip_convert,
        )
        .examples(examples![
            example("Dotted to every form", r##"{"ip":"192.168.0.1"}"##).expect("integer              3232235521"),
            example("Integer back to an address", r##"{"ip":"3232235521"}"##).expect("dotted               192.168.0.1"),
            example("Expand IPv6", r##"{"ip":"2001:db8::1"}"##).expect("2001:0db8:0000:0000:0000:0000:0000:0001"),
        ])
        .aliases(aliases![
            alias("ip-converter", "Convert IP address formats"),
            alias("ip-to-decimal", "IP address to integer"),
            alias("ip-to-binary", "IP address to binary"),
        ]),
    ]
}

fn parse_ip(raw: &str) -> Result<IpAddr> {
    let bare = raw.trim().trim_matches(['[', ']']);
    let bare = match bare.split_once('%') {
        Some((address, zone)) if address.contains(':') && !zone.is_empty() => address,
        _ => bare,
    };
    bare.parse::<IpAddr>()
        .map_err(|_| invalid(format!("`{}` is not an IPv4 or IPv6 address", raw.trim())))
}

fn mask_to_prefix(mask: Ipv4Addr) -> Result<u8> {
    let bits = u32::from(mask);
    let prefix = bits.leading_ones();
    if bits.checked_shl(prefix).unwrap_or(0) != 0 {
        return Err(invalid(format!("{mask} is not a contiguous netmask")));
    }
    Ok(prefix as u8)
}

fn parse_net(raw: &str, prefix: Option<i64>) -> Result<(IpAddr, u8)> {
    let text = raw.trim();
    let (address, mask) = match text.split_once('/') {
        Some((address, mask)) => (address.trim(), Some(mask.trim())),
        None => match text.split_once(char::is_whitespace) {
            Some((address, mask)) => (address.trim(), Some(mask.trim())),
            None => (text, None),
        },
    };
    let ip = parse_ip(address)?;
    let max = if ip.is_ipv4() { 32 } else { 128 };
    let length = match mask {
        Some(mask) if mask.contains('.') => match mask.parse::<Ipv4Addr>() {
            Ok(mask) if ip.is_ipv4() => mask_to_prefix(mask)?,
            _ => return Err(invalid(format!("`{mask}` is not an IPv4 netmask"))),
        },
        Some(mask) => mask
            .parse::<u8>()
            .ok()
            .filter(|length| *length <= max)
            .ok_or_else(|| invalid(format!("prefix `/{mask}` must be 0 to {max}")))?,
        None => match prefix {
            Some(length) if length <= i64::from(max) => length as u8,
            Some(length) => {
                return Err(invalid(format!(
                    "`prefix` {length} is too long for this address; maximum {max}"
                )));
            }
            None => max,
        },
    };
    Ok((ip, length))
}

fn ipv4_kind(ip: Ipv4Addr) -> &'static str {
    let octets = ip.octets();
    if ip.is_unspecified() {
        "unspecified"
    } else if ip.is_loopback() {
        "loopback"
    } else if ip.is_private() {
        "private (RFC 1918)"
    } else if ip.is_link_local() {
        "link-local"
    } else if octets[0] == 100 && (64..128).contains(&octets[1]) {
        "shared address space (CGNAT, RFC 6598)"
    } else if ip.is_multicast() {
        "multicast"
    } else if ip.is_broadcast() {
        "broadcast"
    } else if ip.is_documentation() {
        "documentation (TEST-NET)"
    } else if octets[0] == 198 && (octets[1] == 18 || octets[1] == 19) {
        "benchmarking (RFC 2544)"
    } else if octets[0] >= 240 {
        "reserved"
    } else {
        "public"
    }
}

fn ipv6_kind(ip: Ipv6Addr) -> &'static str {
    let segments = ip.segments();
    if ip.is_unspecified() {
        "unspecified"
    } else if ip.is_loopback() {
        "loopback"
    } else if segments[0] & 0xffc0 == 0xfe80 {
        "link-local"
    } else if segments[0] & 0xfe00 == 0xfc00 {
        "unique local (ULA)"
    } else if segments[0] & 0xff00 == 0xff00 {
        "multicast"
    } else if segments[0] == 0x2001 && segments[1] == 0x0db8 {
        "documentation"
    } else if ip.to_ipv4_mapped().is_some() {
        "IPv4-mapped"
    } else if segments[0] == 0x0064 && segments[1] == 0xff9b {
        "NAT64"
    } else if segments[0] == 0x2002 {
        "6to4"
    } else if segments[0] == 0x2001 && segments[1] == 0 {
        "Teredo"
    } else if segments[0] & 0xe000 == 0x2000 {
        "global unicast"
    } else {
        "reserved"
    }
}

fn ipv4_class(ip: Ipv4Addr) -> &'static str {
    match ip.octets()[0] {
        0..=127 => "A",
        128..=191 => "B",
        192..=223 => "C",
        224..=239 => "D (multicast)",
        _ => "E (reserved)",
    }
}

fn dotted_binary(ip: Ipv4Addr) -> String {
    ip.octets()
        .iter()
        .map(|octet| format!("{octet:08b}"))
        .collect::<Vec<_>>()
        .join(".")
}

fn expanded(ip: Ipv6Addr) -> String {
    ip.segments()
        .iter()
        .map(|segment| format!("{segment:04x}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn ptr_v4(ip: Ipv4Addr, octets: usize) -> String {
    let parts: Vec<String> = ip
        .octets()
        .iter()
        .take(octets)
        .rev()
        .map(ToString::to_string)
        .collect();
    if parts.is_empty() {
        "in-addr.arpa".to_owned()
    } else {
        format!("{}.in-addr.arpa", parts.join("."))
    }
}

fn ptr_v6(ip: Ipv6Addr, nibbles: usize) -> String {
    let hex = ip
        .segments()
        .iter()
        .fold(String::new(), |mut out, segment| {
            let _ = write!(out, "{segment:04x}");
            out
        });
    let parts: Vec<String> = hex
        .chars()
        .take(nibbles)
        .collect::<Vec<_>>()
        .iter()
        .rev()
        .map(ToString::to_string)
        .collect();
    if parts.is_empty() {
        "ip6.arpa".to_owned()
    } else {
        format!("{}.ip6.arpa", parts.join("."))
    }
}

fn v4_report(ip: Ipv4Addr, prefix: u8) -> Result<Value> {
    let net = Ipv4Net::new(ip, prefix)?;
    let total = 1u64 << (32 - u32::from(prefix));
    let (first, last, usable) = match prefix {
        32 => (net.network(), net.network(), 1),
        31 => (net.network(), net.broadcast(), 2),
        _ => (
            Ipv4Addr::from(u32::from(net.network()) + 1),
            Ipv4Addr::from(u32::from(net.broadcast()) - 1),
            total - 2,
        ),
    };
    Ok(json!({
        "version": 4,
        "address": ip.to_string(),
        "cidr": format!("{}/{prefix}", net.network()),
        "prefix": prefix,
        "network": net.network().to_string(),
        "broadcast": net.broadcast().to_string(),
        "netmask": net.netmask().to_string(),
        "wildcard": net.hostmask().to_string(),
        "first_host": first.to_string(),
        "last_host": last.to_string(),
        "total_addresses": total,
        "usable_hosts": usable,
        "class": ipv4_class(ip),
        "type": ipv4_kind(ip),
        "binary_address": dotted_binary(ip),
        "binary_netmask": dotted_binary(net.netmask()),
        "hex_address": format!("0x{:08X}", u32::from(ip)),
        "integer_range": [u32::from(net.network()), u32::from(net.broadcast())],
        "reverse_zone": ptr_v4(net.network(), usize::from(prefix / 8)),
        "ptr": ptr_v4(ip, 4),
    }))
}

fn v6_report(ip: Ipv6Addr, prefix: u8) -> Result<Value> {
    let net = Ipv6Net::new(ip, prefix)?;
    let total = BigUint::from(1u8) << (128 - u32::from(prefix));
    let subnets64 = if prefix <= 64 {
        Some((BigUint::from(1u8) << (64 - u32::from(prefix))).to_string())
    } else {
        None
    };
    Ok(json!({
        "version": 6,
        "address": ip.to_string(),
        "expanded": expanded(ip),
        "cidr": format!("{}/{prefix}", net.network()),
        "prefix": prefix,
        "network": net.network().to_string(),
        "network_expanded": expanded(net.network()),
        "first_address": net.network().to_string(),
        "last_address": net.broadcast().to_string(),
        "netmask": net.netmask().to_string(),
        "total_addresses": total.to_string(),
        "total_addresses_power": format!("2^{}", 128 - u32::from(prefix)),
        "subnets64": subnets64,
        "type": ipv6_kind(ip),
        "reverse_zone": ptr_v6(net.network(), usize::from(prefix / 4)),
        "ptr": ptr_v6(ip, 32),
    }))
}

fn report_text(data: &Value) -> String {
    let mut text = String::new();
    if let Some(map) = data.as_object() {
        for (key, value) in map {
            let shown = match value {
                Value::String(text) => text.clone(),
                Value::Null => continue,
                other => other.to_string(),
            };
            let _ = writeln!(text, "{key:<20} {shown}");
        }
    }
    text
}

fn subnet(args: &Args) -> Result<Output> {
    let (ip, prefix) = parse_net(args.str("address")?, args.opt_int("prefix"))?;
    let data = match ip {
        IpAddr::V4(ip) => v4_report(ip, prefix)?,
        IpAddr::V6(ip) => v6_report(ip, prefix)?,
    };
    Ok(Output::with(report_text(&data), data))
}

fn cidr_split(args: &Args) -> Result<Output> {
    let (ip, prefix) = parse_net(args.str("cidr")?, None)?;
    let net = IpNet::new(ip, prefix)?.trunc();
    let max = if ip.is_ipv4() { 32 } else { 128 };
    let new_prefix = match (args.opt_int("new_prefix"), args.opt_int("count")) {
        (Some(_), Some(_)) => return Err(invalid("pass either `new_prefix` or `count`, not both")),
        (Some(length), None) => length as u32,
        (None, Some(count)) => {
            u32::from(prefix) + (count as u64).next_power_of_two().trailing_zeros()
        }
        (None, None) => return Err(invalid("pass `new_prefix` or `count`")),
    };
    if new_prefix <= u32::from(prefix) || new_prefix > max {
        return Err(invalid(format!(
            "the new prefix must be longer than /{prefix} and at most /{max}, got /{new_prefix}"
        )));
    }
    if new_prefix - u32::from(prefix) > 12 {
        return Err(invalid(format!(
            "/{prefix} into /{new_prefix} makes more than 4096 subnets; pick a shorter prefix"
        )));
    }
    let pieces: Vec<IpNet> = net.subnets(new_prefix as u8)?.collect();
    let mut text = format!(
        "{net} split into {} subnets of /{new_prefix}:\n",
        pieces.len()
    );
    let items: Vec<Value> = pieces
        .iter()
        .map(|piece| {
            let item = match piece {
                IpNet::V4(v4) => {
                    let size = 1u64 << (32 - u32::from(v4.prefix_len()));
                    let usable = if v4.prefix_len() >= 31 { size } else { size - 2 };
                    json!({ "cidr": v4.to_string(), "first": v4.network().to_string(), "last": v4.broadcast().to_string(), "addresses": size, "usable_hosts": usable })
                }
                IpNet::V6(v6) => json!({
                    "cidr": v6.to_string(),
                    "first": v6.network().to_string(),
                    "last": v6.broadcast().to_string(),
                    "addresses": (BigUint::from(1u8) << (128 - u32::from(v6.prefix_len()))).to_string(),
                }),
            };
            let _ = writeln!(
                text,
                "  {:<20} {} - {}",
                piece.to_string(),
                item["first"].as_str().unwrap_or_default(),
                item["last"].as_str().unwrap_or_default()
            );
            item
        })
        .collect();
    Ok(Output::with(
        text,
        json!({ "network": net.to_string(), "new_prefix": new_prefix, "count": items.len(), "subnets": items }),
    ))
}

fn ip_range_to_cidr(args: &Args) -> Result<Output> {
    let raw = args.str("start")?;
    let (start, end) = if let Some(end) = args.opt_str("end") {
        (raw.to_owned(), end.to_owned())
    } else {
        let (a, b) = raw.split_once('-').ok_or_else(|| {
            invalid("pass `end`, or give `start` as a range like 10.0.0.0 - 10.0.3.255")
        })?;
        (a.to_owned(), b.to_owned())
    };
    let (start, end) = (parse_ip(&start)?, parse_ip(&end)?);
    let blocks: Vec<String> = match (start, end) {
        (IpAddr::V4(a), IpAddr::V4(b)) if a <= b => Ipv4Subnets::new(a, b, 0)
            .map(|net| net.to_string())
            .collect(),
        (IpAddr::V6(a), IpAddr::V6(b)) if a <= b => Ipv6Subnets::new(a, b, 0)
            .map(|net| net.to_string())
            .collect(),
        (IpAddr::V4(_), IpAddr::V4(_)) | (IpAddr::V6(_), IpAddr::V6(_)) => {
            return Err(invalid(format!(
                "the range end {end} comes before its start {start}"
            )));
        }
        _ => return Err(invalid("start and end must both be IPv4 or both be IPv6")),
    };
    Ok(Output::with(
        blocks.join("\n"),
        json!({ "start": start.to_string(), "end": end.to_string(), "count": blocks.len(), "cidrs": blocks }),
    ))
}

fn parse_any_ip(raw: &str) -> Result<IpAddr> {
    let text = raw.trim();
    if let Ok(ip) = parse_ip(text) {
        return Ok(ip);
    }
    let compact: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_')
        .collect();
    let parts: Vec<&str> = compact.split('.').collect();
    if parts.len() == 4
        && parts
            .iter()
            .all(|part| part.len() == 8 && part.chars().all(|c| c == '0' || c == '1'))
    {
        let mut octets = [0u8; 4];
        for (slot, part) in octets.iter_mut().zip(&parts) {
            *slot = u8::from_str_radix(part, 2).map_err(|_| invalid("bad binary octet"))?;
        }
        return Ok(IpAddr::V4(Ipv4Addr::from(octets)));
    }
    let value = if let Some(hex) = compact
        .strip_prefix("0x")
        .or_else(|| compact.strip_prefix("0X"))
    {
        u128::from_str_radix(hex, 16).ok()
    } else if let Some(bin) = compact.strip_prefix("0b") {
        u128::from_str_radix(bin, 2).ok()
    } else {
        compact.parse::<u128>().ok()
    };
    let number = value.ok_or_else(|| {
        invalid(format!(
            "`{text}` is not an IP address, integer, 0x hex or dotted binary"
        ))
    })?;
    Ok(u32::try_from(number).map_or_else(
        |_| IpAddr::V6(Ipv6Addr::from(number)),
        |small| IpAddr::V4(Ipv4Addr::from(small)),
    ))
}

fn ip_convert(args: &Args) -> Result<Output> {
    let ip = parse_any_ip(args.str("ip")?)?;
    let data = match ip {
        IpAddr::V4(v4) => {
            let number = u32::from(v4);
            let octets = v4.octets();
            json!({
                "version": 4,
                "dotted": v4.to_string(),
                "integer": number,
                "hex": format!("0x{number:08X}"),
                "dotted_hex": octets.iter().map(|o| format!("{o:02X}")).collect::<Vec<_>>().join("."),
                "binary": dotted_binary(v4),
                "octal": octets.iter().map(|o| format!("0{o:o}")).collect::<Vec<_>>().join("."),
                "ipv4_mapped": format!("::ffff:{v4}"),
                "ipv4_mapped_hex": format!("::ffff:{:x}:{:x}", number >> 16, number & 0xFFFF),
                "six_to_four": format!("2002:{:02x}{:02x}:{:02x}{:02x}::/48", octets[0], octets[1], octets[2], octets[3]),
                "ptr": ptr_v4(v4, 4),
                "type": ipv4_kind(v4),
                "class": ipv4_class(v4),
            })
        }
        IpAddr::V6(v6) => {
            let number = u128::from(v6);
            json!({
                "version": 6,
                "compressed": v6.to_string(),
                "expanded": expanded(v6),
                "integer": number.to_string(),
                "hex": format!("0x{number:032X}"),
                "binary": v6.segments().iter().map(|s| format!("{s:016b}")).collect::<Vec<_>>().join(":"),
                "embedded_ipv4": v6.to_ipv4_mapped().map(|v4| v4.to_string()),
                "ptr": ptr_v6(v6, 32),
                "type": ipv6_kind(v6),
            })
        }
    };
    Ok(Output::with(report_text(&data), data))
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn ipv4_subnets() {
        let out = run("subnet", json!({ "address": "192.168.1.130/26" })).unwrap();
        assert_eq!(out.data["network"], "192.168.1.128");
        assert_eq!(out.data["broadcast"], "192.168.1.191");
        assert_eq!(out.data["netmask"], "255.255.255.192");
        assert_eq!(out.data["wildcard"], "0.0.0.63");
        assert_eq!(out.data["first_host"], "192.168.1.129");
        assert_eq!(out.data["last_host"], "192.168.1.190");
        assert_eq!(out.data["usable_hosts"], 62);
        assert_eq!(out.data["type"], "private (RFC 1918)");
        let out = run("subnet", json!({ "address": "10.20.30.40 255.255.240.0" })).unwrap();
        assert_eq!(out.data["cidr"], "10.20.16.0/20");
        assert_eq!(out.data["total_addresses"], 4096);
        let out = run("subnet", json!({ "address": "8.8.8.8", "prefix": 31 })).unwrap();
        assert_eq!(out.data["usable_hosts"], 2);
        assert_eq!(out.data["type"], "public");
        let out = run("subnet", json!({ "address": "100.64.0.1/10" })).unwrap();
        assert_eq!(out.data["broadcast"], "100.127.255.255");
        assert!(out.data["type"].as_str().unwrap().contains("CGNAT"));
        let out = run("subnet", json!({ "address": "172.16.5.4/0" })).unwrap();
        assert_eq!(out.data["total_addresses"], 4_294_967_296_u64);
        assert!(run("subnet", json!({ "address": "10.0.0.1/33" })).is_err());
        assert!(run("subnet", json!({ "address": "10.0.0.1 255.0.255.0" })).is_err());
    }

    #[test]
    fn ipv6_subnets() {
        let out = run("subnet", json!({ "address": "2001:db8:abcd:12::1/48" })).unwrap();
        assert_eq!(out.data["network"], "2001:db8:abcd::");
        assert_eq!(
            out.data["last_address"],
            "2001:db8:abcd:ffff:ffff:ffff:ffff:ffff"
        );
        assert_eq!(out.data["subnets64"], "65536");
        assert_eq!(out.data["type"], "documentation");
        assert_eq!(out.data["reverse_zone"], "d.c.b.a.8.b.d.0.1.0.0.2.ip6.arpa");
        let out = run("subnet", json!({ "address": "fe80::1/0" })).unwrap();
        assert_eq!(
            out.data["total_addresses"],
            "340282366920938463463374607431768211456"
        );
    }

    #[test]
    fn splits_and_ranges() {
        let out = run("cidr-split", json!({ "cidr": "10.0.0.0/24", "count": 3 })).unwrap();
        assert_eq!(out.data["count"], 4);
        assert_eq!(out.data["subnets"][3]["cidr"], "10.0.0.192/26");
        assert_eq!(out.data["subnets"][0]["usable_hosts"], 62);
        let out = run(
            "cidr-split",
            json!({ "cidr": "2001:db8::/32", "new_prefix": 34 }),
        )
        .unwrap();
        assert_eq!(out.data["subnets"][1]["cidr"], "2001:db8:4000::/34");
        assert!(
            run(
                "cidr-split",
                json!({ "cidr": "10.0.0.0/8", "new_prefix": 24 })
            )
            .is_err()
        );
        let out = run(
            "ip-range-to-cidr",
            json!({ "start": "192.168.0.10 - 192.168.0.20" }),
        )
        .unwrap();
        assert_eq!(
            out.data["cidrs"],
            json!([
                "192.168.0.10/31",
                "192.168.0.12/30",
                "192.168.0.16/30",
                "192.168.0.20/32"
            ])
        );
        let out = run(
            "ip-range-to-cidr",
            json!({ "start": "10.0.0.0", "end": "10.0.3.255" }),
        )
        .unwrap();
        assert_eq!(out.text, "10.0.0.0/22");
        assert!(
            run(
                "ip-range-to-cidr",
                json!({ "start": "10.0.0.5", "end": "10.0.0.1" })
            )
            .is_err()
        );
    }

    #[test]
    fn converts_ips() {
        let out = run("ip-convert", json!({ "ip": "192.168.0.1" })).unwrap();
        assert_eq!(out.data["integer"], 3_232_235_521_u64);
        assert_eq!(out.data["hex"], "0xC0A80001");
        assert_eq!(out.data["binary"], "11000000.10101000.00000000.00000001");
        assert_eq!(out.data["ipv4_mapped"], "::ffff:192.168.0.1");
        assert_eq!(out.data["ptr"], "1.0.168.192.in-addr.arpa");
        assert_eq!(
            run("ip-convert", json!({ "ip": "3232235521" }))
                .unwrap()
                .data["dotted"],
            "192.168.0.1"
        );
        assert_eq!(
            run("ip-convert", json!({ "ip": "0xC0A80001" }))
                .unwrap()
                .data["dotted"],
            "192.168.0.1"
        );
        assert_eq!(
            run(
                "ip-convert",
                json!({ "ip": "11000000.10101000.00000000.00000001" })
            )
            .unwrap()
            .data["dotted"],
            "192.168.0.1"
        );
        let out = run("ip-convert", json!({ "ip": "2001:db8::1" })).unwrap();
        assert_eq!(
            out.data["expanded"],
            "2001:0db8:0000:0000:0000:0000:0000:0001"
        );
        assert_eq!(
            out.data["integer"],
            "42540766411282592856903984951653826561"
        );
        assert!(run("ip-convert", json!({ "ip": "999.1.1.1" })).is_err());
    }

    #[test]
    fn ipv4_edge_prefixes() {
        let out = run("subnet", json!({ "address": "0.0.0.0/0" })).unwrap();
        assert_eq!(out.data["netmask"], "0.0.0.0");
        assert_eq!(out.data["wildcard"], "255.255.255.255");
        assert_eq!(out.data["usable_hosts"], 4_294_967_294_u64);
        assert_eq!(out.data["reverse_zone"], "in-addr.arpa");
        assert_eq!(out.data["integer_range"], json!([0, 4_294_967_295_u64]));
        let out = run("subnet", json!({ "address": "10.0.0.7/31" })).unwrap();
        assert_eq!(out.data["network"], "10.0.0.6");
        assert_eq!(out.data["first_host"], "10.0.0.6");
        assert_eq!(out.data["last_host"], "10.0.0.7");
        assert_eq!(out.data["usable_hosts"], 2);
        let out = run("subnet", json!({ "address": "192.168.1.1" })).unwrap();
        assert_eq!(out.data["cidr"], "192.168.1.1/32");
        assert_eq!(out.data["first_host"], "192.168.1.1");
        assert_eq!(out.data["usable_hosts"], 1);
        assert_eq!(out.data["reverse_zone"], "1.1.168.192.in-addr.arpa");
        let out = run("subnet", json!({ "address": "10.1.2.3 0.0.0.0" })).unwrap();
        assert_eq!(out.data["prefix"], 0);
        for bad in [
            json!({ "address": "10.0.0.1", "prefix": 33 }),
            json!({ "address": "10.0.0.1/-1" }),
            json!({ "address": "10.0.0.1/abc" }),
            json!({ "address": "2001:db8:: 255.0.0.0" }),
            json!({ "address": "256.0.0.1/8" }),
        ] {
            let error = run("subnet", bad.clone()).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }

    #[test]
    fn ipv6_edge_prefixes() {
        let out = run("subnet", json!({ "address": "::/0" })).unwrap();
        assert_eq!(
            out.data["last_address"],
            "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff"
        );
        assert_eq!(out.data["netmask"], "::");
        assert_eq!(out.data["subnets64"], "18446744073709551616");
        assert_eq!(out.data["total_addresses_power"], "2^128");
        assert_eq!(out.data["reverse_zone"], "ip6.arpa");
        let out = run("subnet", json!({ "address": "2001:db8::1/128" })).unwrap();
        assert_eq!(out.data["total_addresses"], "1");
        assert!(out.data["subnets64"].is_null());
        assert_eq!(
            out.data["netmask"],
            "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff"
        );
        assert_eq!(out.data["first_address"], "2001:db8::1");
        assert_eq!(out.data["last_address"], "2001:db8::1");
        assert_eq!(
            out.data["reverse_zone"],
            "1.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa"
        );
        let out = run("subnet", json!({ "address": "::1" })).unwrap();
        assert_eq!(out.data["prefix"], 128);
        assert_eq!(out.data["type"], "loopback");
        let out = run("subnet", json!({ "address": "[fe80::1%eth0]/64" })).unwrap();
        assert_eq!(out.data["network"], "fe80::");
        let out = run("subnet", json!({ "address": "2001:db8::/64" })).unwrap();
        assert_eq!(out.data["subnets64"], "1");
        assert_eq!(
            out.data["reverse_zone"],
            "0.0.0.0.0.0.0.0.8.b.d.0.1.0.0.2.ip6.arpa"
        );
        assert!(run("subnet", json!({ "address": "::1/129" })).is_err());
    }

    #[test]
    fn split_edges() {
        let out = run(
            "cidr-split",
            json!({ "cidr": "2001:db8::/126", "new_prefix": 128 }),
        )
        .unwrap();
        assert_eq!(out.data["count"], 4);
        assert_eq!(out.data["subnets"][3]["cidr"], "2001:db8::3/128");
        assert_eq!(out.data["subnets"][3]["addresses"], "1");
        let out = run(
            "cidr-split",
            json!({ "cidr": "10.0.0.0/31", "new_prefix": 32 }),
        )
        .unwrap();
        assert_eq!(out.data["subnets"][1]["usable_hosts"], 1);
        let out = run("cidr-split", json!({ "cidr": "10.9.9.9/30", "count": 2 })).unwrap();
        assert_eq!(out.data["network"], "10.9.9.8/30");
        assert_eq!(out.data["subnets"][1]["usable_hosts"], 2);
        let out = run("cidr-split", json!({ "cidr": "::/0", "count": 4096 })).unwrap();
        assert_eq!(out.data["count"], 4096);
        assert_eq!(out.data["subnets"][4095]["cidr"], "fff0::/12");
        for bad in [
            json!({ "cidr": "10.0.0.0/24", "new_prefix": 24 }),
            json!({ "cidr": "10.0.0.0/24", "new_prefix": 33 }),
            json!({ "cidr": "10.0.0.0/32", "count": 2 }),
            json!({ "cidr": "10.0.0.0/24", "count": 2, "new_prefix": 25 }),
            json!({ "cidr": "10.0.0.0/24" }),
        ] {
            let error = run("cidr-split", bad.clone()).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }

    #[test]
    fn range_and_convert_edges() {
        let whole = |start: &str| {
            run("ip-range-to-cidr", json!({ "start": start }))
                .unwrap()
                .text
        };
        assert_eq!(whole("0.0.0.0-255.255.255.255"), "0.0.0.0/0");
        assert_eq!(
            whole(":: - ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff"),
            "::/0"
        );
        assert_eq!(whole("10.0.0.1-10.0.0.1"), "10.0.0.1/32");
        assert_eq!(
            whole("2001:db8::1 - 2001:db8::2"),
            "2001:db8::1/128\n2001:db8::2/128"
        );
        assert!(
            run(
                "ip-range-to-cidr",
                json!({ "start": "10.0.0.1", "end": "::1" })
            )
            .is_err()
        );
        assert!(run("ip-range-to-cidr", json!({ "start": "10.0.0.1" })).is_err());
        let out = run("ip-convert", json!({ "ip": "0" })).unwrap();
        assert_eq!(out.data["dotted"], "0.0.0.0");
        assert_eq!(out.data["type"], "unspecified");
        let out = run("ip-convert", json!({ "ip": "4294967295" })).unwrap();
        assert_eq!(out.data["dotted"], "255.255.255.255");
        assert_eq!(out.data["ipv4_mapped_hex"], "::ffff:ffff:ffff");
        let out = run("ip-convert", json!({ "ip": "4294967296" })).unwrap();
        assert_eq!(out.data["compressed"], "::1:0:0");
        let out = run(
            "ip-convert",
            json!({ "ip": "0xffffffffffffffffffffffffffffffff" }),
        )
        .unwrap();
        assert_eq!(
            out.data["compressed"],
            "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff"
        );
        assert_eq!(
            out.data["integer"],
            "340282366920938463463374607431768211455"
        );
        let out = run("ip-convert", json!({ "ip": "::ffff:1.2.3.4" })).unwrap();
        assert_eq!(out.data["embedded_ipv4"], "1.2.3.4");
        let out = run("ip-convert", json!({ "ip": "10.1.2.3" })).unwrap();
        assert_eq!(out.data["ipv4_mapped_hex"], "::ffff:a01:203");
        assert_eq!(out.data["six_to_four"], "2002:0a01:0203::/48");
        for bad in [
            "340282366920938463463374607431768211456",
            "1.2.3",
            "0xZZ",
            "10.0.0.1/8",
        ] {
            let error = run("ip-convert", json!({ "ip": bad })).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
    }
}
