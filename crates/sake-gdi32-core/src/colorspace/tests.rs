//! 色空間の関数の性質の試験。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_winapi::args::{DataLength, Hcolorspace, Hdc, RecordableDc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::calls::{self, Colors, Selection, Spaces};
use super::profile;
use super::{ColorSpace, LENGTH_A, LENGTH_W, log_bytes, missing_profile};
use crate::dc::Hgdi;
use crate::objects::Deletion;

/// 標準の色空間のハンドルと、DC のハンドル。
const STANDARD: Hgdi = Hgdi(1);
const DC: Hgdi = Hgdi(2);
/// ゲストの構造体と出力先の番地。
const AT: u32 = 0x1000;

/// 色空間の表の模型。
#[derive(Default)]
struct Table {
    spaces: BTreeMap<u32, ColorSpace>,
    chosen: Option<Hgdi>,
    managed: BTreeSet<u32>,
    named: bool,
}

impl Table {
    fn fresh() -> Table {
        let mut table = Table { chosen: Some(STANDARD), ..Table::default() };
        table.spaces.insert(STANDARD.0, ColorSpace::STANDARD);
        table
    }
}

impl Spaces for Table {
    fn add_space(&mut self, space: ColorSpace) -> Option<Hgdi> {
        let handle = u32::try_from(self.spaces.len()).ok()?.checked_add(100)?;
        self.spaces.insert(handle, space);
        Some(Hgdi(handle))
    }

    fn space(&self, handle: Hgdi) -> Option<ColorSpace> {
        self.spaces.get(&handle.0).copied()
    }

    fn standard_space(&self) -> Hgdi {
        STANDARD
    }

    fn first_profile_name(&mut self) -> bool {
        !core::mem::replace(&mut self.named, true)
    }

    fn chosen(&self, dc: Hgdi) -> Option<Hgdi> {
        self.chosen.filter(|_| dc == DC)
    }

    fn has_profile(&self, handle: Hgdi) -> bool {
        handle == DC
    }

    fn swap(&mut self, Selection { dc, space }: Selection) -> Option<Hgdi> {
        let old = self.chosen(dc)?;
        self.chosen = Some(space);
        Some(old)
    }

    fn is_managed(&self, dc: Hgdi) -> bool {
        self.managed.contains(&dc.0)
    }

    fn delete_space(&mut self, handle: Hgdi) -> Deletion {
        if handle == STANDARD {
            Deletion::Untouched
        } else {
            self.spaces.remove(&handle.0);
            Deletion::Remove
        }
    }
}

fn zeroed(len: u32) -> BTreeMap<u32, u8> {
    (0..len).map(|offset| (AT.wrapping_add(offset), 0)).collect()
}

/// 出力先へ書いた LOGCOLORSPACE から同じ色空間が作れること (文字種 `encoding`)。
fn round_trip(encoding: Encoding) -> Result<(), Halt> {
    let length = encoding.pick(LENGTH_A, LENGTH_W);
    let mut table = Table::fresh();
    let mut memory = zeroed(length);
    let at = Va::new(AT);
    let handle = Hcolorspace(STANDARD.0);
    let args = (handle, at, DataLength(length));
    let colors = Colors { spaces: &mut table, guest: Guest::sole(&mut memory) };
    let answer = if encoding == Encoding::Wide { calls::get_log_color_space_w(colors, args)? } else { calls::get_log_color_space_a(colors, args)? };
    assert_eq!((answer.value, answer.error), (1, Some(WinError::FILE_NOT_FOUND)));
    let colors = Colors { spaces: &mut table, guest: Guest::sole(&mut memory) };
    let made = if encoding == Encoding::Wide { calls::create_color_space_w(colors, (at,))? } else { calls::create_color_space_a(colors, (at,))? };
    // 名前は一度求めたので、最後のエラーは変わらない。
    assert_eq!(made.error, None);
    assert_eq!(table.space(Hgdi(made.value)), Some(ColorSpace::STANDARD));
    Ok(())
}

#[test]
fn a_told_color_space_makes_the_same_space() {
    assert!(round_trip(Encoding::Ansi).is_ok());
    assert!(round_trip(Encoding::Wide).is_ok());
}

/// 道筋と sRGB のプロファイルの名前だけは、無いと決めない。
#[test]
fn only_plain_unknown_names_are_missing() {
    let missing = |name: &str| missing_profile(&name.encode_utf16().collect::<Vec<_>>());
    assert!(missing("asb."));
    assert!(missing("ｓRGB Color Space Profile.icm"));
    assert!(!missing("C:\\a.icm"));
    assert!(!missing("srgb color space profile.icm"));
}

proptest! {
    /// 出力先の大きさが足りないときは何も書かず、足りるときは LOGCOLORSPACE を書くこと。
    #[test]
    fn a_short_buffer_is_left_alone(size in 0u32..0x300, encoding in prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]) {
        let length = encoding.pick(LENGTH_A, LENGTH_W);
        let mut table = Table::fresh();
        let mut memory = zeroed(0x300);
        let args = (Hcolorspace(STANDARD.0), Va::new(AT), DataLength(size));
        let colors = Colors { spaces: &mut table, guest: Guest::sole(&mut memory) };
        let answer = if encoding == Encoding::Wide { calls::get_log_color_space_w(colors, args) } else { calls::get_log_color_space_a(colors, args) };
        let answer = answer.map_err(|_| TestCaseError::fail("書けなかった"))?;
        let wrote = memory.values().any(|byte| *byte != 0);
        prop_assert_eq!(answer.value, u32::from(size >= length));
        prop_assert_eq!(wrote, size >= length);
        if wrote {
            let written: Vec<u8> = memory.values().copied().take(log_bytes(&ColorSpace::STANDARD, encoding).len()).collect();
            prop_assert_eq!(written, log_bytes(&ColorSpace::STANDARD, encoding));
        }
    }

    /// 選び直すと前のハンドルを返し、消した色空間は選べないこと。
    #[test]
    fn choosing_returns_the_previous_space(dc in prop_oneof![Just(0u32), Just(DC.0), Just(9u32)], keep in any::<bool>()) {
        let mut table = Table::fresh();
        let made = table.add_space(ColorSpace::STANDARD).map_or_default(|handle| handle.0);
        let mut memory = zeroed(4);
        if !keep {
            let colors = Colors { spaces: &mut table, guest: Guest::sole(&mut memory) };
            let gone = calls::delete_color_space(colors, (Hcolorspace(made),)).map_err(|_| TestCaseError::fail("消せなかった"))?;
            prop_assert_eq!(gone.value, 1);
        }
        let colors = Colors { spaces: &mut table, guest: Guest::sole(&mut memory) };
        let set = calls::set_color_space(colors, (Hdc(dc), Hcolorspace(made)));
        match (dc, keep) {
            (0, _) => prop_assert_eq!(set.map(|answer| answer.error).ok(), Some(Some(WinError::INVALID_HANDLE))),
            (_, false) => prop_assert_eq!(set.map(|answer| answer.value).ok(), Some(0)),
            (2, true) => {
                prop_assert_eq!(set.map(|answer| answer.value).ok(), Some(STANDARD.0));
                let colors = Colors { spaces: &mut table, guest: Guest::sole(&mut memory) };
                let now = calls::get_color_space(colors, (Hdc(dc),)).map(|answer| answer.value);
                prop_assert_eq!(now.ok(), Some(made));
                prop_assert_eq!(calls::choose(&mut table, Selection { dc: DC, space: STANDARD }).map(|answer| answer.value).ok(), Some(made));
            }
            (_, true) => prop_assert!(set.is_err()),
        }
    }

    /// パスは大きさが足りるときだけ書き、要る文字数を返す。DC でなければ何も書かない。
    #[test]
    fn a_profile_path_is_written_when_it_fits(dc in prop_oneof![Just(DC.0), Just(9u32)], offered in 60u32..80, wide in any::<bool>(), buffered in any::<bool>()) {
        let expected = "C:\\Windows\\system32\\spool\\drivers\\color\\sRGB Color Space Profile.icm\0";
        let needed = u32::try_from(expected.len()).map_err(|_| TestCaseError::fail("長い"))?;
        let mut table = Table::fresh();
        let mut memory = zeroed(512);
        let mut guest = Guest::sole(&mut memory);
        guest.write_words(Va::new(AT), &[offered]).map_err(|_| TestCaseError::fail("大きさが書けない"))?;
        let out = if buffered { Va::new(AT + 64) } else { Va::new(0) };
        let colors = Colors { spaces: &mut table, guest };
        let call = if wide { profile::get_icm_profile_w } else { profile::get_icm_profile_a };
        let answer = call(colors, (RecordableDc(dc), Va::new(AT), out));
        let fits = offered >= needed;
        if dc != DC.0 {
            prop_assert_eq!(answer.map(|answer| answer.error).ok(), Some(Some(WinError::INVALID_PARAMETER)));
        } else if fits && !buffered && wide {
            prop_assert!(answer.is_err());
        } else {
            prop_assert_eq!(answer.map(|answer| answer.value).ok(), Some(u32::from(fits && buffered)));
        }
        let mut guest = Guest::sole(&mut memory);
        let [size] = guest.words::<1>(Va::new(AT)).map_err(|_| TestCaseError::fail("大きさが読めない"))?;
        let faulting = fits && !buffered && wide;
        prop_assert_eq!(size, if dc == DC.0 && !faulting { needed } else { offered });
        let written = dc == DC.0 && fits && buffered;
        let text: Vec<u8> = expected.bytes().flat_map(|byte| if wide { vec![byte, 0] } else { vec![byte] }).collect();
        let mut seen = vec![0; text.len()];
        guest.read_into(Va::new(AT + 64), &mut seen).map_err(|_| TestCaseError::fail("入れ物が読めない"))?;
        prop_assert_eq!(seen == text, written);
    }
}
