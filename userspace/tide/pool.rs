//! A private byte budget per stream pair. Live allocations never move (BearSSL).
use core::{
    cell::Cell,
    mem::{MaybeUninit, align_of, size_of},
    ops::{Deref, DerefMut},
    ptr::NonNull,
};

const UNIT: usize = 512;
pub const BYTES: usize = 288 * 1024;
pub const UNITS: usize = BYTES / UNIT;
#[repr(align(16))]
pub struct Storage(pub MaybeUninit<[u8; UNIT * UNITS]>);
pub struct Pool<'a> {
    base: *mut u8,
    used: [Cell<bool>; UNITS],
    _storage: core::marker::PhantomData<&'a mut Storage>,
}
pub struct Item<'a, T> {
    ptr: NonNull<T>,
    units: &'a [Cell<bool>],
}
impl<'a> Pool<'a> {
    pub fn new(storage: &'a mut Storage) -> Self {
        Self {
            base: storage.0.as_mut_ptr().cast(),
            used: [const { Cell::new(false) }; UNITS],
            _storage: core::marker::PhantomData,
        }
    }
    pub fn put<T>(&self, value: T) -> Option<Item<'_, T>> {
        assert!(align_of::<T>() <= align_of::<Storage>());
        let need = size_of::<T>().max(1).div_ceil(UNIT);
        let mut run = 0;
        for (i, busy) in self.used.iter().enumerate() {
            if busy.get() {
                run = 0;
                continue;
            }
            run += 1;
            if run != need {
                continue;
            }
            let start = i + 1 - need;
            let units = &self.used[start..=i];
            for u in units {
                u.set(true)
            }
            // The exclusive backing borrow outlives every item. Units are aligned,
            // contiguous and unavailable to other items until Drop releases them.
            let ptr = unsafe {
                let p = self.base.add(start * UNIT).cast::<T>();
                p.write(value);
                NonNull::new_unchecked(p)
            };
            return Some(Item { ptr, units });
        }
        None
    }
}
impl<T> Deref for Item<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        unsafe { self.ptr.as_ref() }
    }
}
impl<T> DerefMut for Item<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        unsafe { self.ptr.as_mut() }
    }
}
impl<T> Drop for Item<'_, T> {
    fn drop(&mut self) {
        unsafe { self.ptr.drop_in_place() }
        for u in self.units {
            u.set(false)
        }
    }
}

#[test]
fn exhaustion_and_reuse() {
    let mut storage = Storage(MaybeUninit::uninit());
    let pool = Pool::new(&mut storage);
    let mut items = Vec::new();
    while let Some(item) = pool.put([items.len() as u64; UNIT / 8]) {
        items.push(item)
    }
    assert_eq!(items.len(), UNITS);
    items.remove(1);
    assert!(pool.put([0u8; UNIT + 1]).is_none());
    items.remove(1);
    let mut wide = pool.put([0u8; UNIT * 2]).unwrap();
    wide.fill(255);
    assert_eq!(items[0][0], 0);
    assert_eq!(items[1][0], 3);
    assert!(pool.put(1).is_none());
    drop(wide);
    assert!(pool.put([0u8; UNIT * 2]).is_some());
}
