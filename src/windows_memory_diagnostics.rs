//! Opt-in Windows metadata sampling, not a memory-leak mitigation.

use std::time::{Duration, Instant};

const SAMPLE_INTERVAL: Duration = Duration::from_secs(10);
const SESSION_LIMIT: Duration = Duration::from_secs(1_200);
const MAX_SAMPLES: u16 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Phase {
    windowless: bool,
    hidden: bool,
}

#[derive(Default)]
struct Sampler {
    last: Option<(Instant, Phase)>,
    started: Option<Instant>,
    samples: u16,
}

impl Sampler {
    fn admit(&mut self, now: Instant, phase: Phase) -> bool {
        if self.samples >= MAX_SAMPLES
            || self
                .started
                .is_some_and(|start| now.saturating_duration_since(start) >= SESSION_LIMIT)
        {
            return false;
        }
        if self.last.is_some_and(|(last, previous)| {
            previous == phase && now.saturating_duration_since(last) < SAMPLE_INTERVAL
        }) {
            return false;
        }
        self.started.get_or_insert(now);
        self.samples += 1;
        self.last = Some((now, phase));
        true
    }
}

fn gui_count_result(count: u32, error: u32) -> Result<u32, u32> {
    if count == 0 && error != 0 {
        Err(error)
    } else {
        Ok(count)
    }
}

#[derive(Clone, Copy)]
struct ProcessMemory {
    private_bytes: usize,
    working_set_bytes: usize,
}

struct NativeSnapshot {
    memory: Result<ProcessMemory, u32>,
    handles: Result<u32, u32>,
    gdi_objects: Result<u32, u32>,
    user_objects: Result<u32, u32>,
}

struct Metric<T>(Result<T, u32>);

impl<T: std::fmt::Display> std::fmt::Display for Metric<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Ok(value) => write!(f, "ok:{value}"),
            Err(error) => write!(f, "error:win32:{error}"),
        }
    }
}

impl std::fmt::Display for NativeSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "private_bytes={} working_set_bytes={} handles={} gdi_objects={} user_objects={}",
            Metric(self.memory.map(|memory| memory.private_bytes)),
            Metric(self.memory.map(|memory| memory.working_set_bytes)),
            Metric(self.handles),
            Metric(self.gdi_objects),
            Metric(self.user_objects),
        )
    }
}

#[cfg(target_os = "windows")]
pub(crate) use runtime::sample;

// Keeping the platform boundary separate lets the cadence/format tests run with
// `rustc --test` on non-Windows hosts, without compiling the application.
#[cfg(target_os = "windows")]
mod runtime {
    use super::{gui_count_result, NativeSnapshot, Phase, ProcessMemory, Sampler};
    use std::{sync::Mutex, time::Instant};
    use windows_sys::Win32::{
        Foundation::{GetLastError, SetLastError, HANDLE},
        System::{
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
            Threading::{
                GetCurrentProcess, GetGuiResources, GetProcessHandleCount, GR_GDIOBJECTS,
                GR_USEROBJECTS,
            },
        },
    };

    static SAMPLER: Mutex<Sampler> = Mutex::new(Sampler {
        last: None,
        started: None,
        samples: 0,
    });

    /// Called only from existing lifecycle/input owners: never wakes the app.
    /// No state, native query, texture lock, or log work occurs when opted out.
    pub(crate) fn sample(
        ctx: &egui::Context,
        windowless: bool,
        hidden: bool,
        autolayers: bool,
        indicator: bool,
    ) {
        if !eframe::memory_diagnostics::enabled() {
            return;
        }
        let phase = Phase { windowless, hidden };
        {
            let mut sampler = SAMPLER.lock().unwrap_or_else(|error| error.into_inner());
            if !sampler.admit(Instant::now(), phase) {
                return;
            }
        }

        let native = native_snapshot();
        // Metadata only. Includes the font atlas in the same inventory; these
        // nominal image bytes are NOT measured process heap or GPU allocations.
        // Do not clone metadata, inspect names, drain deltas, or access pixels.
        let (texture_count, texture_bytes) = {
            let manager = ctx.tex_manager();
            let manager = manager.read();
            manager
                .allocated()
                .fold((0usize, 0usize), |(count, bytes), (_, meta)| {
                    (count + 1, bytes.saturating_add(meta.bytes_used()))
                })
        };
        log::info!(
            target: "entropy::memory",
            "memory_process pid={} phase={} hidden={} autolayers={} indicator={} {} \
             egui_cpu_texture_inventory_count={} egui_cpu_texture_inventory_bytes={}",
            std::process::id(),
            if windowless { "windowless" } else { "native" },
            hidden,
            autolayers,
            indicator,
            native,
            texture_count,
            texture_bytes,
        );
    }

    fn native_snapshot() -> NativeSnapshot {
        // SAFETY: GetCurrentProcess returns a borrowed pseudo-handle for this
        // process. Never open or close it. The EX buffer is fully initialized,
        // correctly sized and layout-compatible with the base counters pointer;
        // all output pointers refer to live local storage for the call duration.
        unsafe {
            let previous_error = GetLastError();
            let process = GetCurrentProcess();
            let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            let mut counters = PROCESS_MEMORY_COUNTERS_EX {
                cb: size,
                ..Default::default()
            };
            SetLastError(0);
            let memory = if GetProcessMemoryInfo(
                process,
                (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                size,
            ) != 0
            {
                Ok(ProcessMemory {
                    private_bytes: counters.PrivateUsage,
                    working_set_bytes: counters.WorkingSetSize,
                })
            } else {
                Err(GetLastError())
            };
            let mut handle_count = 0;
            SetLastError(0);
            let handles = if GetProcessHandleCount(process, &mut handle_count) != 0 {
                Ok(handle_count)
            } else {
                Err(GetLastError())
            };
            let gdi_objects = gui_objects(process, GR_GDIOBJECTS);
            let user_objects = gui_objects(process, GR_USEROBJECTS);
            // Avoid changing the owner's thread-local last-error as a side effect.
            SetLastError(previous_error);
            NativeSnapshot {
                memory,
                handles,
                gdi_objects,
                user_objects,
            }
        }
    }

    fn gui_objects(process: HANDLE, flags: u32) -> Result<u32, u32> {
        // SAFETY: The caller supplies GetCurrentProcess's borrowed pseudo-handle
        // and one of the GR_*OBJECTS constants. No handle or buffer is created.
        unsafe {
            // Zero can mean either no objects or failure. Clear a stale error
            // before the query, then capture its status immediately.
            SetLastError(0);
            let count = GetGuiResources(process, flags);
            let error = GetLastError();
            gui_count_result(count, error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NATIVE: Phase = Phase {
        windowless: false,
        hidden: false,
    };

    #[test]
    fn private_commit_and_resident_working_set_stay_distinct() {
        let snapshot = NativeSnapshot {
            memory: Ok(ProcessMemory {
                private_bytes: 4096,
                working_set_bytes: 8192,
            }),
            handles: Ok(17),
            gdi_objects: Ok(2),
            user_objects: Ok(3),
        };
        assert_eq!(
            snapshot.to_string(),
            "private_bytes=ok:4096 working_set_bytes=ok:8192 handles=ok:17 \
             gdi_objects=ok:2 user_objects=ok:3"
        );
    }

    #[test]
    fn suppressed_calls_do_not_consume_cap_or_slide_cadence() {
        let mut sampler = Sampler::default();
        let now = Instant::now();
        assert!(sampler.admit(now, NATIVE));
        for _ in 0..1_000 {
            assert!(!sampler.admit(now + Duration::from_secs(9), NATIVE));
        }
        assert_eq!(sampler.samples, 1);
        assert_eq!(sampler.started, Some(now));
        assert!(sampler.admit(now + SAMPLE_INTERVAL, NATIVE));
        assert_eq!(sampler.samples, 2);
    }

    #[test]
    fn phase_transitions_cannot_exceed_session_sample_cap() {
        let mut sampler = Sampler::default();
        let now = Instant::now();
        for index in 0..MAX_SAMPLES {
            let phase = Phase {
                hidden: index % 2 == 0,
                ..NATIVE
            };
            assert!(sampler.admit(now, phase));
        }
        assert!(!sampler.admit(now, NATIVE));
        assert!(!sampler.admit(now + SAMPLE_INTERVAL, NATIVE));
    }

    #[test]
    fn twenty_minute_deadline_stops_even_phase_transitions() {
        let mut sampler = Sampler::default();
        let now = Instant::now();
        assert!(sampler.admit(now, NATIVE));
        assert!(sampler.admit(now + SESSION_LIMIT - Duration::from_millis(1), NATIVE));
        assert!(!sampler.admit(
            now + SESSION_LIMIT,
            Phase {
                hidden: true,
                ..NATIVE
            }
        ));
        assert!(!sampler.admit(now + SESSION_LIMIT + SAMPLE_INTERVAL, NATIVE));
    }

    #[test]
    fn gui_zero_with_native_error_is_failure_not_zero_objects() {
        assert_eq!(gui_count_result(0, 87), Err(87));
        assert_eq!(gui_count_result(0, 0), Ok(0));
        assert_eq!(gui_count_result(4, 0), Ok(4));
        // A successful, nonzero result does not promise to clear last-error.
        assert_eq!(gui_count_result(4, 87), Ok(4));
    }

    #[test]
    fn failed_native_queries_are_not_reported_as_real_zeroes() {
        let snapshot = NativeSnapshot {
            memory: Err(5),
            handles: Ok(0),
            gdi_objects: Err(87),
            user_objects: Err(0),
        };
        assert_eq!(
            snapshot.to_string(),
            "private_bytes=error:win32:5 working_set_bytes=error:win32:5 \
             handles=ok:0 gdi_objects=error:win32:87 user_objects=error:win32:0"
        );
    }

    #[test]
    fn hidden_and_windowless_transitions_sample_immediately() {
        let mut sampler = Sampler::default();
        let now = Instant::now();
        let hidden = Phase {
            hidden: true,
            ..NATIVE
        };
        let windowless = Phase {
            windowless: true,
            ..hidden
        };
        assert!(sampler.admit(now, NATIVE));
        assert!(sampler.admit(now, hidden));
        assert!(!sampler.admit(now, hidden));
        assert!(sampler.admit(now, windowless));
        assert!(sampler.admit(now, NATIVE));
        assert!(!sampler.admit(now, NATIVE));
    }

    #[test]
    fn first_sample_then_ten_second_boundary() {
        let mut sampler = Sampler::default();
        let start = Instant::now();
        assert!(sampler.admit(start, NATIVE));
        assert!(!sampler.admit(start, NATIVE));
        assert!(!sampler.admit(start + Duration::from_millis(9_999), NATIVE));
        assert!(sampler.admit(start + SAMPLE_INTERVAL, NATIVE));
        assert!(!sampler.admit(start + SAMPLE_INTERVAL, NATIVE));
    }
}
