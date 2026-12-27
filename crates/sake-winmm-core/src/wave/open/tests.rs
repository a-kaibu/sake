use proptest::prelude::*;
use sake_winapi::args::{DeviceNumber, Flags, Param};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Operation, Step};

use super::{Asked, Devices, Notify, Route, Told, WAVE_MAPPER, Waiting, WaveOutOpen};
use crate::wave::pcm::{Pcm, WaveFormat};

/// 呼び出し一つと、頼みの答え。
#[derive(Clone, Copy, Debug)]
struct Call {
    out: u32,
    device: u32,
    callback: u32,
    flags: u32,
    sounds: bool,
    window: bool,
    format: Result<Pcm, u32>,
}

/// 処理を終わりまで進めて、返した番号か、開く頼みの通知の仕方を答える。
fn run(call: Call) -> Result<u32, (Route, Notify)> {
    let state = Devices { sounds: call.sounds };
    let args = (Va::new(call.out), DeviceNumber(call.device), Va::new(0x1000), Param(call.callback), Param(7), Flags(call.flags));
    let mut step = WaveOutOpen::start(state, args).expect("start");
    loop {
        match step {
            Step::Done(Answer { value, .. }) => return Ok(value),
            Step::Ask(Asked::Install(install), Waiting::Installed) => return Err((install.route, install.notify)),
            Step::Ask(ask, next) => {
                let told = match ask {
                    Asked::Window(_) => Told::Window(call.window),
                    Asked::Format(_) => Told::Format(call.format),
                    Asked::Install(_) => unreachable!("開く頼みの続きは Installed"),
                };
                step = WaveOutOpen::resume(state, next, told).expect("resume");
            }
        }
    }
}

/// 実機で測った順を一つずつ書いた答え (guest/waveopen.golden)。
fn expected(call: Call) -> Result<u32, (Route, Notify)> {
    let kind = (call.flags >> 16) & 7;
    let notify = match (kind, call.callback) {
        (1, 0) | (3, 0) | (0 | 4 | 6 | 7, _) => Notify::Nothing,
        (1, hwnd) => Notify::Window(sake_winapi::args::Hwnd(hwnd)),
        (2, thread) => Notify::Thread(thread),
        (3, proc_addr) => Notify::Function { proc_addr, instance: 7 },
        (_, event) => Notify::Event(sake_winapi::args::Handle(event)),
    };
    let query = call.flags & 1 != 0;
    if matches!(notify, Notify::Window(_)) && !call.window {
        return Ok(11);
    }
    if call.flags & 0x7E00 != 0 {
        return Ok(10);
    }
    if !query && call.out == 0 {
        return Ok(11);
    }
    let route = match call.device {
        0 => Route::Device,
        WAVE_MAPPER => Route::Mapper,
        _ => return Ok(2),
    };
    if !call.sounds {
        return Ok(2);
    }
    if route == Route::Mapper && call.flags & 4 != 0 {
        return Ok(10);
    }
    match call.format {
        Err(code) => Ok(code),
        Ok(_) if query => Ok(0),
        Ok(_) => Err((route, notify)),
    }
}

/// 8000 Hz の 16 ビットのモノラル。
fn pcm() -> Pcm {
    Pcm::new(WaveFormat { tag: 1, channels: 1, rate: 8000, avg: 16000, block: 2, bits: 16 }).expect("pcm")
}

proptest! {
    #[test]
    fn checks_come_in_the_measured_order(
        out in prop_oneof![Just(0), Just(0x2000)],
        device in prop_oneof![Just(0), Just(WAVE_MAPPER), 1_u32..4],
        callback in prop_oneof![Just(0), any::<u32>()],
        flags in prop_oneof![any::<u32>(), (0_u32..8, 0_u32..16).prop_map(|(kind, low)| (kind << 16) | low)],
        sounds in any::<bool>(),
        window in any::<bool>(),
        bad in any::<bool>(),
    ) {
        let format = if bad { Err(32) } else { Ok(pcm()) };
        let call = Call { out, device, callback, flags, sounds, window, format };
        let (got, want) = (run(call), expected(call));
        prop_assert_eq!(got, want);
    }
}
