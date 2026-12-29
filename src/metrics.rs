use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

const MAX_DISKS: u32 = 16;
/// Listing every adapter costs milliseconds, polling the known ones costs microseconds.
const RESCAN: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Default)]
pub struct Reading {
    pub cpu: u32,
    pub memory: u32,
    pub disk: u32,
    pub down: f64,
    pub up: f64,
}

struct Disk {
    path: Vec<u16>,
    idle: i64,
    time: i64,
}

struct Adapter {
    luid: u64,
    received: u64,
    sent: u64,
}

pub struct Metrics {
    cpu_idle: i64,
    cpu_total: i64,
    disks: Vec<Disk>,
    adapters: Vec<Adapter>,
    sampled: Instant,
    scanned: Instant,
}

impl Metrics {
    pub fn new() -> Self {
        let now = Instant::now();
        let mut metrics = Metrics {
            cpu_idle: 0,
            cpu_total: 0,
            disks: Vec::new(),
            adapters: Vec::new(),
            sampled: now,
            scanned: now,
        };
        metrics.scan();
        metrics.cpu();
        metrics
    }

    pub fn age(&self) -> Duration {
        self.sampled.elapsed()
    }

    pub fn sample(&mut self) -> Reading {
        let seconds = self.age().as_secs_f64();
        self.sampled = Instant::now();
        let (down, up) = self.network();
        let reading = Reading {
            cpu: self.cpu(),
            memory: memory(),
            disk: self.disk(),
            down: down as f64 / seconds,
            up: up as f64 / seconds,
        };
        if self.scanned.elapsed() >= RESCAN {
            self.scan();
        }
        reading
    }

    fn cpu(&mut self) -> u32 {
        let (mut idle, mut kernel, mut user) = (0, 0, 0);
        unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
        let total = kernel + user; // kernel time already includes idle time
        let busy = busy_percent(idle - self.cpu_idle, total - self.cpu_total);
        self.cpu_idle = idle;
        self.cpu_total = total;
        busy
    }

    /// Active time of the busiest physical disk.
    fn disk(&mut self) -> u32 {
        let mut busiest = 0;
        for disk in &mut self.disks {
            if let Some((idle, time)) = disk_times(&disk.path) {
                busiest = busiest.max(busy_percent(idle - disk.idle, time - disk.time));
                disk.idle = idle;
                disk.time = time;
            }
        }
        busiest
    }

    fn network(&mut self) -> (u64, u64) {
        let (mut down, mut up) = (0, 0);
        for adapter in &mut self.adapters {
            let mut row = IfRow::zeroed();
            row.luid = adapter.luid;
            if unsafe { GetIfEntry2(&mut row) } != 0 {
                continue;
            }
            // Counters restart from zero when an adapter is reset.
            down += row.in_octets.saturating_sub(adapter.received);
            up += row.out_octets.saturating_sub(adapter.sent);
            adapter.received = row.in_octets;
            adapter.sent = row.out_octets;
        }
        (down, up)
    }

    /// Picks up disks and adapters that came or went, keeping the counters of known ones.
    fn scan(&mut self) {
        self.scanned = Instant::now();

        let mut known = std::mem::take(&mut self.disks);
        for i in 0..MAX_DISKS {
            let path = crate::win::wide(&format!(r"\\.\PhysicalDrive{i}"));
            if let Some(at) = known.iter().position(|d| d.path == path) {
                self.disks.push(known.swap_remove(at));
            } else if let Some((idle, time)) = disk_times(&path) {
                self.disks.push(Disk { path, idle, time });
            }
        }

        let mut table: *mut IfTable = null_mut();
        if unsafe { GetIfTable2(&mut table) } != 0 {
            return;
        }
        let mut known = std::mem::take(&mut self.adapters);
        let rows = unsafe {
            std::slice::from_raw_parts((*table).rows.as_ptr(), (*table).count as usize)
        };
        for row in rows {
            // Physical adapters only, so VPN and virtual switches are not counted twice.
            if row.flags & (IF_HARDWARE | IF_FILTER) != IF_HARDWARE || row.oper_status != IF_UP {
                continue;
            }
            self.adapters.push(match known.iter().position(|a| a.luid == row.luid) {
                Some(at) => known.swap_remove(at),
                None => Adapter { luid: row.luid, received: row.in_octets, sent: row.out_octets },
            });
        }
        unsafe { FreeMibTable(table as *mut c_void) };
    }
}

fn memory() -> u32 {
    let mut status = MemoryStatus { length: size_of::<MemoryStatus>() as u32, load: 0, rest: [0; 7] };
    unsafe { GlobalMemoryStatusEx(&mut status) };
    status.load
}

fn disk_times(path: &[u16]) -> Option<(i64, i64)> {
    let mut counters = DiskPerformance { rates: [0; 4], idle: 0, counts: [0; 4], time: 0, tail: [0; 3] };
    let mut returned = 0;
    unsafe {
        // Zero access rights: enough to query counters, needs no elevation.
        let disk = CreateFileW(path.as_ptr(), 0, 3, null(), 3, 0, 0);
        if disk == -1 {
            return None;
        }
        let ok = DeviceIoControl(
            disk,
            IOCTL_DISK_PERFORMANCE,
            null(),
            0,
            &mut counters,
            size_of::<DiskPerformance>() as u32,
            &mut returned,
            null_mut(),
        );
        CloseHandle(disk);
        (ok != 0).then_some((counters.idle, counters.time))
    }
}

fn busy_percent(idle: i64, total: i64) -> u32 {
    if total <= 0 {
        return 0;
    }
    (100.0 * (total - idle) as f64 / total as f64).round().clamp(0.0, 100.0) as u32
}

const IOCTL_DISK_PERFORMANCE: u32 = 0x70020;
const IF_HARDWARE: u8 = 1;
const IF_FILTER: u8 = 2;
const IF_UP: u32 = 1;

#[repr(C)]
struct MemoryStatus {
    length: u32,
    load: u32,
    rest: [u64; 7],
}

/// DISK_PERFORMANCE
#[repr(C)]
struct DiskPerformance {
    rates: [i64; 4],
    idle: i64,
    counts: [u32; 4],
    time: i64,
    tail: [u64; 3],
}

/// MIB_IF_ROW2
#[repr(C)]
struct IfRow {
    luid: u64,
    names: [u8; 1144],
    flags: u8,
    oper_status: u32,
    middle: [u32; 12],
    in_octets: u64,
    in_details: [u64; 8],
    out_octets: u64,
    out_details: [u64; 8],
}

impl IfRow {
    fn zeroed() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

const _: () = {
    assert!(size_of::<DiskPerformance>() == 88);
    assert!(std::mem::offset_of!(DiskPerformance, time) == 56);
    assert!(size_of::<IfRow>() == 1352);
    assert!(std::mem::offset_of!(IfRow, flags) == 1152);
    assert!(std::mem::offset_of!(IfRow, oper_status) == 1156);
    assert!(std::mem::offset_of!(IfRow, in_octets) == 1208);
    assert!(std::mem::offset_of!(IfRow, out_octets) == 1280);
};

#[repr(C)]
struct IfTable {
    count: u32,
    rows: [IfRow; 0],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemTimes(idle: *mut i64, kernel: *mut i64, user: *mut i64) -> i32;
    fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const c_void, disposition: u32, flags: u32, template: isize) -> isize;
    fn DeviceIoControl(device: isize, code: u32, input: *const c_void, input_size: u32, output: *mut DiskPerformance, output_size: u32, returned: *mut u32, overlapped: *mut c_void) -> i32;
    fn CloseHandle(handle: isize) -> i32;
}

#[link(name = "iphlpapi")]
extern "system" {
    fn GetIfTable2(table: *mut *mut IfTable) -> u32;
    fn GetIfEntry2(row: *mut IfRow) -> u32;
    fn FreeMibTable(table: *mut c_void);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_is_the_share_of_time_not_idle() {
        assert_eq!(busy_percent(75, 100), 25);
        assert_eq!(busy_percent(0, 100), 100);
        assert_eq!(busy_percent(100, 100), 0);
    }

    #[test]
    fn busy_survives_no_elapsed_time_and_counter_skew() {
        assert_eq!(busy_percent(0, 0), 0);
        assert_eq!(busy_percent(105, 100), 0);
        assert_eq!(busy_percent(-5, 100), 100);
    }
}
