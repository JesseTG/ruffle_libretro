//! Keeps what the frontend's GPU work may still use.

/// Things that the core has replaced, until the frontend is done with them.
///
/// The frontend works on several frames at once and tells them apart by a sync index.
/// So it's done once `wait_sync_index` has returned for each index since the replacement.
#[derive(Debug)]
pub struct Retired<T> {
    /// Each with the indices that haven't come up since, as bits.
    items: Vec<(T, u32)>,
}

impl<T> Retired<T> {
    pub fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Keeps `item` until each index in `mask` has come up.
    pub fn push(&mut self, item: T, mask: u32) {
        self.items.push((item, mask));
    }

    /// Notes that the frontend is done with what it last did at `index`, and drops what's now unused.
    ///
    /// `mask` has the indices that can still come up, as the frontend may change how many there are.
    pub fn release(&mut self, index: u32, mask: u32) {
        self.items.retain_mut(|(_, pending)| {
            *pending &= mask & !(1 << index);
            *pending != 0
        });
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    #[test]
    fn keeps_an_item_until_each_index_came_up() {
        let mut retired = Retired::new();
        retired.push((), 0b111);

        for index in [1, 2, 1] {
            retired.release(index, 0b111);
            assert!(!retired.is_empty());
        }
        retired.release(0, 0b111);
        assert!(retired.is_empty());
    }

    #[test]
    fn counts_for_each_item_on_its_own() {
        let (first, second) = (Rc::new(()), Rc::new(()));
        let mut retired = Retired::new();

        retired.push(first.clone(), 0b11);
        retired.release(0, 0b11);
        retired.push(second.clone(), 0b11);
        retired.release(1, 0b11);

        assert_eq!(Rc::strong_count(&first), 1);
        assert_eq!(Rc::strong_count(&second), 2);
        retired.release(0, 0b11);
        assert_eq!(Rc::strong_count(&second), 1);
    }

    #[test]
    fn stops_waiting_for_an_index_that_the_frontend_drops() {
        let mut retired = Retired::new();
        retired.push((), 0b111);

        retired.release(0, 0b011);
        retired.release(1, 0b011);

        assert!(retired.is_empty());
    }
}
