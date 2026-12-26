use std::sync::{Mutex, MutexGuard, PoisonError};

const MOST_KEPT: usize = 6;

#[derive(Debug)]
pub struct Shelf<T> {
    users: usize,
    planes: Vec<Vec<T>>,
}

impl<T> Shelf<T> {
    const fn new() -> Self {
        Self {
            users: 0,
            planes: Vec::new(),
        }
    }
}

pub trait Sample: Copy + Default + 'static {
    fn shelf() -> &'static Mutex<Shelf<Self>>;
}

impl Sample for u8 {
    fn shelf() -> &'static Mutex<Shelf<Self>> {
        static SHELF: Mutex<Shelf<u8>> = Mutex::new(Shelf::new());
        &SHELF
    }
}

impl Sample for u16 {
    fn shelf() -> &'static Mutex<Shelf<Self>> {
        static SHELF: Mutex<Shelf<u16>> = Mutex::new(Shelf::new());
        &SHELF
    }
}

fn locked<T: Sample>() -> MutexGuard<'static, Shelf<T>> {
    T::shelf().lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug)]
pub struct Reusing(());

pub fn reuse() -> Reusing {
    locked::<u8>().users += 1;
    locked::<u16>().users += 1;
    Reusing(())
}

fn leave<T: Sample>() {
    let mut shelf = locked::<T>();
    shelf.users -= 1;
    if shelf.users == 0 {
        shelf.planes = Vec::new();
    }
}

impl Drop for Reusing {
    fn drop(&mut self) {
        leave::<u8>();
        leave::<u16>();
    }
}

pub fn plane<T: Sample>(samples: usize) -> Vec<T> {
    let mut plane = shelved(samples);
    plane.clear();
    plane
}

pub fn unpainted<T: Sample>(samples: usize) -> Vec<T> {
    let mut plane = shelved(samples);
    plane.resize(samples, T::default());
    plane
}

fn shelved<T: Sample>(samples: usize) -> Vec<T> {
    let mut shelf = locked::<T>();
    let fits = |plane: &Vec<T>| (samples..=samples * 2).contains(&plane.capacity());
    let found = shelf
        .planes
        .iter()
        .position(fits)
        .map(|at| shelf.planes.swap_remove(at));
    drop(shelf);
    found.unwrap_or_else(|| Vec::with_capacity(samples))
}

pub fn copied<T: Sample>(source: &[T]) -> Vec<T> {
    let mut plane = plane(source.len());
    plane.extend_from_slice(source);
    plane
}

pub fn retire<T: Sample>(planes: [Vec<T>; 3]) {
    let mut shelf = locked::<T>();
    if shelf.users == 0 {
        return;
    }
    for plane in planes {
        if shelf.planes.len() < MOST_KEPT {
            shelf.planes.push(plane);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{copied, plane, retire, reuse};

    #[test]
    fn planes_come_back_only_while_an_export_runs() {
        let sizes = [70_001, 70_003, 70_007];
        let export = reuse();
        let planes = sizes.map(|size| copied(&vec![7u16; size]));
        let places = planes.each_ref().map(Vec::as_ptr);
        retire(planes);
        let again = plane::<u16>(sizes[0]);
        assert!(again.is_empty() && places.contains(&again.as_ptr()));
        retire([again, Vec::new(), Vec::new()]);
        drop(export);
    }
}
