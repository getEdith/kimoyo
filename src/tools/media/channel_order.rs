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
