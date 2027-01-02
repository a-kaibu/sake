//! スレッドの進め方 (kernel32 の `GetCurrentThread`・`SetThreadPriority`・`GetThreadPriority`・`Sleep`・`SleepEx`・`ResumeThread`・`SwitchToThread`)。
//!
//! SDL 1.2 の音のスレッドは、始めに自分の優先度を THREAD_PRIORITY_HIGHEST にする
//! (guest/semaphore.golden)。sake のスレッドの進め方は優先度で変わらないので、優先度は
//! 覚えて GetThreadPriority に答えるだけ (終わったスレッドもハンドルが残る間は置けて読める。guest/waitmany.golden)。
//! `Sleep` は何も待たない期限つきの待機で、期限まで呼んだスレッドを止める (SDL_Delay)。

use sake::win::kernel32::roster::{roster, running};
use sake_kernel32_core::thread::calls::running::{get_current_thread, resume_thread, switch_to_thread};
use sake_kernel32_core::thread::calls::placing::{get_thread_priority, set_thread_priority};
use sake::win::api::{Api, api};

/// スレッドの疑似ハンドルと優先度の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "ResumeThread", pure(running) resume_thread),
    api!(Kernel32, "GetCurrentThread", pure(running) get_current_thread),
    api!(Kernel32, "SetThreadPriority", narrow pure(roster) set_thread_priority),
    api!(Kernel32, "GetThreadPriority", narrow pure(roster) get_thread_priority),
    api!(Kernel32, "SwitchToThread", narrow pure(running) switch_to_thread),
];
