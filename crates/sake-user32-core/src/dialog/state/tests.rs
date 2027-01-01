//! MapDialogRect の性質の試験。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::Rect;
use sake_host::screen::Screen;
use sake_text::Wide;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};

use sake_winapi::word::Word;

use super::{Dialogs, Mapping, Modal, Mode, dlgproc_offset, map_dialog_rect, procedure_word};
use crate::dialog::{Base, Units, to_pixels};
use crate::stray::Handles;
use crate::testing::thread_of;
use crate::window::{Family, Life, NewWindow};
use crate::windows::Windows;

/// 単位が `0` のダイアログ一つ。
struct One(Modal);

impl Dialogs for One {
    fn modal(&self, _: Hwnd) -> Option<&Modal> {
        Some(&self.0)
    }
}

/// コンボボックスの一覧も IME のウィンドウも持たないハンドル。
struct Plain;

impl Handles for Plain {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }

    fn ime_window(&self, _: Hwnd) -> bool {
        false
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// ゲストの RECT の四つは、覚えた基準の単位で画素にした値に書き換わる。
    #[test]
    fn a_rectangle_is_mapped_by_the_base_units(given: [i16; 4], across in 1_i32..40, down in 1_i32..80) {
        let dialog = Hwnd(2);
        let at = Rect { left: 0, top: 0, right: 1, bottom: 1 };
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        windows.open(&mut surfaces, dialog, NewWindow { atom: 0xC001, thread: thread_of(1), proc_addr: 0, style: 0, ex_style: 0, instance: 0, window: at, client: at, visible: false, text: Wide::default(), life: Life::Alive, family: Family::Top, children: Vec::new() });
        let modal = Modal { font: 0, units: (across, down), def_id: 0, def_chosen: false, focus: None, ended: None, owner: None, mode: Mode::Modeless, wide: false, idle_told: false };
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let mut memory = sake_ordered::BTreeMap::new();
        let fields = given.map(i32::from);
        let rect = Va::new(0x1000);
        for (offset, byte) in (0_u32..).zip(fields.iter().flat_map(|field| field.to_le_bytes())) {
            memory.insert(rect.get().wrapping_add(offset), byte);
        }
        let dialogs = One(modal);
        map_dialog_rect(Mapping { windows: &windows, handles: &Plain, dialogs: &dialogs, guest: Guest::new(&mut memory, process) }, (dialog, rect)).unwrap();
        let [x, y, cx, cy] = fields;
        let expected: Vec<u8> = to_pixels(Units { x, y, cx, cy }, Base { across, down }).iter().flat_map(|value| value.to_le_bytes()).collect();
        let written = Guest::new(&mut memory, process).read::<16>(rect).unwrap();
        prop_assert_eq!(written.to_vec(), expected);
    }

    #[test]
    fn a_value_that_fits_32_bits_comes_back(low in any::<u32>(), high in 1u32..u32::MAX) {
        let widened = u64::from_le_bytes(i64::from(low.cast_signed()).to_le_bytes());
        for width in [Word::Narrow, Word::Wide] {
            prop_assert_eq!(procedure_word(widened, width), Some(low));
        }
        // 32 ビットのプログラムの引数は、上の位が 0 で届く。
        prop_assert_eq!(procedure_word(u64::from(low), Word::Narrow), Some(low));
        prop_assert_eq!(procedure_word(u64::from(low), Word::Wide), (low < 0x8000_0000).then_some(low));
        let far = widened ^ (u64::from(high) << 32);
        prop_assert_eq!(procedure_word(far, Word::Wide), None);
        prop_assert_eq!(procedure_word(far, Word::Narrow), (far >> 32 == 0).then_some(low));
    }

    #[test]
    fn the_procedure_word_follows_the_result(wide in any::<bool>()) {
        let (word, offset) = if wide { (Word::Wide, 8) } else { (Word::Narrow, 4) };
        prop_assert_eq!(dlgproc_offset(word), offset);
    }
}
