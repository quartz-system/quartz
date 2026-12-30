use super::{Group, Job, Outcome, Provider, SLOTS, WIDTH};
use libquartz::{AGAIN, FULL, GONE, INVALID, SPAWN, TERMINATE, WAIT};

// Slots are reusable. IDs are unique within the row and checked against the caller.
#[derive(Default)]
pub struct Processes {
    owners: [Option<(usize, u32)>; SLOTS],
    next: u32,
}

impl Processes {
    fn descendant(&self, mut slot: usize, ancestor: usize) -> bool {
        while let Some((parent, _)) = self.owners[slot] {
            if parent == ancestor {
                return true;
            }
            slot = parent;
        }
        false
    }

    pub fn request(
        &mut self,
        group: &mut Group,
        caller: usize,
        handle: u32,
        bytes: &[u8],
        mut host: impl FnMut(usize, Option<&Job>) -> bool,
    ) -> i32 {
        if let [SPAWN, grants @ ..] = bytes {
            let Some(slot) = (WIDTH..SLOTS).find(|&i| group[i].is_none()) else {
                return FULL;
            };
            if self.next == i32::MAX as u32 {
                return FULL;
            }
            let parent = &mut group[caller].as_mut().unwrap().scope;
            let child = match parent.child(handle, grants) {
                Ok(job) => job,
                Err(error) => return error,
            };
            if !host(slot, Some(&child)) {
                return FULL;
            }
            // Move each endpoint only after the whole launch succeeds.
            for (provider, binding) in child.scope.providers.iter().zip(&child.scope.bindings) {
                if let Provider::Stream(link, _) = provider {
                    for (p, b) in parent.providers.iter_mut().zip(&parent.bindings) {
                        if matches!(p, Provider::Stream(n,_) if n == link && b.rights == binding.rights)
                        {
                            *p = Provider::Gone;
                        }
                    }
                }
            }
            self.next += 1;
            self.owners[slot] = Some((caller, self.next));
            group[slot] = Some(child);
            return self.next as i32;
        }
        if !matches!(bytes, [WAIT] | [TERMINATE]) {
            return INVALID;
        }
        let Some(slot) = self
            .owners
            .iter()
            .position(|&owner| owner == Some((caller, handle)))
        else {
            return GONE;
        };
        if bytes == [TERMINATE] {
            let mut stopped = false;
            for (i, job) in group.iter_mut().enumerate() {
                if (i == slot || self.descendant(i, slot))
                    && let Some(job) = job
                    && !job.finished()
                {
                    host(i, None);
                    job.finish(Outcome::Terminated);
                    stopped = true;
                }
            }
            return if stopped { 0 } else { GONE };
        }
        let Some(result) = group[slot].as_ref().unwrap().outcome() else {
            return AGAIN;
        };
        if (WIDTH..SLOTS)
            .any(|i| self.descendant(i, slot) && !group[i].as_ref().unwrap().finished())
        {
            return AGAIN;
        }
        let remove: [bool; SLOTS] = core::array::from_fn(|i| i == slot || self.descendant(i, slot));
        for (i, drop) in remove.into_iter().enumerate() {
            if drop {
                group[i] = None;
                self.owners[i] = None;
            }
        }
        result.code() as i32
    }
}
