//! Does the same with several things at the same time.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

/// How many threads fit this computer. At least two, so that a slow thing does not hold up
/// all of the others.
pub(crate) fn threads() -> usize {
    thread::available_parallelism()
        .map_or(1, usize::from)
        .clamp(2, 8)
}

/// What `work` gives for each of these, in the same order.
pub(crate) fn map<T: Sync, R: Send>(
    items: &[T],
    threads: usize,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    let take = || {
        while let Some((place, item)) = {
            let place = next.fetch_add(1, Ordering::Relaxed);
            items.get(place).map(|item| (place, item))
        } {
            let result = work(item);
            let mut done = done.lock().unwrap_or_else(PoisonError::into_inner);
            done.push((place, result));
        }
    };
    thread::scope(|scope| {
        for _ in 1..threads.min(items.len()) {
            scope.spawn(take);
        }
        take();
    });
    let mut done = done.into_inner().unwrap_or_else(PoisonError::into_inner);
    done.sort_unstable_by_key(|(place, _)| *place);
    done.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Barrier;

    use super::*;

    #[test]
    fn several_work_at_once_and_the_order_stays() {
        // Each waits for two others.
        let meet = Barrier::new(3);
        let double = |number: &u64| {
            meet.wait();
            // The first ones end last.
            thread::sleep(std::time::Duration::from_millis(20 - number));
            number * 2
        };
        let found = map(&[1, 2, 3, 4, 5, 6], 3, double);
        assert_eq!(found, [2, 4, 6, 8, 10, 12]);
        assert!(map(&[], 3, double).is_empty());
    }
}
