//! GetObjectA と GetObjectW が論理フォントについて書くバイト。
//!
//! Windows の論理フォントの実体は ENUMLOGFONTEXDVW (LOGFONTW の前の 28 バイト、名前の欄 4 つ、軸の無い DESIGNVECTOR)
//! の 356 バイトで、A の関数はそれを ENUMLOGFONTEXDVA に直して書く。全て Windows 実機 guest/objectw.golden で測った。

use super::before_nul;
use sake_num::{Absent, OrAbsent};
use crate::cases::Gdi32Case;
use sake_kernel32_core::codepage::{self, CodePage, cp932::Invalid};
use sake_save::Save;

/// LOGFONTA の大きさ。
pub const NARROW_LEN: u32 = 60;
/// LOGFONTW の大きさ。
pub const WIDE_LEN: u32 = 92;
/// ENUMLOGFONTEXA の大きさ (LOGFONTA と全体の名前 64・形の名前 32・文字集合の名前 32)。
const NARROW_EXTENDED_LEN: u32 = 188;
/// ENUMLOGFONTEXDVA の大きさ (軸の無い DESIGNVECTOR の 8 バイトまで)。
const NARROW_RECORD_LEN: u32 = 260;
/// ENUMLOGFONTEXDVW の大きさ (軸の無い DESIGNVECTOR の 8 バイトまで)。
pub const WIDE_RECORD_LEN: u32 = 356;
/// 名前の欄 4 つ (32・64・32・32) の UTF-16 の単位の数。
pub const NAME_UNITS: usize = 160;
/// DESIGNVECTOR の印 (STAMP_DESIGNVECTOR)。
pub const DESIGN_STAMP: u32 = 0x0800_7664;

/// W の関数が作ったフォントの、名前の欄 4 つと DESIGNVECTOR の印。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Written {
    /// lfFaceName の 32、elfFullName の 64、elfStyle の 32、elfScript の 32 単位。
    names: [u16; NAME_UNITS],
    /// DESIGNVECTOR の dvReserved。
    stamp: u32,
}

/// 名前の欄の一つ: 全体の中の始まりと単位の数。
#[derive(Clone, Copy)]
struct Field {
    start: usize,
    units: usize,
}

const FACE: Field = Field { start: 0, units: 32 };
const FULL_NAME: Field = Field { start: 32, units: 64 };
const STYLE: Field = Field { start: 96, units: 32 };
const SCRIPT: Field = Field { start: 128, units: 32 };

impl Written {
    /// lfFaceName の NUL の前の単位。
    #[must_use]
    pub fn face(&self) -> Vec<u16> {
        self.field(FACE).to_vec()
    }

    /// 名前の欄の始めの単位を `units` にし、後ろを 0 にする。
    ///
    /// # 契約
    /// - 後: `units` (多くても 160) と後ろの 0、印 `stamp` @test(sake::guests objectw::the_default_host_matches_windows)
    #[must_use]
    pub fn new(units: impl IntoIterator<Item = u16>, stamp: u32) -> Written {
        let mut names = [0u16; NAME_UNITS];
        for (slot, unit) in names.iter_mut().zip(units) {
            *slot = unit;
        }
        Written { names, stamp }
    }

    /// 欄 `field` の NUL の前の単位。
    fn field(&self, field: Field) -> &[u16] {
        let all = self.names.get(field.start..).and_then(|rest| rest.get(..field.units)).absent_default(Absent::PastEnd);
        before_nul(all)
    }

    /// ENUMLOGFONTEXDVW の 356 バイト。
    ///
    /// # 契約
    /// - 後: 7 語 `header`、名前の欄、印、軸の数 0 @test(sake::guests objectw::the_default_host_matches_windows)
    #[must_use]
    pub fn record(&self, header: [u32; 7]) -> Vec<u8> {
        header
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .chain(self.names.iter().flat_map(|unit| unit.to_le_bytes()))
            .chain(self.stamp.to_le_bytes())
            .chain(0u32.to_le_bytes())
            .collect()
    }
}

/// 出力先の中の書く場所とバイト。
pub type Writes = Vec<(u32, Vec<u8>)>;

/// ANSI の名前の欄 `face` の A の関数で作ったフォントの欄。
///
/// # 契約
/// - 後: NUL の前のバイトを UTF-16 にした名前 (変換できない組は置き換える) と、空の他の欄 @test(sake::guests objectw::the_default_host_matches_windows)
#[must_use]
pub fn narrow_made(face: &[u8], code_page: CodePage) -> Written {
    let name = before_nul(face);
    // 置き換える変換は全ての列に単位を返す (`widen` の契約)。
    let units = codepage::widen(name, code_page, Invalid::Replace).into_iter().flatten();
    Written::new(units.take(FACE.units), DESIGN_STAMP)
}

/// GetObjectA が大きさ `size` (0 でない) の出力先に書くものと返す値。`header` は名前の前の 7 語、`face` は ANSI の
/// 名前の欄、`written` は他の欄。
///
/// 60 と 92 は名前を NUL まで、188 と 260 は全ての名前を NUL まで (260 は DESIGNVECTOR も) 書く。他の大きさは 260 まで
/// LOGFONTA とその後ろを書く。名前の NUL の後ろと 60 バイトより後ろは Windows では前に使ったスタックの残り (実行ごとに
/// 違う値) で、sake は 0 で埋める。
///
/// # 契約
/// - 拒む: 全体・形・文字集合の名前が ANSI にできないか欄に NUL を含めて収まらなければ `Err`
/// - 後: 上の書く場所とバイトと、返す値 @test(sake::guests objectw::the_default_host_matches_windows)
pub fn narrow_writes(header: [u32; 7], face: &[u8], written: &Written, size: u32, code_page: CodePage) -> Result<(Writes, u32), Gdi32Case> {
    let head = || header.iter().flat_map(|word| word.to_le_bytes());
    // 名前と NUL (欄を埋めた名前は欄の長さで切る)。
    let shown = face.iter().position(|&byte| byte == 0).map(|end| end.saturating_add(1)).absent(Absent::NotFound, face.len());
    let to_nul = || face.get(..shown).absent(Absent::PastEnd, face).iter().copied();
    match size {
        NARROW_LEN | WIDE_LEN => Ok((vec![(0, head().chain(to_nul()).collect())], NARROW_LEN)),
        NARROW_EXTENDED_LEN | NARROW_RECORD_LEN => {
            let mut writes = vec![(0, head().chain(to_nul()).collect())];
            // 欄の場所は LOGFONTA の後の 64・32・32 バイト。
            for (at, room, field) in [(60u32, 64usize, FULL_NAME), (124, 32, STYLE), (156, 32, SCRIPT)] {
                let mut bytes = codepage::ansi(written.field(field), code_page).filter(|bytes| bytes.len() < room).ok_or(Gdi32Case::FontExtendedNameNotInAnsi)?;
                bytes.push(0);
                writes.push((at, bytes));
            }
            // 全体の名前の欄の最後のバイトは、名前が短くても 0 にする。
            writes.push((123, vec![0]));
            if size == NARROW_RECORD_LEN {
                writes.push((NARROW_EXTENDED_LEN, written.stamp.to_le_bytes().into_iter().chain(0u32.to_le_bytes()).collect()));
            }
            Ok((writes, size))
        }
        _ => {
            let len = size.min(NARROW_RECORD_LEN);
            let logfont = head().chain(face.iter().copied()).chain(core::iter::repeat(0));
            Ok((vec![(0, logfont.zip(0..len).map(|(byte, _)| byte).collect())], len))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// 大きさは 260 と 356 で頭打ちになり、ENUMLOGFONTEXDVW は 356 バイト。
    #[test]
    fn sizes_stop_at_the_records() {
        let written = narrow_made(b"Kz\0", CodePage::Western);
        let header = [0; 7];
        assert_eq!(written.record(header).len(), sake_num::host_len(WIDE_RECORD_LEN));
        assert_eq!(28 + NAME_UNITS * 2 + 8, sake_num::host_len(WIDE_RECORD_LEN));
        for (size, answer) in [(1, 1), (60, 60), (92, 60), (188, 188), (260, 260), (261, 260), (u32::MAX, 260)] {
            let (_, got) = narrow_writes(header, b"Kz\0", &written, size, CodePage::Western).unwrap();
            assert_eq!(got, answer, "{size}");
        }
    }

    proptest! {
        /// どの大きさでも、書く場所は返す値 (188 と 260 は書き方の違う構造体の大きさ) の範囲を出ない。
        #[test]
        fn narrow_writes_stay_inside(size in 1u32.., header: [u32; 7], face in proptest::collection::vec(any::<u8>(), 32)) {
            let written = narrow_made(&face, CodePage::Western);
            let (writes, answer) = narrow_writes(header, &face, &written, size, CodePage::Western).unwrap();
            let end = writes.iter().map(|(at, bytes)| at.saturating_add(u32::try_from(bytes.len()).unwrap())).max().unwrap();
            prop_assert!(end <= answer.max(size.min(answer)));
            prop_assert!(answer <= NARROW_RECORD_LEN);
        }

        /// A の関数で作ったフォントに W の名前は無く、書いた名前は NUL の前までの 32 単位。
        #[test]
        fn a_face_ends_at_the_nul(bytes: [u8; 32], units in proptest::collection::vec(any::<u16>(), 0..=NAME_UNITS)) {
            let mut logfont = [0; 60];
            logfont[28..].copy_from_slice(&bytes);
            prop_assert_eq!(crate::logfont::Font::from_logfont(&logfont).wide_face(), None);
            let face = Written::new(units.iter().copied(), 0).face();
            prop_assert_eq!(face, units.iter().copied().take(FACE.units).take_while(|unit| *unit != 0).collect::<Vec<u16>>());
        }

        /// ENUMLOGFONTEXDVW は見出し、名前の欄、印、軸の数 0 を順に持つ。
        #[test]
        fn a_record_keeps_what_was_written(header: [u32; 7], units in proptest::collection::vec(any::<u16>(), 0..=NAME_UNITS), stamp: u32) {
            let record = Written::new(units.iter().copied(), stamp).record(header);
            prop_assert_eq!(record.len(), sake_num::host_len(WIDE_RECORD_LEN));
            let words: Vec<u32> = record.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
            prop_assert_eq!(&words[..7], &header);
            let kept: Vec<u16> = record[28..348].as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
            prop_assert_eq!(&kept[..units.len()], &units[..]);
            prop_assert!(kept[units.len()..].iter().all(|&unit| unit == 0));
            prop_assert_eq!(&words[87..], &[stamp, 0]);
        }
    }

    /// A の関数で作ったフォントの名前の欄は、ANSI の名前を UTF-16 にしたもの。
    #[test]
    fn a_narrow_name_widens() {
        let written = narrow_made(&[0x82, 0xA0, 0], CodePage::Japanese);
        assert_eq!(written.field(FACE), [0x3042]);
        assert!(written.field(FULL_NAME).is_empty());
    }
}
