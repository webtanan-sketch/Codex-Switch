//! Local resource observations and a conservative planning hint.
//! Not a quota router, process limiter, or guarantee of available memory.
use crate::server_slots::{MAX_SERVER_CONNECTIONS, SERVER_SLOTS};
use serde::Serialize;

const RESERVE_MIB: u64 = 2048;
const WORKER_MIB: u64 = 2048;
const MAX_PLANNED_WORKERS: usize = 4;
pub const CURRENT_DISPATCH_LIMIT: usize = 1;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostResources {
    pub logical_parallelism: Option<usize>,
    pub total_memory_mib: Option<u64>,
    pub available_memory_mib: Option<u64>,
    pub occupied_run_slots: usize,
    pub current_dispatch_limit: usize,
    pub managed_connections: Option<usize>,
    pub managed_connection_limit: usize,
    pub additional_worker_hint: Option<usize>,
}

fn worker_hint(cpu: Option<usize>, available: Option<u64>, occupied: usize) -> Option<usize> {
    let cpu_slots = (cpu? / 2).clamp(1, MAX_PLANNED_WORKERS);
    let memory_slots = (available?.saturating_sub(RESERVE_MIB) / WORKER_MIB)
        .min(MAX_PLANNED_WORKERS as u64) as usize;
    Some(cpu_slots.saturating_sub(occupied).min(memory_slots))
}

#[cfg(any(windows, test))]
fn normalize_memory(total: u64, available: u64) -> Option<(u64, u64)> {
    const MIB: u64 = 1024 * 1024;
    if total == 0 || available > total {
        return None;
    }
    Some((total / MIB, available / MIB))
}

#[cfg(windows)]
fn physical_memory() -> Option<(u64, u64)> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // Integer-only Win32 structure. dwLength must be initialized before the call.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return None;
    }
    normalize_memory(status.ullTotalPhys, status.ullAvailPhys)
}

#[cfg(not(windows))]
fn physical_memory() -> Option<(u64, u64)> {
    None
}

/// System-wide physical memory, not process RSS or CPU utilization.
/// The hint estimates additional LOCAL workers only; dispatch stays single-turn.
pub fn sample_host_resources(occupied: usize) -> HostResources {
    let cpu = std::thread::available_parallelism().ok().map(|n| n.get());
    let memory = physical_memory();
    HostResources {
        logical_parallelism: cpu,
        total_memory_mib: memory.map(|m| m.0),
        available_memory_mib: memory.map(|m| m.1),
        occupied_run_slots: occupied,
        current_dispatch_limit: CURRENT_DISPATCH_LIMIT,
        managed_connections: SERVER_SLOTS.occupied(),
        managed_connection_limit: MAX_SERVER_CONNECTIONS,
        additional_worker_hint: worker_hint(cpu, memory.map(|m| m.1), occupied),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1024 * 1024;

    #[test]
    fn memory_reserve_is_preserved_and_hint_is_bounded() {
        assert_eq!(worker_hint(Some(32), Some(2047), 0), Some(0));
        assert_eq!(worker_hint(Some(32), Some(4095), 0), Some(0));
        assert_eq!(worker_hint(Some(32), Some(4096), 0), Some(1));
        assert_eq!(worker_hint(Some(64), Some(65536), 0), Some(4));
    }
    #[test]
    fn accounts_for_occupied_slots_and_cpu_capacity() {
        assert_eq!(worker_hint(Some(8), Some(32768), 2), Some(2));
        assert_eq!(worker_hint(Some(2), Some(32768), 1), Some(0));
        assert_eq!(worker_hint(Some(1), Some(32768), 0), Some(1));
        assert_eq!(worker_hint(Some(8), Some(4096), 1), Some(1));
    }
    #[test]
    fn unavailable_data_remains_unknown() {
        assert_eq!(worker_hint(None, Some(8192), 0), None);
        assert_eq!(worker_hint(Some(8), None, 0), None);
        assert_eq!(normalize_memory(0, 0), None);
        assert_eq!(normalize_memory(1, 2), None);
        assert_eq!(normalize_memory(16 * MIB, 4 * MIB + 1), Some((16, 4)));
    }
}
