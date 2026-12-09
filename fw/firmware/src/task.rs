//! Spawning threads with every FreeRTOS detail stated where they're spawned.

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::hal::task::thread::ThreadSpawnConfiguration;
use std::ffi::CStr;
use std::thread::JoinHandle;

/// Everything about a thread, given where it's spawned.
pub struct Task {
    pub name: &'static CStr,
    pub stack_size: usize,
    pub priority: u8,
    pub core: Core,
}

/// Spawns `f` as a std thread with exactly these settings.
///
/// ESP-IDF's `pthread_create` takes the FreeRTOS task's name, priority and core
/// from a configuration stored per calling thread; std's thread name never reaches
/// FreeRTOS. So the configuration is set just for this spawn and the previous one
/// restored afterwards.
///
/// The stack size has to go to the `Builder`: std always passes pthread
/// attributes, initialised to `CONFIG_PTHREAD_TASK_STACK_SIZE_DEFAULT`, and their
/// stack size overrides the configuration's.
pub fn spawn<F, T>(task: &Task, f: F) -> anyhow::Result<JoinHandle<T>>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let name = task.name.to_str()?.to_owned();
    let previous = ThreadSpawnConfiguration::get().unwrap_or_default();
    ThreadSpawnConfiguration {
        name: Some(task.name),
        stack_size: task.stack_size,
        priority: task.priority,
        pin_to_core: Some(task.core),
        ..Default::default()
    }
    .set()?;
    let handle = std::thread::Builder::new()
        .name(name) // for Rust: panic messages
        .stack_size(task.stack_size)
        .spawn(f);
    previous.set()?;
    Ok(handle?)
}
