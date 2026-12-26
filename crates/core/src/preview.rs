//! Live window previews: the label row under a card's picture, and how
//! many thumbnail registrations stay warm between hovers.
//!
//! A preview picture is a DWM thumbnail: the window manager draws the
//! source window (for a minimised window, its last frame) into our
//! card, so a card can show the current picture the moment it opens
//! instead of loading on hover. Registering a thumbnail is the slow
//! part, so registrations are kept alive, hidden, in a pool and reused
//! on the next hover; this module is the pure policy for that pool and
//! for the label row, free of OS code so it can be unit-tested. The
//! pool itself lives with the registrations in the compose crate,
//! which cannot depend on this crate, so it mirrors [`POOL_CAP`] and
//! the [`Pool`] eviction order there.

/// How many hidden thumbnail registrations are retained for reuse.
///
/// The cap bounds memory: a registration holds no pixel copy in our
/// process (DWM shares the source window's surface), but each retained
/// one keeps a DWM thumbnail, a composition visual and clip, and the
/// source surface alive in DWM. Twenty-four covers several apps'
/// worth of hover cards and a switcher full of windows, while a
/// window closed long ago cannot pin its surface forever: the least
/// recently shown registrations are dropped first. Pictures actually
/// on screen are not counted against the cap; when a panel closes,
/// only the [`POOL_CAP`] most recently shown survive in the pool.
pub const POOL_CAP: usize = 24;

/// The label row reserved under a preview card's picture. The live
/// picture is drawn over everything painted, so a label on top of it
/// would never be seen; the row is space the picture does not take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    /// No row: the picture takes the whole card.
    None,
    /// The window in front says so under its picture.
    InFront,
    /// A minimised window shows its last frame and says so under it,
    /// so the still picture is not mistaken for a live one.
    Minimised,
}

/// Which label a card carries. `labelled` is whether the card has a
/// label row at all: hover cards do, the picture carried by the
/// pointer does not. A minimised window is not in front in any sense
/// the user can see, so if both somehow hold, `Minimised` wins the
/// one row there is.
pub fn label(minimised: bool, in_front: bool, labelled: bool) -> Label {
    if !labelled {
        Label::None
    } else if minimised {
        Label::Minimised
    } else if in_front {
        Label::InFront
    } else {
        Label::None
    }
}

/// The retention order of pooled thumbnail registrations, keyed by
/// source window: least recently shown first, most recently shown
/// last. Inserting past the cap evicts from the front, so the
/// registrations most likely to be hovered again are the ones kept.
#[derive(Clone, Debug)]
pub struct Pool<K> {
    cap: usize,
    order: Vec<K>,
}

impl<K: Copy + PartialEq> Pool<K> {
    pub fn new(cap: usize) -> Pool<K> {
        Pool { cap, order: vec![] }
    }
    pub fn cap(&self) -> usize {
        self.cap
    }
    pub fn len(&self) -> usize {
        self.order.len()
    }
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
    pub fn contains(&self, key: K) -> bool {
        self.order.contains(&key)
    }
    /// The retained keys, least recently shown first.
    pub fn keys(&self) -> &[K] {
        &self.order
    }
    /// Mark a retained key as just shown, so it is evicted last.
    /// Returns whether it was retained at all.
    pub fn touch(&mut self, key: K) -> bool {
        match self.order.iter().position(|k| *k == key) {
            Some(i) => {
                self.order.remove(i);
                self.order.push(key);
                true
            }
            None => false,
        }
    }
    /// Retain `key` as the most recently shown, returning the keys
    /// evicted to stay within the cap, least recently shown first.
    /// Retaining an already-retained key only refreshes it. A cap of
    /// zero retains nothing, so the key itself comes back evicted.
    pub fn insert(&mut self, key: K) -> Vec<K> {
        self.order.retain(|k| *k != key);
        self.order.push(key);
        let over = self.order.len().saturating_sub(self.cap);
        self.order.drain(..over).collect()
    }
    /// Forget a key, for a source window that has closed or whose
    /// registration no longer answers. Returns whether it was held.
    pub fn remove(&mut self, key: K) -> bool {
        match self.order.iter().position(|k| *k == key) {
            Some(i) => {
                self.order.remove(i);
                true
            }
            None => false,
        }
    }
    /// Forget every key `keep` rejects, returning the forgotten keys
    /// in retention order.
    pub fn retain(&mut self, mut keep: impl FnMut(K) -> bool) -> Vec<K> {
        let mut gone = vec![];
        self.order.retain(|k| {
            let kept = keep(*k);
            if !kept {
                gone.push(*k);
            }
            kept
        });
        gone
    }
    pub fn clear(&mut self) {
        self.order.clear();
    }
}

impl<K: Copy + PartialEq> Default for Pool<K> {
    fn default() -> Pool<K> {
        Pool::new(POOL_CAP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimised_wins_the_one_label_row() {
        assert_eq!(label(true, false, true), Label::Minimised);
        assert_eq!(label(true, true, true), Label::Minimised);
        assert_eq!(label(false, true, true), Label::InFront);
        assert_eq!(label(false, false, true), Label::None);
    }

    #[test]
    fn an_unlabelled_card_never_reserves_a_row() {
        // The carried picture: no row whatever the window is doing.
        assert_eq!(label(true, true, false), Label::None);
        assert_eq!(label(false, true, false), Label::None);
    }

    #[test]
    fn the_pool_evicts_the_least_recently_shown() {
        let mut pool = Pool::new(3);
        assert!(pool.insert(1).is_empty());
        assert!(pool.insert(2).is_empty());
        assert!(pool.insert(3).is_empty());
        assert_eq!(pool.insert(4), vec![1]);
        assert_eq!(pool.keys(), [2, 3, 4]);
        assert_eq!(pool.len(), 3);
    }

    #[test]
    fn showing_a_window_again_protects_it_from_eviction() {
        let mut pool = Pool::new(3);
        for k in [1, 2, 3] {
            pool.insert(k);
        }
        assert!(pool.touch(1));
        assert_eq!(pool.insert(4), vec![2]);
        assert_eq!(pool.keys(), [3, 1, 4]);
        assert!(!pool.touch(99));
    }

    #[test]
    fn reinserting_refreshes_without_growing_or_evicting() {
        let mut pool = Pool::new(2);
        pool.insert(1);
        pool.insert(2);
        assert!(pool.insert(1).is_empty());
        assert_eq!(pool.keys(), [2, 1]);
        assert_eq!(pool.insert(3), vec![2]);
    }

    #[test]
    fn a_zero_cap_retains_nothing() {
        let mut pool = Pool::new(0);
        assert_eq!(pool.insert(1), vec![1]);
        assert!(pool.is_empty());
    }

    #[test]
    fn closed_windows_are_forgotten() {
        let mut pool: Pool<i64> = Pool::default();
        assert_eq!(pool.cap(), POOL_CAP);
        for k in 1..=POOL_CAP as i64 + 2 {
            pool.insert(k);
        }
        assert_eq!(pool.len(), POOL_CAP);
        assert!(!pool.contains(1) && !pool.contains(2));
        assert!(pool.remove(3));
        assert!(!pool.remove(3));
        // Everything still open stays; the rest is reported in order.
        let gone = pool.retain(|k| k % 2 == 0);
        assert!(gone.iter().all(|k| k % 2 == 1));
        assert!(pool.keys().iter().all(|k| k % 2 == 0));
        pool.clear();
        assert!(pool.is_empty());
    }
}
