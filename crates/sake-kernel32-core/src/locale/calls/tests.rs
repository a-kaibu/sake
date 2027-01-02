use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, Flags, LocaleNumber, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::info::get_locale_info_a;
use super::named::{default_locale_name, get_locale_info_ex, get_locale_info_w, get_user_default_locale_name};
use super::numbers::{convert_default_locale, get_system_default_locale_name, lcid_to_locale_name, locale_name_to_lcid};
use super::threads::{default_lcid, get_system_default_lang_id, get_thread_locale, locale_of, set_thread_locale};
use super::Localed;
use crate::codepage::CodePage;
use crate::locale::{Accepted, ThreadLocale};
use crate::testing::process;

/// 貸す状態の持ち主。
struct World {
    code_page: CodePage,
    own: Option<ThreadLocale>,
    accepted: Accepted,
    memory: BTreeMap<u32, u8>,
}

impl World {
    fn new(code_page: CodePage) -> Self {
        Self { code_page, own: None, accepted: Accepted::default(), memory: (0x1000..0x2000).map(|at| (at, 0xAA)).collect() }
    }

    fn call(&mut self, call: impl FnOnce(Localed<'_>) -> Result<Answer, Halt>) -> Result<Answer, Halt> {
        let (_, process) = process();
        call(Localed { code_page: self.code_page, own: Some(&mut self.own), accepted: &mut self.accepted, guest: Guest::new(&mut self.memory, process) })
    }

    /// `at` からの 0 で終わる UTF-16 の文字列を置く。
    fn put(&mut self, at: u32, text: &str) {
        let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        self.memory.extend((at..).zip(bytes));
    }

    /// `at` からの `units` 単位の文字列 (0 まで)。
    fn wide(&self, at: u32, units: u32) -> Vec<u16> {
        (0..units)
            .map(|i| {
                let low = at.wrapping_add(i.wrapping_mul(2));
                u16::from_le_bytes([*self.memory.get(&low).unwrap(), *self.memory.get(&low.wrapping_add(1)).unwrap()])
            })
            .take_while(|unit| *unit != 0)
            .collect()
    }
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn code_pages() -> impl Strategy<Value = CodePage> {
    prop_oneof![Just(CodePage::Japanese), Just(CodePage::Western)]
}

proptest! {
    /// 設定した地域はそのスレッドから読め、既定の番号に戻せる。言語の番号は既定の地域のもの。
    #[test]
    fn thread_locales_round_trip(code_page in code_pages()) {
        let mut world = World::new(code_page);
        let lcid = locale_of(code_page);
        prop_assert_eq!(world.call(|state| get_thread_locale(state, ())).unwrap().value, lcid);
        prop_assert_eq!(world.call(|state| default_lcid(state, ())).unwrap().value, lcid);
        prop_assert_eq!(world.call(|state| get_system_default_lang_id(state, ())).unwrap().value, lcid);
        prop_assert_eq!(world.call(|state| set_thread_locale(state, (LocaleNumber(0x0407),))).unwrap().value, 1);
        prop_assert_eq!(world.call(|state| get_thread_locale(state, ())).unwrap().value, 0x0407);
        prop_assert_eq!(world.call(|state| set_thread_locale(state, (LocaleNumber(0xFFFF),))).unwrap().error, Some(WinError::INVALID_PARAMETER));
        prop_assert_eq!(world.call(|state| set_thread_locale(state, (LocaleNumber(0),))).unwrap().value, 1);
        prop_assert_eq!(world.own, None);
    }

    /// 番号から引いた名前は、同じ番号へ戻る。
    #[test]
    fn default_names_follow_the_code_page(code_page in code_pages(), room in 0..12_u32) {
        let mut world = World::new(code_page);
        let name = default_locale_name(code_page);
        let user = world.call(|state| get_user_default_locale_name(state, (Va::new(0x1000), DataLength(room)))).unwrap();
        prop_assert_eq!(user.value, if room >= 6 { 6 } else { 0 });
        if room >= 6 {
            prop_assert_eq!(world.wide(0x1000, room), units(name));
        }
        let system = world.call(|state| get_system_default_locale_name(state, (Va::new(0x1100), DataLength(room)))).unwrap();
        prop_assert_eq!(system.value, if room >= 6 { 6 } else { 0 });
        let asked = world.call(|state| lcid_to_locale_name(state, (LocaleNumber(locale_of(code_page)), Va::new(0x1200), DataLength(12), Flags(0)))).unwrap();
        prop_assert_eq!(asked.value, 6);
        prop_assert_eq!(world.wide(0x1200, 12), units(name));
        let back = world.call(|state| locale_name_to_lcid(state, (Va::new(0x1200), Flags(0)))).unwrap();
        prop_assert_eq!(back.value, locale_of(code_page));
        let converted = world.call(|state| convert_default_locale(state, (LocaleNumber(0x400),))).unwrap();
        prop_assert_eq!(converted.value, locale_of(code_page));
    }

    /// 既定の地域の名前の問いと番号の問いは同じ値を書き、長さだけの問いは何も書かない。
    #[test]
    fn the_locale_name_is_read_as_ascii(code_page in code_pages()) {
        let mut world = World::new(code_page);
        world.put(0x1000, default_locale_name(code_page));
        let need = world.call(|state| get_locale_info_ex(state, (Va::new(0x1000), Number(0x005C), Va::new(0), DataLength(0)))).unwrap().value;
        let named = world.call(|state| get_locale_info_ex(state, (Va::new(0x1000), Number(0x005C), Va::new(0x1100), DataLength(need)))).unwrap();
        prop_assert_eq!(named.value, need);
        prop_assert_eq!(world.wide(0x1100, need), units(default_locale_name(code_page)));
        let numbered = world.call(|state| get_locale_info_w(state, (LocaleNumber(0), Number(0x005C), Va::new(0x1200), DataLength(need)))).unwrap();
        prop_assert_eq!(numbered.value, need);
        prop_assert_eq!(world.wide(0x1200, need), units(default_locale_name(code_page)));
        world.put(0x1000, "é");
        let foreign = world.call(|state| get_locale_info_ex(state, (Va::new(0x1000), Number(0x005C), Va::new(0), DataLength(0))));
        prop_assert!(matches!(foreign, Err(Halt::Refused(_))));
    }

    /// GetLocaleInfoA は入れ物の大きさが足りるときだけ全部を書く。
    #[test]
    fn locale_info_fits_or_fails(code_page in code_pages(), room in 1..32_u32) {
        let mut world = World::new(code_page);
        let need = world.call(|state| get_locale_info_a(state, (LocaleNumber(0x400), Number(0x0003), Va::new(0), DataLength(0)))).unwrap().value;
        let answer = world.call(|state| get_locale_info_a(state, (LocaleNumber(0x400), Number(0x0003), Va::new(0x1000), DataLength(room)))).unwrap();
        prop_assert_eq!(answer.value, if room >= need { need } else { 0 });
        prop_assert_eq!(answer.error.is_none(), room >= need);
    }
}

proptest! {
    /// NULL の名前は地域の名前でなく、空の名前はそう (不変の地域)。
    #[test]
    fn only_a_null_or_bad_name_is_invalid(page in code_pages()) {
        let mut world = World::new(page);
        prop_assert_eq!(world.call(|state| crate::locale::calls::named::is_valid_locale_name(state, (Va::new(0),))).unwrap().value, 0);
        world.memory.insert(0x1000, 0);
        world.memory.insert(0x1001, 0);
        prop_assert_eq!(world.call(|state| crate::locale::calls::named::is_valid_locale_name(state, (Va::new(0x1000),))).unwrap().value, 1);
    }
}
