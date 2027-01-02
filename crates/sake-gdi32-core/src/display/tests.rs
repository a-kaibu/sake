//! 表示の装置の DC を作る関数の性質の試験。

use sake_winapi::encoding::Encoding;
use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};

use super::*;

/// 名前の番地。
const DRIVER: u32 = 0x1000;
const DEVICE: u32 = 0x2000;

/// 作った段階を並べる表。
#[derive(Default)]
struct Made(Vec<Display>);

impl Devices for Made {
    fn create_display_dc(&mut self, made: Display) -> Option<Hgdi> {
        self.0.push(made);
        Some(Hgdi(100))
    }
}

/// 番地 `at` に終わりの 0 を付けた名前を置く (`encoding` が W なら UTF-16)。
fn put(memory: &mut BTreeMap<u32, u8>, at: u32, name: &str, encoding: Encoding) {
    let text = name.bytes().chain([0]);
    let bytes: Vec<u8> = if encoding == Encoding::Wide { text.flat_map(|byte| [byte, 0]).collect() } else { text.collect() };
    memory.extend((at..).zip(bytes));
}

type Call = fn(Opening<'_>, (Va, Va, Va, Va)) -> Result<Answer, Halt>;

proptest! {
    /// DC を作るのはドライバーが "DISPLAY" のとき (大文字と小文字は見ない) だけで、CreateIC は `Information` で作る。
    /// NULL のドライバーに "DISPLAY" の装置は ERROR_INVALID_PRINTER_NAME。
    #[test]
    fn only_the_display_driver_opens(driver in prop_oneof![Just("DISPLAY"), Just("display"), Just("SAKEDRV")], which in 0usize..4, null_driver in any::<bool>()) {
        let calls: [(Call, Encoding, Display); 4] = [
            (create_dc_a, Encoding::Ansi, Display::Live),
            (create_dc_w, Encoding::Wide, Display::Live),
            (create_ic_a, Encoding::Ansi, Display::Information),
            (create_ic_w, Encoding::Wide, Display::Information),
        ];
        let (call, encoding, stage) = calls[which];
        let (mut devices, mut memory) = (Made::default(), BTreeMap::new());
        put(&mut memory, DRIVER, driver, encoding);
        put(&mut memory, DEVICE, "DISPLAY", encoding);
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let first = Va::new(if null_driver { 0 } else { DRIVER });
        let device = Va::new(if null_driver { DEVICE } else { 0 });
        let answer = call(Opening { devices: &mut devices, guest: Guest::new(&mut memory, process) }, (first, device, Va::new(0), Va::new(0))).expect("答え");
        let opens = !null_driver && driver.eq_ignore_ascii_case("DISPLAY");
        prop_assert_eq!(answer.value, if opens { 100 } else { 0 });
        prop_assert_eq!(devices.0, if opens { vec![stage] } else { Vec::new() });
        prop_assert_eq!(answer.error, null_driver.then_some(WinError::code::<1801>()));
    }
}
