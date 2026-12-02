//! The instant replay's test on someone's computer, for the developer: the app's own engine for
//! two minutes on the primary monitor, and a report to send. The settings window's page for
//! developers starts it as `--replay-test`, a process of its own: the island isn't needed and
//! isn't touched. One runs at a time.
//!
//! The report is in English, for the developer: the computer (Windows, processor, memory, video
//! cards, displays, the hardware encoders), then every 10 s what the engine costs, and the clips
//! saved halfway, 10 s later (it must hold only those 10 s) and at the end. The clips are
//! deleted once measured, and no path is written: the user's name stays out of the report.

use super::{Engine, Event, Setup, default_dir, video::encoders};
use crate::{
    capture::{
        Source,
        sound::{Balance, Sound},
        video::{Codec, Format, Quality, Rate, Recipe},
    },
    gpu, mf, platform,
};
use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{FILETIME, POINT},
    Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
    System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        SystemInformation::{GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO},
        Threading::{GetCurrentProcess, GetProcessTimes},
    },
};

/// Held by the running test: the settings window reads it to say so.
pub const RUNNING: &str = "Local\\GreatIsland.ReplayTest";
/// The last line of a finished report.
pub const DONE: &str = "done.";
const REPORT: &str = "replay-test.log";
/// How long the final clip may take to be written.
const FINAL_WAIT: Duration = Duration::from_secs(60);

pub struct Test {
    pub seconds: u64,
    /// Seconds the ring keeps.
    pub length: u32,
    pub sound: Sound,
    pub rate: Rate,
    pub folder: PathBuf,
    pub keep_clips: bool,
}

impl Default for Test {
    fn default() -> Self {
        Self {
            seconds: 120,
            length: 60,
            sound: Sound::System,
            rate: Rate::Thirty,
            folder: folder(),
            keep_clips: false,
        }
    }
}

pub fn folder() -> PathBuf {
    std::env::temp_dir().join("Great Island").join("Replay test")
}

pub fn report_path() -> PathBuf {
    folder().join(REPORT)
}

/// The settings window's button: the test in a process of its own, which outlives the window.
pub fn launch() -> bool {
    std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).arg("--replay-test").spawn())
        .is_ok()
}

/// `--replay-test`: the test with its usual terms, then the report shown in Explorer, so it is
/// found even with the settings window closed.
pub fn start_from_settings() {
    if !platform::claim_single_instance(RUNNING) {
        return;
    }
    if let Ok(path) = run(Test::default()) {
        let _ = crate::capture::adapters::show_in_folder(&path);
    }
}

pub fn running() -> bool {
    platform::instance_running(RUNNING)
}

pub fn report_ready() -> bool {
    std::fs::read_to_string(report_path()).is_ok_and(|text| text.trim_end().ends_with(DONE))
}

struct Report(File);

impl Report {
    fn line(&mut self, text: &str) {
        println!("{text}");
        // Written at once: a report cut by a crash still shows how far it got.
        let _ = writeln!(self.0, "{text}");
    }
}

/// Runs the test and writes its report into `test.folder`; the report's path.
pub fn run(test: Test) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(&test.folder)?;
    let path = test.folder.join(REPORT);
    let mut report = Report(File::create(&path)?);
    let crashed = path.clone();
    std::panic::set_hook(Box::new(move |info| {
        if let Ok(mut file) = OpenOptions::new().append(true).open(&crashed) {
            let _ = writeln!(file, "PANIC: {info}");
        }
    }));
    computer(&mut report, &test);
    measure(&mut report, &test);
    report.line(DONE);
    Ok(path)
}

fn computer(report: &mut Report, test: &Test) {
    report.line(&format!(
        "Great Island {} replay test, Windows build {}",
        env!("CARGO_PKG_VERSION"),
        platform::windows_build()
    ));
    report.line(&format!(
        "processor: {}, {} threads; memory {:.1} GB",
        platform::processor_name(),
        cores(),
        memory_total() as f64 / (1024.0 * 1024.0 * 1024.0)
    ));
    for card in gpu::cards() {
        report.line(&format!("video card: {card}"));
    }
    for display in platform::displays() {
        report.line(&format!(
            "display: {}×{}{}",
            display.size.0,
            display.size.1,
            if display.primary { " (primary, tested)" } else { "" }
        ));
    }
    // Media Foundation for the encoders' list; the engine starts its own on its thread.
    let _media = mf::Session::start();
    for codec in [Codec::H264, Codec::Hevc] {
        let list = encoders(codec).map_or_else(|e| format!("can't list: {e}"), |l| l.join("; "));
        report.line(&format!("hardware {codec:?} encoders: {list}"));
    }
    report.line(&format!(
        "test: {} s, length {} s, sound {:?}, {} fps, H.264, high quality",
        test.seconds,
        test.length,
        test.sound,
        test.rate.fps()
    ));
}

fn measure(report: &mut Report, test: &Test) {
    let monitor = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }.0 as isize;
    // The capture item gives the monitor's real size; the plan clips the area to it.
    let source = Source::whole(monitor, u32::MAX, u32::MAX);
    let setup = Setup {
        recipe: Recipe {
            format: Format {
                quality: Quality::High,
                rate: test.rate,
                codec: Codec::H264,
            },
            sound: test.sound,
            microphone: None,
            balance: Balance::default(),
        },
        length: test.length,
        thumb_width: 320,
        ring: default_dir(),
    };
    let engine = match Engine::start(source, setup, || {}) {
        Ok(engine) => engine,
        Err(failed) => {
            report.line(&format!("the engine did not start: {failed:?}"));
            return;
        }
    };

    let begun = Instant::now();
    let at = || begun.elapsed().as_secs_f64();
    let cores = cores();
    let (mut cpu_then, mut at_then) = (cpu_time(), Instant::now());
    let (mut cpu_sum, mut cpu_n, mut memory_peak) = (0.0, 0u32, 0.0f64);
    let mut next_line = Duration::from_secs(10);
    let half = Duration::from_secs(test.seconds / 2);
    let planned = [half, half + Duration::from_secs(10)];
    let mut saves = 0;
    let mut clips: Vec<PathBuf> = Vec::new();
    let save = |saves: &mut u32, why: &str, report: &mut Report| {
        *saves += 1;
        report.line(&format!("{:>6.1} s  save #{saves} ({why})", at()));
        engine.save(&test.folder, &format!("replay-test {saves:02}"));
    };
    let mut stopped = false;
    loop {
        std::thread::sleep(Duration::from_millis(100));
        for event in engine.drain() {
            stopped |= tell(report, at(), event, &mut clips);
        }
        if stopped {
            break;
        }
        let elapsed = begun.elapsed();
        if usize::try_from(saves).is_ok_and(|n| n < planned.len() && elapsed >= planned[n]) {
            save(&mut saves, "planned", report);
        }
        if elapsed >= next_line {
            next_line += Duration::from_secs(10);
            let (cpu_now, at_now) = (cpu_time(), Instant::now());
            let wall = at_now.duration_since(at_then).as_nanos() as f64 / 100.0;
            let share = (cpu_now - cpu_then) as f64 / wall / cores as f64 * 100.0;
            (cpu_then, at_then) = (cpu_now, at_now);
            cpu_sum += share;
            cpu_n += 1;
            let memory = memory_mb();
            memory_peak = memory_peak.max(memory);
            let stats = engine.stats();
            report.line(&format!(
                "{:>6.1} s  cpu {share:5.2}% of all cores, memory {memory:6.1} MB, frames {} (dropped {}), ring {:.1} MB holding {:.1} s",
                elapsed.as_secs_f64(),
                stats.frames.load(Ordering::Relaxed),
                stats.dropped.load(Ordering::Relaxed),
                stats.disk.load(Ordering::Relaxed) as f64 / 1e6,
                stats.held_ms.load(Ordering::Relaxed) as f64 / 1000.0,
            ));
        }
        if elapsed >= Duration::from_secs(test.seconds) {
            break;
        }
    }
    if !stopped {
        save(&mut saves, "the end", report);
        let until = Instant::now() + FINAL_WAIT;
        let mut done = false;
        while !done && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(200));
            for event in engine.drain() {
                done |= matches!(event, Event::Saved { .. } | Event::SaveFailed(_) | Event::Nothing);
                stopped |= tell(report, at(), event, &mut clips);
            }
            done |= stopped;
        }
        if !done {
            report.line("the final clip did not come in a minute");
        }
    }
    drop(engine);
    report.line(&format!(
        "average cpu {:.2}% of all cores, memory peak {memory_peak:.1} MB; ring folder empty after stop: {}",
        if cpu_n > 0 { cpu_sum / f64::from(cpu_n) } else { 0.0 },
        is_empty(&default_dir())
    ));
    if !test.keep_clips {
        for clip in clips {
            let _ = std::fs::remove_file(clip);
        }
    }
}

/// Writes what the engine said; `true` — it has stopped.
fn tell(report: &mut Report, at: f64, event: Event, clips: &mut Vec<PathBuf>) -> bool {
    match event {
        Event::Started { encoder } => report.line(&format!("{at:>6.1} s  started, encoder: {encoder}")),
        Event::Saved {
            path,
            duration_ms,
            bytes,
            size,
            ..
        } => {
            report.line(&format!(
                "{at:>6.1} s  saved {} — {:.2} s, {:.1} MB, {}×{}",
                path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                duration_ms as f64 / 1000.0,
                bytes as f64 / 1e6,
                size.0,
                size.1
            ));
            clips.push(path);
        }
        Event::Nothing => report.line(&format!("{at:>6.1} s  nothing new to save")),
        Event::SaveFailed(failed) => report.line(&format!("{at:>6.1} s  save failed: {failed:?}")),
        Event::Stopped(failed) => {
            report.line(&format!("{at:>6.1} s  STOPPED: {failed:?}"));
            return true;
        }
        Event::Sound(note) => report.line(&format!("{at:>6.1} s  sound: {note:?}")),
        Event::FellBack(failed) => report.line(&format!("{at:>6.1} s  fell back to H.264: {failed:?}")),
    }
    false
}

/// Processor time of this process so far, in 100 ns units.
fn cpu_time() -> u64 {
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    unsafe {
        let _ = GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        );
    }
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    ticks(kernel) + ticks(user)
}

fn memory_mb() -> f64 {
    let mut c = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb);
    }
    c.WorkingSetSize as f64 / (1024.0 * 1024.0)
}

fn memory_total() -> u64 {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut status) }.map_or(0, |()| status.ullTotalPhys)
}

fn cores() -> u64 {
    let mut info = SYSTEM_INFO::default();
    unsafe { GetSystemInfo(&mut info) };
    u64::from(info.dwNumberOfProcessors.max(1))
}

fn is_empty(dir: &Path) -> bool {
    std::fs::read_dir(dir).map_or(true, |mut entries| entries.next().is_none())
}
