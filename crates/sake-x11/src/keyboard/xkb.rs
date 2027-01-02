//! XKB のキーボードの表。中身は Xvfb (evdev の us 配列) が XKB の要求に答える値。

mod controls;
mod interprets;
mod keys;
mod names;
mod symbols1;
mod symbols2;
mod types1;
mod types2;

pub(crate) use self::controls::{CONTROLS, GROUP_COMPAT, INDICATORS, REAL_INDICATORS};
pub(crate) use self::interprets::INTERPRETS;
pub(crate) use self::keys::{ACTIONS, BEHAVIORS, EXPLICIT, MODIFIER_MAP, VIRTUAL_MODIFIERS, VIRTUAL_MODIFIER_MAP};
pub(crate) use self::names::{COMPONENT_NAMES, GROUP_NAMES, INDICATOR_NAMES, KEY_ALIASES, KEY_NAMES, VIRTUAL_MODIFIER_NAMES};

/// 修飾の組。`mask` は実の修飾 `real` と仮の修飾 `virtual_mods` を合わせた実の修飾。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mods {
    pub(crate) mask: u8,
    pub(crate) real: u8,
    pub(crate) virtual_mods: u16,
}

const fn mods(mask: u8, real: u8, virtual_mods: u16) -> Mods {
    Mods { mask, real, virtual_mods }
}

/// 型の、修飾の組から段を選ぶ一行。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub(crate) active: u8,
    pub(crate) mods: Mods,
    pub(crate) level: u8,
}

const fn entry(active: u8, mods: Mods, level: u8) -> Entry {
    Entry { active, mods, level }
}

/// 鍵の型。
#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyType {
    pub(crate) mods: Mods,
    pub(crate) levels: u8,
    /// 名前の atom。
    pub(crate) name: u32,
    /// 段の名前の atom。
    pub(crate) level_names: &'static [u32],
    pub(crate) entries: &'static [Entry],
    /// 有れば、[`Entry`] ごとの残す修飾。
    pub(crate) preserve: Option<&'static [Mods]>,
}

/// 一つのキーの記号。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Symbols {
    /// 群ごとの型の番号。
    pub(crate) types: [u8; 4],
    /// 下位 4 ビットが群の数、上位が外れた群の扱い。
    pub(crate) group_info: u8,
    pub(crate) width: u8,
    pub(crate) syms: &'static [u32],
}

const fn symbols(types: [u8; 4], group_info: u8, width: u8, syms: &'static [u32]) -> Symbols {
    Symbols { types, group_info, width, syms }
}

/// 対応表の一行。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Interpret {
    pub(crate) sym: u32,
    /// 修飾・照らし方・仮の修飾・旗。
    pub(crate) matching: [u8; 4],
    pub(crate) action: [u8; 8],
}

const fn interpret(sym: u32, matching: [u8; 4], action: [u8; 8]) -> Interpret {
    Interpret { sym, matching, action }
}

/// 表示灯の点く条件。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Indicator {
    /// 旗・見る群の種類・群・見る修飾の種類。
    pub(crate) which: [u8; 4],
    pub(crate) mods: Mods,
    pub(crate) controls: u32,
}

const fn indicator(which: [u8; 4], mods: Mods, controls: u32) -> Indicator {
    Indicator { which, mods, controls }
}

/// `XkbGetControls` の答えの欄。並びは通信の順。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Controls {
    /// 鍵盤で動かすポインタのボタン・群の数・群の外れの扱い・内側の修飾・無視する固定の修飾・内側の実の修飾・無視する固定の実の修飾・詰め物。
    pub(crate) bytes: [u8; 8],
    /// 内側の仮の修飾・無視する固定の仮の修飾・繰り返しの待ちと間隔・遅いキー・跳ね返り・ポインタの 4 つの時間。
    pub(crate) words: [u16; 10],
    pub(crate) mouse_keys_curve: i16,
    /// `AccessX` の選択・時間切れ・時間切れの選択の mask と値・詰め物。
    pub(crate) access_words: [u16; 5],
    /// 時間切れの操作の mask と値、有効な操作。
    pub(crate) longs: [u32; 3],
    /// キーごとの繰り返し (ビット列)。
    pub(crate) per_key_repeat: [u8; 32],
}

/// 一番小さいキーの番号。
pub(crate) const MIN_KEY: u8 = 8;
/// 一番大きいキーの番号。
pub(crate) const MAX_KEY: u8 = 255;
/// 型の数。
pub(crate) const TYPE_COUNT: u8 = 24;

/// `index` 番目の型。
pub(crate) fn key_type(index: u8) -> Option<&'static KeyType> {
    let index = usize::from(index);
    types1::TYPES.get(index).or_else(|| index.checked_sub(types1::TYPES.len()).and_then(|at| types2::TYPES.get(at)))
}

/// キー `code` の記号。
pub(crate) fn key_symbols(code: u8) -> Option<&'static Symbols> {
    let at = usize::from(code.checked_sub(MIN_KEY)?);
    symbols1::KEYS.get(at).or_else(|| at.checked_sub(symbols1::KEYS.len()).and_then(|at| symbols2::KEYS.get(at)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// どのキーも、群ごとの段を全て持つ。中核の割り当ての始めの記号と同じ。
        #[test]
        fn every_key_fills_its_groups(code in MIN_KEY..=MAX_KEY) {
            let keys = key_symbols(code).unwrap();
            prop_assert_eq!(keys.syms.len(), usize::from(keys.group_info & 0x0F).saturating_mul(usize::from(keys.width)));
            for group in 0..(keys.group_info & 0x0F) {
                let named = key_type(keys.types[usize::from(group)]).unwrap();
                prop_assert!(named.levels <= keys.width);
            }
        }

        #[test]
        fn every_type_entry_is_a_level_of_the_type(index in 0..TYPE_COUNT) {
            let named = key_type(index).unwrap();
            prop_assert!(named.entries.iter().all(|entry| entry.level < named.levels));
            prop_assert!(named.preserve.is_none_or(|kept| kept.len() == named.entries.len()));
        }
    }
}
