use proptest::prelude::*;
use sake_geom::Point;
use sake_winapi::word::Word;
use sake_kernel32_core::codepage::CodePage;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Haccel, Hwnd};
use sake_winapi::guest::Va;
use sake_winapi::portable::MsgAt;
use sake_winapi::step::{Answer, Operation, Step};

use super::{AccelAsk, TranslateAcceleratorW, Translating};
use crate::accel::route::WM_COMMAND;
use crate::accel::{Accels, FVIRTKEY, Row};
use crate::keys::Keys;
use crate::menu::Menus;
use crate::message::{Msg, TickCount};
use crate::testing::{guest_of, memory_at, no_strays, thread_of, windows_of};
use crate::windowmenu::WindowMenus;
use crate::windows::Windows;

const WINDOW: Hwnd = Hwnd(2);
const AT: u32 = 0x1000;

struct Fake {
    windows: Windows,
    menus: Menus,
    bars: WindowMenus,
    accels: Accels,
    keys: Keys,
    memory: BTreeMap<u32, u8>,
}

impl Fake {
    fn translate(&mut self, hwnd: Hwnd, table: u32, message: Msg) -> Result<Step<AccelAsk, super::Searching>, sake_winapi::step::Halt> {
        for (byte, at) in message.to_bytes(Word::Narrow).iter().zip(AT..) {
            self.memory.insert(at, *byte);
        }
        let state = Translating {
            windows: &self.windows,
            strays: no_strays(),
            menus: &self.menus,
            bars: &self.bars,
            accels: &self.accels,
            keys: Some(&self.keys),
            thread: thread_of(1),
            guest: guest_of(&mut self.memory),
            pages: CodePage::Western,
        };
        TranslateAcceleratorW::start(state, (hwnd, Haccel(table), MsgAt::narrow(Va::new(AT))))
    }
}

fn fake(key: u16, cmd: u16) -> (Fake, u32) {
    let mut accels = Accels::default();
    let table = accels.insert_made(vec![Row { flags: FVIRTKEY, key, cmd }]).unwrap_or(0);
    let windows = windows_of(&[(WINDOW, 1)]);
    (Fake { windows, menus: Menus::default(), bars: WindowMenus::default(), accels, keys: Keys::default(), memory: memory_at(AT, &[]) }, table)
}

fn msg(message: u32, wparam: u64) -> Msg {
    Msg { hwnd: WINDOW.0, message, wparam, lparam: 0, time: TickCount::from_guest(0), pt: Point { x: 0, y: 0 } }
}

proptest! {
    /// 合った仮想キーは、メニューの行が無ければ WM_COMMAND だけを送る。合わないキーとキーでないメッセージは 0。
    #[test]
    fn a_matching_key_sends_the_command(key in 0x41_u16..0x5B, cmd in 1_u16..0x100, pressed in 0x41_u16..0x5B, message in prop_oneof![Just(0x0100_u32), Just(0x000F_u32)]) {
        let (mut fake, table) = fake(key, cmd);
        let turn = fake.translate(WINDOW, table, msg(message, u64::from(pressed)));
        if message == 0x0100 && pressed == key {
            let sends = matches!(turn, Ok(Step::Ask(AccelAsk::Run { hwnd: WINDOW, message: WM_COMMAND, wparam, route: None }, _)) if wparam == 0x1_0000 | u32::from(cmd));
            prop_assert!(sends);
        } else {
            prop_assert_eq!(turn, Ok(Step::Done(Answer::new(0))));
        }
    }

    /// NULL のウィンドウは表を見ずに 0。
    #[test]
    fn a_null_window_translates_nothing(table in any::<u32>(), key in 0x41_u16..0x5B) {
        let (mut fake, _) = fake(key, 1);
        let turn = fake.translate(Hwnd(0), table, msg(0x0100, u64::from(key)));
        prop_assert_eq!(turn, Ok(Step::Done(Answer::new(0))));
    }
}
