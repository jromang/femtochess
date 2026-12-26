//! FreeRTOS's tasks: their stacks' high-water marks, and which ones run our threads.

use std::ffi::CStr;
use std::sync::Mutex;

use esp_idf_svc::sys::{
    TaskHandle_t, TaskStatus_t, uxTaskGetNumberOfTasks, uxTaskGetStackHighWaterMark,
    uxTaskGetSystemState, xTaskGetCurrentTaskHandle,
};

/// The tasks that run [`registered`], by the name given, while they do.
static RUNNING: Mutex<Vec<(&'static str, usize)>> = Mutex::new(Vec::new());

/// Takes a task off [`RUNNING`] as it ends.
struct Registration(usize);

impl Drop for Registration {
    fn drop(&mut self) {
        if let Ok(mut running) = RUNNING.lock() {
            running.retain(|&(_, task)| task != self.0);
        }
    }
}

/// Runs `run`, its task told by `name` in [`stacks`] meanwhile.
pub(crate) fn registered(name: &'static str, run: impl FnOnce()) {
    let task = current() as usize;
    if let Ok(mut running) = RUNNING.lock() {
        running.push((name, task));
    }
    let _registration = Registration(task);
    run();
}

fn current() -> TaskHandle_t {
    // SAFETY: a query of the scheduler about the calling task, from that task.
    unsafe { xTaskGetCurrentTaskHandle() }
}

/// The bytes that stacks never used.
#[derive(Clone, Debug)]
pub(crate) struct Stacks {
    /// The calling task's, when it is not among the others.
    pub calling: Option<u32>,
    pub registered: Vec<(&'static str, u32)>,
}

/// The stacks of the registered tasks, and of the calling one; none if a task that ended badly
/// left the list in doubt.
pub(crate) fn stacks() -> Option<Stacks> {
    let running = RUNNING.lock().ok()?;
    let here = current() as usize;
    let calling = (!running.iter().any(|&(_, task)| task == here)).then(|| {
        // SAFETY: the high-water mark of the calling task (a null handle), which is running.
        unsafe { uxTaskGetStackHighWaterMark(std::ptr::null_mut()) }
    });
    let left = |&(name, task): &(&'static str, usize)| {
        // SAFETY: a task in RUNNING is alive: it takes itself off the list, under this lock,
        // before it ends.
        let left = unsafe { uxTaskGetStackHighWaterMark(task as TaskHandle_t) };
        (name, left)
    };
    Some(Stacks {
        calling,
        registered: running.iter().map(left).collect(),
    })
}

/// Every task's name and the bytes its stack never used, ESP-IDF's and the drivers' among them.
/// The scheduler scans the stacks with its critical section held.
pub(crate) fn every_stack() -> Vec<(String, u32)> {
    // SAFETY: a count of the scheduler's.
    let count = unsafe { uxTaskGetNumberOfTasks() } as usize;
    // Room for tasks started meanwhile.
    let mut tasks = vec![TaskStatus_t::default(); count + 4];
    // SAFETY: the scheduler fills at most `tasks.len()` entries, each with its task's name (a
    // string of the task's, alive while it is: read at once, below) and high-water mark.
    let filled = unsafe {
        uxTaskGetSystemState(tasks.as_mut_ptr(), tasks.len() as u32, std::ptr::null_mut())
    };
    tasks[..(filled as usize).min(tasks.len())]
        .iter()
        .map(|task| {
            let name = if task.pcTaskName.is_null() {
                "?".to_string()
            } else {
                // SAFETY: a task's name, zero-ended, alive as the task is.
                unsafe { CStr::from_ptr(task.pcTaskName) }
                    .to_string_lossy()
                    .into_owned()
            };
            (name, task.usStackHighWaterMark)
        })
        .collect()
}
