use crate::layout::{self, Field, Run};

fn field_of(name: &str) -> Field {
    match name {
        "lspv" => Field::Lspv,
        "plag" => Field::Plag,
        "pfrac" => Field::Pfrac,
        "pgain" => Field::Pgain,
        "cbindex" => Field::Cbindex,
        "cbgain" => Field::Cbgain,
        "cbsign" => Field::Cbsign,
        "lsp" => Field::Lsp,
        "cbseed" => Field::Cbseed,
        _ => panic!("field {name}"),
    }
}

fn pack(octet: u8, runs: &[Run], bytes: usize, values: &dyn Fn(Field, usize) -> u16) -> Vec<u8> {
    let mut out = vec![0u8; bytes];
    let mut position = 0;
    for &(field, index, high, low) in runs {
        let value = if field == Field::Reserved { 0 } else { values(field, usize::from(index)) };
        for bit in (low..=high).rev() {
            if (value >> bit) & 1 == 1 {
                out[position / 8] |= 0x80 >> (position % 8);
            }
            position += 1;
        }
    }
    let mut packet = vec![octet];
    packet.extend(out);
    packet
}

pub fn craft(spec: &str) -> Vec<Vec<u8>> {
    let mut packets = Vec::new();
    for line in spec.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut words = line.split_whitespace();
        let rate = words.next().unwrap();
        let mut repeat = 1;
        let mut fields: Vec<(Field, Vec<u16>)> = Vec::new();
        for word in words {
            let (name, list) = word.split_once('=').unwrap();
            if name == "x" {
                repeat = list.parse().unwrap();
                continue;
            }
            fields.push((field_of(name), list.split(',').map(|v| v.parse().unwrap()).collect()));
        }
        let values = |field: Field, index: usize| -> u16 {
            fields
                .iter()
                .find(|(f, _)| *f == field)
                .map_or(0, |(_, list)| list[index.min(list.len() - 1)])
        };
        let packet = match rate {
            "full" => pack(4, layout::FULL, 34, &values),
            "half" => pack(3, layout::HALF, 16, &values),
            "quarter" => pack(2, layout::QUARTER, 7, &values),
            "eighth" => pack(1, layout::EIGHTH, 3, &values),
            "blank" => vec![0],
            "erasure" => vec![14],
            _ => panic!("rate {rate}"),
        };
        for _ in 0..repeat {
            packets.push(packet.clone());
        }
    }
    packets
}

pub fn qcp(packets: &[Vec<u8>]) -> Vec<u8> {
    let mut fmt = vec![0u8; 150];
    fmt[0] = 1;
    fmt[2..18].copy_from_slice(&[0x41, 0x6d, 0x7f, 0x5e, 0x15, 0xb1, 0xd0, 0x11, 0xba, 0x91, 0x00, 0x80, 0x5f, 0xb4, 0xb9, 0x7e]);
    fmt[18..20].copy_from_slice(&1u16.to_le_bytes());
    fmt[20..30].copy_from_slice(b"Qcelp 13K\0");
    fmt[100..102].copy_from_slice(&13000u16.to_le_bytes());
    fmt[102..104].copy_from_slice(&35u16.to_le_bytes());
    fmt[104..106].copy_from_slice(&160u16.to_le_bytes());
    fmt[106..108].copy_from_slice(&8000u16.to_le_bytes());
    fmt[108..110].copy_from_slice(&16u16.to_le_bytes());
    fmt[110..114].copy_from_slice(&5u32.to_le_bytes());
    fmt[114..124].copy_from_slice(&[34, 4, 16, 3, 7, 2, 3, 1, 0, 0]);
    let data: Vec<u8> = packets.concat();
    let mut vrat = Vec::new();
    vrat.extend(1u32.to_le_bytes());
    vrat.extend((packets.len() as u32).to_le_bytes());
    let mut body = b"QLCM".to_vec();
    for (id, chunk) in [(b"fmt ", &fmt), (b"vrat", &vrat), (b"data", &data)] {
        body.extend_from_slice(id);
        body.extend((chunk.len() as u32).to_le_bytes());
        body.extend_from_slice(chunk);
        if chunk.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut file = b"RIFF".to_vec();
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(body);
    file
}
