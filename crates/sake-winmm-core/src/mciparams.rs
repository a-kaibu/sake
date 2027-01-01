//! MCI の構造体の命令の引数の欄の位置。mmsystem の構造体は 1 バイト詰めで、DWORD_PTR・ポインタ・ハンドルの欄は
//! 番地の幅なので、x64 では後ろの欄がずれる。

use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

/// 欄の幅の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// DWORD_PTR・ポインタ・ハンドル。
    Pointer,
    /// DWORD・UINT・LONG。
    Dword,
}

use Field::{Dword as D, Pointer as P};

use crate::mci::MciCase;

/// ゲストの命令の構造体の、欄の幅と先頭の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// 番地の幅。
    pub width: Word,
    /// 構造体の先頭。
    pub at: Va,
}

impl Params {
    /// 欄の並び `fields` の初めの `N` 個を、32 ビットの値にして読む。
    ///
    /// # 契約
    /// - 拒む: 読めない欄
    /// - 後: 各欄の値。番地の欄は [`pointer`] @test(prop_fields_are_read_in_both_widths) @test(sake::guests x64mciwave::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 読めない構造体。
    pub fn read<const N: usize>(self, guest: &mut Guest<'_>, fields: &[Field]) -> Result<[u32; N], Halt> {
        let unreadable = || Halt::Refused(MciCase::UnreadableMciStruct.into());
        let mut values = [0; N];
        for (index, (value, field)) in values.iter_mut().zip(fields).enumerate() {
            let at = address(self.width, self.at, fields, index);
            *value = if size(self.width, *field) == 8 {
                let [low, high] = guest.words::<2>(at).or_fault()?.map_err(|_| unreadable())?;
                pointer(Halves { low, high })
            } else {
                let [word] = guest.words::<1>(at).or_fault()?.map_err(|_| unreadable())?;
                word
            };
        }
        Ok(values)
    }
}

/// MCI_GENERIC_PARMS (dwCallback)。
pub const GENERIC: [Field; 1] = [P];
/// MCI_OPEN_PARMS (dwCallback・wDeviceID・lpstrDeviceType・lpstrElementName・lpstrAlias)。
pub const OPEN: [Field; 5] = [P, D, P, P, P];
/// MCI_PLAY_PARMS (dwCallback・dwFrom・dwTo)。
pub const PLAY: [Field; 3] = [P, D, D];
/// MCI_SEEK_PARMS (dwCallback・dwTo)。
pub const SEEK: [Field; 2] = [P, D];
/// MCI_SET_PARMS (dwCallback・dwTimeFormat・dwAudio)。
pub const SET: [Field; 3] = [P, D, D];
/// MCI_STATUS_PARMS (dwCallback・dwReturn・dwItem・dwTrack)。
pub const STATUS: [Field; 4] = [P, P, D, D];
/// MCI_GETDEVCAPS_PARMS (dwCallback・dwReturn・dwItem)。
pub const CAPABILITY: [Field; 3] = [P, D, D];
/// MCI_DGV_WINDOW_PARMS (dwCallback・hWnd・nCmdShow・lpstrText)。
pub const WINDOW: [Field; 4] = [P, P, D, P];
/// MCI_DGV_PUT_PARMS と MCI_DGV_RECT_PARMS (dwCallback・rc の 4 辺)。
pub const RECTANGLE: [Field; 5] = [P, D, D, D, D];

/// 幅 `word` の欄 `field` のバイト数。
#[must_use]
pub const fn size(word: Word, field: Field) -> u32 {
    match (word, field) {
        (Word::Wide, Field::Pointer) => 8,
        (Word::Narrow, Field::Pointer | Field::Dword) | (Word::Wide, Field::Dword) => 4,
    }
}

/// 欄の並び `fields` の `index` 番目の位置。並びより後ろなら全体の大きさ。
#[must_use]
pub fn offset(word: Word, fields: &[Field], index: usize) -> u32 {
    fields.iter().take(index).map(|field| size(word, *field)).fold(0, u32::saturating_add)
}

/// `base` の構造体の欄の並び `fields` の `index` 番目の番地。
#[must_use]
pub fn address(word: Word, base: Va, fields: &[Field], index: usize) -> Va {
    Va::new(base.get().wrapping_add(offset(word, fields, index)))
}

/// 番地の幅の欄の下と上の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Halves {
    /// 下の 32 ビット。
    pub low: u32,
    /// 上の 32 ビット。
    pub high: u32,
}

/// 番地の幅の欄の二語を 32 ビットの値にする。ハンドルと番地は下の 32 ビット (x64 の擬似ハンドルは符号を広げた値)、
/// 4 GiB を超える番地は読めない番地 (すべて 1) にする。
#[must_use]
pub const fn pointer(Halves { low, high }: Halves) -> u32 {
    if high == 0 || (high == u32::MAX && low > 0x7FFF_FFFF) { low } else { u32::MAX }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::testing::Window;
    use kome::ProcessId;
    use sake_winapi::guest::{Access, Cause, MemFault, Memory};

    /// どの番地も読めないメモリ。
    struct Unmapped;

    impl Memory for Unmapped {
        fn load(&mut self, _: ProcessId, at: Va, _: &mut [u8]) -> Result<(), Halt> {
            Err(Halt::Fault(MemFault { addr: at.get(), access: Access::Read, cause: Cause::NotPresent }))
        }

        fn store(&mut self, _: ProcessId, at: Va, _: &[u8]) -> Result<(), Halt> {
            Err(Halt::Fault(MemFault { addr: at.get(), access: Access::Write, cause: Cause::NotPresent }))
        }

        fn writable(&mut self, _: ProcessId, at: Va, _: usize) -> Result<(), Halt> {
            Err(Halt::Fault(MemFault { addr: at.get(), access: Access::Write, cause: Cause::NotPresent }))
        }
    }

    proptest! {
        /// 番地の欄は x64 では 8 バイトで、後ろの欄はその分ずれて読める。読めない構造体は扱わない。
        #[test]
        fn prop_fields_are_read_in_both_widths(values in prop::array::uniform3(0u32..0x8000_0000), wide: bool) {
            let width = if wide { Word::Wide } else { Word::Narrow };
            let mut memory = Window::default();
            let mut bytes = Vec::new();
            for (value, field) in values.iter().zip(PLAY) {
                bytes.extend(value.to_le_bytes());
                if size(width, field) == 8 {
                    bytes.extend([0; 4]);
                }
            }
            Guest::sole(&mut memory).write(Va::new(Window::BASE), &bytes).unwrap();
            let params = Params { width, at: Va::new(Window::BASE) };
            prop_assert_eq!(params.read::<3>(&mut Guest::sole(&mut memory), &PLAY).ok(), Some(values));
            let refused = params.read::<3>(&mut Guest::sole(&mut Unmapped), &PLAY);
            prop_assert_eq!(refused, Err(Halt::Refused(MciCase::UnreadableMciStruct.into())));
        }

        /// 欄は重ならず順に並び、x64 では前の番地の欄の数の 4 倍だけ後ろにずれる。
        #[test]
        fn wide_fields_shift_by_the_pointers_before_them(fields in prop::collection::vec(prop_oneof![Just(P), Just(D)], 1..6), index in 0usize..6) {
            let before = fields.iter().take(index).filter(|field| **field == P).count();
            let narrow = offset(Word::Narrow, &fields, index);
            let wide = offset(Word::Wide, &fields, index);
            prop_assert_eq!(wide, narrow.saturating_add(u32::try_from(before).unwrap().saturating_mul(4)));
            prop_assert_eq!(address(Word::Wide, Va::new(0x1000), &fields, index), Va::new(wide.saturating_add(0x1000)));
            if let Some(field) = fields.get(index) {
                prop_assert_eq!(offset(Word::Wide, &fields, index.saturating_add(1)), wide.saturating_add(size(Word::Wide, *field)));
            }
        }

        /// 32 ビットに収まる番地と符号を広げたハンドルは下の語、他は読めない番地。
        #[test]
        fn pointers_keep_their_low_word_when_they_fit(value: u32) {
            prop_assert_eq!(pointer(Halves { low: value, high: 0 }), value);
            prop_assert_eq!(pointer(Halves { low: value, high: u32::MAX }), if value > 0x7FFF_FFFF { value } else { u32::MAX });
            prop_assert_eq!(pointer(Halves { low: value, high: 1 }), u32::MAX);
        }
    }
}
