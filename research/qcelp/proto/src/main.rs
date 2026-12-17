mod craft;
mod layout;
mod qcelp;

use std::fs;

fn le32(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

fn qcp_packets(data: &[u8]) -> Vec<Vec<u8>> {
    let mut at = 12;
    let mut packets = Vec::new();
    let mut variable = false;
    let mut fixed_size = 0usize;
    while at + 8 <= data.len() {
        let id = &data[at..at + 4];
        let size = le32(data, at + 4);
        let body = &data[at + 8..(at + 8 + size).min(data.len())];
        match id {
            b"fmt " => fixed_size = u16::from_le_bytes([body[102], body[103]]) as usize,
            b"vrat" => variable = le32(body, 0) != 0,
            b"data" => {
                let mut p = 0;
                while p < body.len() {
                    let len = if variable {
                        match qcelp::frame_len(body[p]) {
                            Some(l) => l,
                            None => {
                                packets.push(vec![14]);
                                p += 1;
                                continue;
                            }
                        }
                    } else {
                        fixed_size
                    };
                    if p + len > body.len() {
                        break;
                    }
                    packets.push(body[p..p + len].to_vec());
                    p += len;
                }
            }
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    packets
}

fn read_f32(path: &str) -> Vec<f32> {
    fs::read(path)
        .unwrap()
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
        .collect()
}

fn packets_from_dump(path: &str) -> Vec<Vec<u8>> {
    let data = fs::read(path).unwrap();
    let mut out = Vec::new();
    let mut p = 0;
    while p + 2 <= data.len() {
        let len = u16::from_le_bytes([data[p], data[p + 1]]) as usize;
        p += 2;
        let sample = &data[p..p + len];
        p += len;
        let mut q = 0;
        while q < sample.len() {
            match qcelp::frame_len(sample[q]) {
                Some(l) if q + l <= sample.len() => {
                    out.push(sample[q..q + l].to_vec());
                    q += l;
                }
                _ => {
                    out.push(sample[q..].to_vec());
                    break;
                }
            }
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args[1] == "craft" {
        let spec = fs::read_to_string(&args[2]).unwrap();
        fs::write(&args[3], craft::qcp(&craft::craft(&spec))).unwrap();
        return;
    }
    let input = &args[1];
    let reference = &args[2];
    let mut knobs = qcelp::Knobs::default();
    for (i, v) in args.iter().skip(3).filter(|a| !a.starts_with("--")).enumerate() {
        knobs.variant[i] = v.parse().unwrap();
    }
    let packets = if input.ends_with(".dump") {
        packets_from_dump(input)
    } else {
        qcp_packets(&fs::read(input).unwrap())
    };
    let mut decoder = qcelp::Decoder::new(knobs);
    let mut out = Vec::new();
    let mut counts = [0usize; 6];
    let mut rates = Vec::new();
    for packet in &packets {
        let mut frame = [0f64; qcelp::FRAME];
        let rate = decoder.decode(packet, &mut frame);
        rates.push(rate);
        counts[rate as usize] += 1;
        out.extend(frame.iter().map(|&v| v as f32));
    }
    let reference = read_f32(reference);
    let n = out.len().min(reference.len());
    let mut num = 0f64;
    let mut den = 0f64;
    let mut cross = 0f64;
    let mut mine = 0f64;
    for i in 0..n {
        cross += f64::from(out[i]) * f64::from(reference[i]);
        mine += f64::from(out[i]) * f64::from(out[i]);
    }
    let scale = if mine > 0.0 { cross / mine } else { 0.0 };
    let mut maxerr = 0f64;
    let mut frames_bad = 0;
    let mut first_bad = None;
    for i in 0..n {
        let r = f64::from(reference[i]);
        let e = f64::from(out[i]) * scale - r;
        num += r * r;
        den += e * e;
        maxerr = maxerr.max(e.abs());
        if e.abs() * 32768.0 > 1.0 && first_bad.is_none() {
            first_bad = Some(i / 160);
        }
    }
    for f in 0..n / 160 {
        let bad = (f * 160..f * 160 + 160)
            .any(|i| ((f64::from(out[i]) * scale - f64::from(reference[i])) * 32768.0).abs() > 1.0);
        if bad {
            frames_bad += 1;
        }
    }
    let snr = 10.0 * (num / den.max(1e-30)).log10();
    println!(
        "frames {} ref {} rates blank/8/4/2/1/er {:?} scale {:.8} 1/scale {:.3} snr {:.2} dB maxerr {:.6} bad-frames {} first-bad {:?}",
        packets.len(),
        reference.len() / 160,
        counts,
        scale,
        1.0 / scale,
        snr,
        maxerr,
        frames_bad,
        first_bad
    );
    if args.iter().any(|a| a == "--frames") {
        let mut shown = 0;
        for f in 0..n / 160 {
            let worst = (f * 160..f * 160 + 160).map(|i| ((f64::from(out[i]) - f64::from(reference[i])) * 32768.0).abs()).fold(0.0, f64::max);
            if worst > 1.0 && shown < 12 {
                let prev = if f > 0 { format!("{:?}", rates[f - 1]) } else { "-".into() };
                println!("frame {f} {:?} after {prev} worst {:.2}", rates[f], worst);
                shown += 1;
            }
        }
    }
    if let Some(arg) = args.iter().find(|a| a.starts_with("--show=")) {
        let range: Vec<usize> = arg[7..].split(':').map(|v| v.parse().unwrap()).collect();
        for i in range[0]..range[1] {
            println!("{i} ours {:10.2} ref {:10.2} ratio {:8.4}", out[i] * 32768.0 * scale as f32, reference[i] * 32768.0, reference[i] / out[i]);
        }
    }
    if let Some(path) = args.iter().find(|a| a.starts_with("--write=")) {
        let bytes: Vec<u8> = out.iter().flat_map(|v| ((v * scale as f32).to_le_bytes())).collect();
        fs::write(&path[8..], bytes).unwrap();
    }
}
