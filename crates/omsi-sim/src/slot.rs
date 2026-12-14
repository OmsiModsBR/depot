//! A value another can take the place of while it is read through shared references: what
//! the developer mode exchanges in a running vehicle type between two frames (its `.bus`
//! file's values, `DefSlot`; its compiled scripts, `ProgramSlot`). Read through `Deref`, it
//! is the value it holds, so the game reads `ty.def` and `ty.program` as it always did; a
//! game that never replaces one reads the very value it loaded, at the cost of one atomic
//! load a read.
//!
//! Why values that only grow, and not `arc_swap::ArcSwap` or an `RwLock`: the callers hold
//! `&Program` and `&Vehicle` across a whole frame, and a replacement arrives through `&self`
//! (the type is shared by its vehicles). A swap or a lock hands out guards, not a reference
//! that outlives the replacement, so every caller would have to hold a guard or take a
//! shared copy at each read. Here a replaced value stays where it is for as long as the
//! slot lives, so the references stay good. The price is memory: every replacement keeps
//! the value before it until the slot is dropped.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// How many blocks of values a slot can grow: block `k` holds 2^k of them, so far more
/// replacements than a run can make.
const BLOCKS: usize = 48;

/// A block of values that took the first one's place (block `k` holds 2^k), made when the
/// first of them is put in.
type Block<T> = OnceLock<Box<[OnceLock<T>]>>;

/// A value that [`Slot::replace`] can put another in the place of, through `&self`. The
/// values it held before stay alive as long as the slot, so a reference taken before a
/// replacement stays good. A read is a few loads whatever the history; the values that took
/// the first one's place are kept in blocks of doubling size made when needed, so the room
/// a slot takes beyond its values is at most as much again.
pub struct Slot<T> {
    first: T,
    /// The values that took the first one's place, in order (made at the first replacement).
    later: OnceLock<Box<[Block<T>; BLOCKS]>>,
    /// How many values took the first one's place: the last of them is the one in use.
    replaced: AtomicUsize,
    /// Held while a value is put in: two replacements at once both land, one after the other.
    writing: Mutex<()>,
}

/// The block and the place in it of the `i`-th value that took the first one's place.
fn block_of(i: usize) -> (usize, usize) {
    let k = (usize::BITS - 1 - (i + 1).leading_zeros()) as usize;
    (k, i + 1 - (1 << k))
}

impl<T> Slot<T> {
    pub fn new(first: T) -> Self {
        Self {
            first,
            later: OnceLock::new(),
            replaced: AtomicUsize::new(0),
            writing: Mutex::new(()),
        }
    }

    /// Put `value` in use from now on, for every holder of the slot. A reference to the value
    /// in use before stays good. Calls from several threads at once all land, in some order;
    /// the game calls between two frames and rebuilds what was made of the value before.
    pub fn replace(&self, value: T) {
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let i = self.replaced.load(Ordering::Relaxed);
        let (k, j) = block_of(i);
        let later = self
            .later
            .get_or_init(|| Box::new(std::array::from_fn(|_| OnceLock::new())));
        let block = later[k].get_or_init(|| (0..1usize << k).map(|_| OnceLock::new()).collect());
        if block[j].set(value).is_err() {
            unreachable!("a slot's place is filled once, under the writing lock");
        }
        self.replaced.store(i + 1, Ordering::Release);
    }

    /// How many times the value was replaced.
    pub fn replaced(&self) -> usize {
        self.replaced.load(Ordering::Acquire)
    }
}

impl<T> std::ops::Deref for Slot<T> {
    type Target = T;
    fn deref(&self) -> &T {
        match self.replaced.load(Ordering::Acquire) {
            0 => &self.first,
            n => {
                let (k, j) = block_of(n - 1);
                self.later
                    .get()
                    .and_then(|l| l[k].get())
                    .and_then(|b| b[j].get())
                    .expect("a replaced value is stored before the count")
            }
        }
    }
}

impl<T> std::ops::DerefMut for Slot<T> {
    /// The value in use, to change in place, for whoever holds the slot alone.
    fn deref_mut(&mut self) -> &mut T {
        match *self.replaced.get_mut() {
            0 => &mut self.first,
            n => {
                let (k, j) = block_of(n - 1);
                self.later
                    .get_mut()
                    .and_then(|l| l[k].get_mut())
                    .and_then(|b| b[j].get_mut())
                    .expect("a replaced value is stored before the count")
            }
        }
    }
}

impl<T> Slot<Arc<T>> {
    /// The shared value in use: another holder of it, not a copy of the value.
    pub fn current(&self) -> Arc<T> {
        Arc::clone(self)
    }
}

impl<T: Clone> Slot<Arc<T>> {
    /// The shared value in use, to change in place (a copy of it when it is shared), for
    /// whoever holds the slot alone, as `Arc::make_mut` on the field did.
    pub fn make_mut(&mut self) -> &mut T {
        Arc::make_mut(self)
    }
}

impl<T> From<T> for Slot<T> {
    fn from(first: T) -> Self {
        Self::new(first)
    }
}

impl<T: Default> Default for Slot<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T> AsRef<T> for Slot<T> {
    fn as_ref(&self) -> &T {
        self
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Slot<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&**self, f)
    }
}
