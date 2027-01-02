//! 一時のディレクトリの名前を読む関数 (kernel32 の `GetTempPathA`・`GetTempPathW`)。
//!
//! `GetTempPathW` は入れ物の全体を書く (guest/temppathw.golden): 名前の後ろを 0 で埋め、収まらなければ全てを 0 にするか、
//! 終わりの区切りだけが収まらない名前を区切り無しで書く ([`temp_answer`])。

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::counts::{Cells, Grown, Room};
use sake_kernel32_core::files::fullpath::{Full, fold};
use sake_kernel32_core::files::names::NamePage;
use sake_kernel32_core::memory::regions::Region;
use sake_num::host_len;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Directories, Out, WINDOWS, broken, refuse_null, refused, under_root, write_bytes};
use crate::path::{BACKSLASH, current_units, decode, encode_units};

/// GetTempPathA が順に読む環境変数 (Windows 実機 guest/temppath.golden: TMP、無ければ TEMP、無ければ USERPROFILE)。
const TEMP_VARIABLES: [&[u8]; 3] = [b"TMP", b"TEMP", b"USERPROFILE"];

/// GetTempPathW が一度に書くバイト数 (環境変数の名前の上限 32767 単位より長い)。
const ZEROED: usize = 0x1_0000;

/// 一時のディレクトリの名前の元。
struct TempName {
    /// 環境変数の値の単位。変数が無ければ `full` と同じ。
    raw: Vec<u16>,
    /// 値の完全な名前 (区切りを `\\` にし、名前の書いたドライブの文字を保つ。終わりの区切りは足さない)。
    full: Vec<u16>,
}

/// 一時のディレクトリの名前の元を探す。
///
/// # 契約
/// - 拒む: 空の値、完全な名前にできない値
/// - 後: TMP・TEMP・USERPROFILE の順に最初にある変数の値とその完全な名前、どれも無ければ Windows のディレクトリの名前。存在しないディレクトリでもそのまま (guest/temppath.golden) @test(sake::guests temppath::the_default_host_matches_windows) @test(sake::guests temppathw::the_default_host_matches_windows)
fn temp_name(state: &dyn Directories) -> Result<TempName, Halt> {
    let code_page = state.code_page();
    let mut found = None;
    for name in TEMP_VARIABLES {
        found = state.environment().value(name, code_page).map_err(broken)?;
        if found.is_some() {
            break;
        }
    }
    let Some(value) = found else {
        let full = under_root(&[WINDOWS]);
        return Ok(TempName { raw: full.clone(), full });
    };
    if value.is_empty() {
        return Err(Halt::Refused(Kernel32Case::TempPathEmptyValue.into()));
    }
    let raw = decode(&value, NamePage::ansi(code_page)).map_err(refused)?;
    let Some(Full { bytes: full, .. }) = fold(&raw, &current_units(state.current_dir())) else {
        return Err(Halt::Refused(Kernel32Case::TempPathInvalidName.into()));
    };
    Ok(TempName { raw, full })
}

/// `GetTempPathA(size, buffer)`: 一時のディレクトリの完全な名前を、区切りで終わらせて書く (guest/temppath.golden)。
///
/// # Errors
/// [`write_name`] の拒むもの、空の値と完全な名前にできない値。
pub fn get_temp_path_a(state: &mut dyn Directories, (size, buffer): (DataLength, Va)) -> Result<Answer, Halt> {
    let mut units = temp_name(state)?.full;
    if units.last() != Some(&BACKSLASH) {
        units.push(BACKSLASH);
    }
    let name = encode_units(&units, state.code_page()).map_err(refused)?;
    write_bytes(state.guest(), Out { buffer, size: size.0 }, &name)
}

/// 名前の長さと、`\\` で終わるか。
#[derive(Clone, Copy)]
pub(super) struct Shape {
    /// 単位の数。
    pub(super) len: u32,
    /// `\\` で終わる。
    pub(super) closed: bool,
}

impl Shape {
    /// 名前 `units` の形。
    ///
    /// # 契約
    /// - 拒む: 長さが 32 ビットを超える名前
    /// - 後: 単位の数と、最後の単位が `\\` か @test(sake::guests temppathw::the_default_host_matches_windows)
    fn of(units: &[u16]) -> Result<Shape, Halt> {
        Ok(Shape { len: u32::try_from(units.len()).map_err(|_| broken("一時のディレクトリの名前の長さ"))?, closed: units.last() == Some(&BACKSLASH) })
    }

    /// 終わりの区切りを足した長さ。
    ///
    /// # 契約
    /// - 後: 区切りで終わればその長さ、他は 1 を足した長さ @kani(temp_path_answers)
    const fn ended(self) -> u32 {
        if self.closed { self.len } else { self.len.saturating_add(1) }
    }
}

/// GetTempPathW が入れ物に書くもの (後ろは全て 0)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TempText {
    /// 区切りで終わる名前。
    Ended,
    /// 終わりの区切りを足していない完全な名前。
    Bare,
    /// 何も (全て 0)。
    Zeros,
}

/// 値の形が `raw`、完全な名前の形が `full` のとき、大きさ `size` 単位の入れ物に書くものと返す値。
///
/// # 契約
/// - 拒む: 値は収まるが完全な名前が収まらなければ `None` (値より長くなる相対の名前。測っていない)
/// - 後: 値が終わりの 0 と一緒に収まらなければ全て 0 と、値に区切りを足して 0 を含めた長さ。収まれば、区切りで終わる名前も収まるなら書いてその長さ、完全な名前だけが収まるならそれと、区切りと 0 を含めた長さ @kani(temp_path_answers) @test(sake::guests temppathw::the_default_host_matches_windows)
pub(super) const fn temp_answer(raw: Shape, full: Shape, size: u32) -> Option<(TempText, u32)> {
    if raw.len >= size {
        return Some((TempText::Zeros, raw.ended().saturating_add(1)));
    }
    if full.ended() < size {
        Some((TempText::Ended, full.ended()))
    } else if full.len < size {
        Some((TempText::Bare, full.ended().saturating_add(1)))
    } else {
        None
    }
}

/// `GetTempPathW(size, buffer)`: [`temp_answer`] の名前を書き、入れ物の残りを 0 で埋める (guest/temppathw.golden)。
///
/// # Errors
/// NULL の入れ物と 0 でない大きさ、測っていない形、書けない入れ物。
pub fn get_temp_path_w(state: &mut dyn Directories, (size, buffer): (DataLength, Va)) -> Result<Answer, Halt> {
    refuse_null(Out { buffer, size: size.0 })?;
    let TempName { raw, mut full } = temp_name(state)?;
    let (text, returned) = temp_answer(Shape::of(&raw)?, Shape::of(&full)?, size.0).ok_or_else(|| Halt::Refused(Kernel32Case::TempPathGrows.into()))?;
    match text {
        TempText::Zeros => full.clear(),
        TempText::Ended if full.last() != Some(&BACKSLASH) => full.push(BACKSLASH),
        TempText::Ended | TempText::Bare => {}
    }
    if size.0 != 0 {
        let mut bytes: Vec<u8> = full.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        // 名前の後の 0 は区切って書く: 大きさはゲストの渡す値で、メモリの終わりより先まで求められても、書けない所で止まる。
        let whole = Cells { count: host_len(size.0), width: 2 }.bytes();
        bytes.resize(whole.min(ZEROED), 0);
        let mut written = 0_usize;
        let mut guest = state.guest();
        while written < whole {
            let at = u32::try_from(written).ok().and_then(|written| (Region { base: buffer.get(), len: written }).end()).ok_or_else(|| broken("書ける所の終わり"))?;
            guest.write(Va::new(at), &bytes)?;
            written = Grown { len: written, more: bytes.len() }.total();
            bytes = vec![0; Room { capacity: whole, used: written }.left().min(ZEROED)];
        }
    }
    Ok(Answer::new(returned))
}

/// `GetTempPath2W(size, buffer)`: SYSTEM でないプロセスは [`get_temp_path_w`] と同じで、最後のエラーを 0 にする
/// (guest/region.golden)。
///
/// # Errors
/// [`get_temp_path_w`] と同じ。
pub fn get_temp_path2_w(state: &mut dyn Directories, args: (DataLength, Va)) -> Result<Answer, Halt> {
    let told = get_temp_path_w(state, args)?;
    Ok(Answer::fail(WinError::SUCCESS, told.value))
}

/// `GetTempPath2A(size, buffer)`: SYSTEM でないプロセスは [`get_temp_path_a`] と同じで、最後のエラーを 0 にする
/// (guest/region.golden)。
///
/// # Errors
/// [`get_temp_path_a`] と同じ。
pub fn get_temp_path2_a(state: &mut dyn Directories, args: (DataLength, Va)) -> Result<Answer, Halt> {
    let told = get_temp_path_a(state, args)?;
    Ok(Answer::fail(WinError::SUCCESS, told.value))
}
