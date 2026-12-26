//! `components/femtochess_crash`: memory that a reset keeps, and ESP-IDF's panic handler heard.

use std::ffi::{CStr, c_char};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use femtochess_board_logic::crash::Slot;

unsafe extern "C" {
    fn fc_crash_memory(size: usize) -> *mut u8;
    fn fc_crash_on_fault(handler: extern "C" fn(*const c_char, u32, *const c_char));
}

/// Two slots of the memory that every reset but a power-on keeps: any bytes, at the first call.
/// `None` after it, or without that memory.
pub(crate) fn memory() -> Option<(&'static mut Slot, &'static mut Slot)> {
    static TAKEN: AtomicBool = AtomicBool::new(false);
    if TAKEN.swap(true, Ordering::AcqRel) {
        return None;
    }
    // SAFETY: the component's memory, of the size asked or null.
    let memory = unsafe { fc_crash_memory(size_of::<[Slot; 2]>()) }.cast::<Slot>();
    if memory.is_null() {
        return None;
    }
    // SAFETY: the two slots of that memory, which lives as long as the firmware, which nothing else
    // of it uses, and which goes to one caller (above). Any bytes are a slot.
    Some(unsafe { (&mut *memory, &mut *memory.add(1)) })
}

/// A slot that goes to the first who asks for it, from any context: no lock, no heap.
#[derive(Debug)]
pub(crate) struct Handover(AtomicPtr<Slot>);

impl Handover {
    pub(crate) const fn empty() -> Handover {
        Handover(AtomicPtr::new(std::ptr::null_mut()))
    }

    pub(crate) fn give(&self, slot: &'static mut Slot) {
        self.0.store(slot, Ordering::Release);
    }

    pub(crate) fn take(&self) -> Option<&'static mut Slot> {
        let slot = self.0.swap(std::ptr::null_mut(), Ordering::AcqRel);
        // SAFETY: null, or the slot that `give` had to itself and left there; the swap gives it to
        // one caller only.
        unsafe { slot.as_mut() }
    }
}

/// Who hears of the end of the firmware.
pub(crate) trait OnFault {
    /// Called by ESP-IDF's panic handler, once, interrupts off and the other core stopped, with the
    /// task that ran, the instruction's address and ESP-IDF's reason (empty when it gives none). It
    /// takes no lock and allocates nothing.
    fn fault(task: &CStr, address: u32, reason: &CStr);
}

/// Has `H` hear of a fault of the processor, a C assertion or a watchdog.
pub(crate) fn on_fault<H: OnFault>() {
    // SAFETY: the handler is a function, which only reads what it is given.
    unsafe { fc_crash_on_fault(handler::<H>) };
}

extern "C" fn handler<H: OnFault>(task: *const c_char, address: u32, reason: *const c_char) {
    let text = |text: *const c_char| {
        if text.is_null() {
            c""
        } else {
            // SAFETY: the task's name or ESP-IDF's reason, zero-ended strings.
            unsafe { CStr::from_ptr(text) }
        }
    };
    H::fault(text(task), address, text(reason));
}
