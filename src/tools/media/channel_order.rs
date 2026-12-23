use oxideav_core::ChannelPosition;

pub const SIX_ONE_POSITIONS: &[ChannelPosition] = &[
    ChannelPosition::FrontLeft,
    ChannelPosition::FrontRight,
    ChannelPosition::FrontCenter,
    ChannelPosition::LowFrequency,
    ChannelPosition::BackCenter,
    ChannelPosition::SideLeft,
    ChannelPosition::SideRight,
];

const IDENTITY: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

pub fn identity(channels: usize) -> &'static [usize] {
    &IDENTITY[..channels.min(IDENTITY.len())]
}

pub fn wave_mask(channels: usize) -> Option<u32> {
    match channels {
        1 => Some(0x4),
        2 => Some(0x3),
        3 => Some(0x7),
        4 => Some(0x107),
        5 => Some(0x37),
        6 => Some(0x3F),
        7 => Some(0x70F),
        8 => Some(0x63F),
        _ => None,
    }
}

pub fn vorbis_from_wave(channels: usize) -> Option<&'static [usize]> {
    match channels {
        3 => Some(&[0, 2, 1]),
        5 => Some(&[0, 2, 1, 3, 4]),
        6 => Some(&[0, 2, 1, 4, 5, 3]),
        7 => Some(&[0, 2, 1, 5, 6, 4, 3]),
        8 => Some(&[0, 2, 1, 6, 7, 4, 5, 3]),
        _ => None,
    }
}

pub fn wave_from_vorbis(channels: usize) -> Option<&'static [usize]> {
    match channels {
        3 => Some(&[0, 2, 1]),
        5 => Some(&[0, 2, 1, 3, 4]),
        6 => Some(&[0, 2, 1, 5, 3, 4]),
        7 => Some(&[0, 2, 1, 6, 5, 3, 4]),
        8 => Some(&[0, 2, 1, 7, 5, 6, 3, 4]),
        _ => None,
    }
}

pub fn alac_from_wave(channels: usize) -> Option<&'static [usize]> {
    match channels {
        3 => Some(&[2, 0, 1]),
        4 => Some(&[2, 0, 1, 3]),
        5 => Some(&[2, 0, 1, 3, 4]),
        6 => Some(&[2, 0, 1, 4, 5, 3]),
        7 => Some(&[2, 0, 1, 5, 6, 4, 3]),
        8 => Some(&[2, 6, 7, 0, 1, 4, 5, 3]),
        _ => None,
    }
}

pub fn wave_from_symphonia_alac(channels: usize) -> Option<&'static [usize]> {
    (channels == 8).then_some(&[0, 1, 2, 3, 6, 7, 4, 5])
}

pub fn aac_seven_one_from_wave() -> &'static [usize] {
    &[6, 7, 2, 3, 0, 1, 4, 5]
}

pub fn permute<T: Copy + Default>(interleaved: &mut [T], order: &[usize]) {
    let channels = order.len();
    if channels == 0 {
        return;
    }
    let mut frame_copy = [T::default(); 8];
    for frame in interleaved.chunks_exact_mut(channels) {
        frame_copy[..channels].copy_from_slice(frame);
        for (target, &source) in frame.iter_mut().zip(order) {
            *target = frame_copy[source];
        }
    }
}

#[derive(Clone, Copy)]
enum Speaker {
    Left,
    Right,
    Center,
    Lfe,
    LeftSurround,
    RightSurround,
    BackCenter,
}

fn speakers(channels: usize) -> Option<&'static [Speaker]> {
    use Speaker::{BackCenter, Center, Left, LeftSurround, Lfe, Right, RightSurround};
    match channels {
        3 => Some(&[Left, Right, Center]),
        4 => Some(&[Left, Right, Center, BackCenter]),
        5 => Some(&[Left, Right, Center, LeftSurround, RightSurround]),
        6 => Some(&[Left, Right, Center, Lfe, LeftSurround, RightSurround]),
        7 => Some(&[
            Left,
            Right,
            Center,
            Lfe,
            BackCenter,
            LeftSurround,
            RightSurround,
        ]),
        8 => Some(&[
            Left,
            Right,
            Center,
            Lfe,
            LeftSurround,
            RightSurround,
            LeftSurround,
            RightSurround,
        ]),
        _ => None,
    }
}

const ROUNDING_HEADROOM: f64 = 1.000_001;

pub fn downmix(channels: usize, to: usize) -> Option<Vec<Vec<f32>>> {
    let speakers = speakers(channels)?;
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let gains: Vec<[f64; 3]> = speakers
        .iter()
        .map(|speaker| match speaker {
            Speaker::Left => [1.0, 0.0, half],
            Speaker::Right => [0.0, 1.0, half],
            Speaker::Center => [half, half, 1.0],
            Speaker::Lfe => [0.0, 0.0, 0.0],
            Speaker::LeftSurround => [half, 0.0, 0.5],
            Speaker::RightSurround => [0.0, half, 0.5],
            Speaker::BackCenter => [0.5, 0.5, 0.5],
        })
        .collect();
    let row = |index: usize| -> Vec<f32> {
        let total = gains.iter().map(|gain| gain[index]).sum::<f64>().max(1.0) * ROUNDING_HEADROOM;
        gains
            .iter()
            .map(|gain| (gain[index] / total) as f32)
            .collect()
    };
    match to {
        1 => Some(vec![row(2)]),
        2 => Some(vec![row(0), row(1)]),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surround {
    Side,
    Back,
}

pub fn full_level(channels: usize, to: usize, surround: Surround) -> Option<Vec<Vec<f32>>> {
    let half = std::f32::consts::FRAC_1_SQRT_2;
    match (channels, to) {
        (1, _) => return Some(vec![vec![1.0]; to]),
        (2, 1) => return Some(vec![vec![half, half]]),
        (2, 2) => return Some(vec![vec![1.0, 0.0], vec![0.0, 1.0]]),
        _ => {}
    }
    let behind = if surround == Surround::Back {
        half
    } else {
        0.5
    };
    let gains: Vec<[f32; 3]> = speakers(channels)?
        .iter()
        .map(|speaker| match speaker {
            Speaker::Left => [1.0, 0.0, half],
            Speaker::Right => [0.0, 1.0, half],
            Speaker::Center => [half, half, 1.0],
            Speaker::Lfe => [0.0, 0.0, 0.0],
            Speaker::LeftSurround => [half, 0.0, behind],
            Speaker::RightSurround => [0.0, half, behind],
            Speaker::BackCenter => [0.5, 0.5, 0.5],
        })
        .collect();
    let row = |index: usize| gains.iter().map(|gain| gain[index]).collect();
    match to {
        1 => Some(vec![row(2)]),
        2 => Some(vec![row(0), row(1)]),
        _ => None,
    }
}
