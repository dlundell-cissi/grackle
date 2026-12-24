//! How many searches one user can have running at once. Not from Kestrel. Others wait for their turn,
//! so that 32 connections can't take 32 times the memory of a search.

use std::collections::HashMap;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

const MOST: usize = 4;

#[derive(Default)]
pub struct Slots {
    used: Mutex<HashMap<u32, usize>>,
    freed: Condvar,
}

pub struct Slot<'a> {
    slots: &'a Slots,
    uid: u32,
}

impl Slots {
    /// Wait for a slot; None if `give_up` says so first.
    pub fn take(&self, uid: u32, give_up: impl Fn() -> bool) -> Option<Slot<'_>> {
        let mut used = self.used.lock().unwrap();
        while used.get(&uid).is_some_and(|&n| n >= MOST) {
            if give_up() {
                return None;
            }
            used = self.freed.wait_timeout(used, Duration::from_millis(20)).unwrap().0;
        }
        *used.entry(uid).or_default() += 1;
        Some(Slot { slots: self, uid })
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        let mut used = self.slots.used.lock().unwrap();
        if let Some(n) = used.get_mut(&self.uid) {
            *n -= 1;
            if *n == 0 {
                used.remove(&self.uid);
            }
        }
        self.slots.freed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_user_waits_for_their_own() {
        let s = Slots::default();
        let mut mine: Vec<_> = (0..4).map(|_| s.take(1, || true).unwrap()).collect();
        assert!(s.take(1, || true).is_none(), "the fifth waits");
        assert!(s.take(2, || true).is_some());
        mine.pop();
        assert!(s.take(1, || true).is_some());
    }
}
