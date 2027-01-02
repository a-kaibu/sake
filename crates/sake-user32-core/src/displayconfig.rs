//! 画面の構成を問う関数 (`GetDisplayConfigBufferSizes`・`QueryDisplayConfig`・`DisplayConfigGetDeviceInfo`)。画面は一つで、
//! アダプターと出力の名は `EnumDisplayDevices` と同じ CI の仮想機 (Hyper-V) のもの。
//!
//! Windows 実機 (guest/dispcfg.golden と docs/measured/user32.md) の決まり:
//! - 旗は下の三つのビット (全部・有効・データベース) のちょうど一つ。0x10 (仮想の形) と 0x20 は足せる。三つのビットが他の数なら 87。
//! - 経路は一つ、形は出力と元の二つ (仮想の形では要る数だけ 3 と答える)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
mod device;

use sake_geom::Size;
pub use device::display_config_get_device_info;

use sake_core::end::Case;
use sake_winapi::adapters::DisplayAdapter;
use sake_winapi::args::Flags;
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::User32Case;

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// 今の画面の幅と高さ。
    pub now: Size<u32>,
    /// 始めの画面の幅と高さ (モニターの勧める大きさ)。
    pub home: Size<u32>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// ERROR_INVALID_PARAMETER。
const INVALID: u32 = 87;
/// ERROR_INSUFFICIENT_BUFFER。
const INSUFFICIENT: u32 = 122;
/// 出力の番号。
pub const TARGET: u32 = 0x0054_5648;
/// 元の番号。
const SOURCE: u32 = 0;
/// 経路の数。
const PATHS: u32 = 1;
/// 形の数。
const MODES: u32 = 2;
/// 仮想の形で要る形の数。
const AWARE_MODES: u32 = 3;
/// 画面の周波数 (毎秒)。
const RATE: u32 = crate::screenmode::FREQUENCY;
/// 信号の形の、決まらない数。
const UNKNOWN_RATE: u32 = u32::MAX - 1;

/// 問う相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    /// QDC_ALL_PATHS・QDC_ONLY_ACTIVE_PATHS。
    Current,
    /// QDC_DATABASE_CURRENT。
    Database,
}

/// 旗を読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Request {
    scope: Scope,
    /// QDC_VIRTUAL_MODE_AWARE。
    aware: bool,
}

/// 旗 `flags` の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Read {
    Asked(Request),
    /// 87 を返す。
    Invalid,
    /// 測っていない旗。
    Unmeasured,
}

/// 旗を読む。
///
/// # 契約
/// - 後: 下の三つのビットがちょうど一つでなければ [`Read::Invalid`]。一つで 0x10・0x20 の他のビットがあれば [`Read::Unmeasured`]
///   @kani(user_display_config_flags) @test(sake::guests dispcfg::the_default_host_matches_windows)
const fn read_flags(flags: u32) -> Read {
    let scope = match flags & 7 {
        1 | 2 => Scope::Current,
        4 => Scope::Database,
        _ => return Read::Invalid,
    };
    if flags & !0x37 != 0 {
        return Read::Unmeasured;
    }
    Read::Asked(Request { scope, aware: flags & 0x10 != 0 })
}

fn asked(flags: Flags) -> Result<Option<Request>, Halt> {
    match read_flags(flags.0) {
        Read::Asked(request) => Ok(Some(request)),
        Read::Invalid => Ok(None),
        Read::Unmeasured => Err(Halt::Refused(Case::from(User32Case::DisplayConfig))),
    }
}

/// `GetDisplayConfigBufferSizes`。
///
/// # Errors
///
/// 書けなければ access violation。測っていない旗は扱わない。
///
/// # 契約
/// - 後: 番地が NULL なら 87 で何も書かない。旗が悪ければ経路の数を 0 にして 87。他は経路と形の数を書いて 0
///   @test(a_buffer_size_is_written_or_refused) @test(sake::guests dispcfg::the_default_host_matches_windows)
pub fn get_display_config_buffer_sizes(mut view: View<'_>, (flags, paths, modes): (Flags, Va, Va)) -> Result<Answer, Halt> {
    if paths.get() == 0 || modes.get() == 0 {
        return Ok(Answer::new(INVALID));
    }
    view.guest.write(paths, &0_u32.to_le_bytes())?;
    let Some(request) = asked(flags)? else { return Ok(Answer::new(INVALID)) };
    view.guest.write(paths, &PATHS.to_le_bytes())?;
    view.guest.write(modes, &(if request.aware { AWARE_MODES } else { MODES }).to_le_bytes())?;
    Ok(Answer::new(0))
}

/// 信号の形 (`DISPLAYCONFIG_VIDEO_SIGNAL_INFO`) の語: 画素の速さ、水平と垂直の周波数、有効と全体の大きさ、規格、走査。
///
/// # 契約
/// - 後: 速さと周波数は決まらない数で、有効と全体の大きさは `size` @test(sake::guests dispcfg::the_default_host_matches_windows)
const fn signal(Size { width, height }: Size<u32>) -> [u32; 12] {
    [UNKNOWN_RATE, 0, UNKNOWN_RATE, UNKNOWN_RATE, UNKNOWN_RATE, UNKNOWN_RATE, width, height, width, height, 255, 1]
}

/// 語を並べたバイト。
fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 経路の語と、書く位置。形が入りきらなければ、入らない形の番号の語は書かず、周波数は形のものになる。
///
/// # 契約
/// - 後: 形の番号の語は、その形が `room` に入るときだけ @kani(user_display_config_path) @test(sake::guests dispcfg::the_default_host_matches_windows)
fn path(room: u32, aware: bool) -> [Option<u32>; 18] {
    let [low, high] = luid_words();
    let complete = room >= MODES;
    let source_mode = if aware { 0x0001_FFFF } else { 1 };
    let target_mode = if aware { 0x0000_FFFF } else { 0 };
    let (numerator, denominator) = if complete { (RATE, 1) } else { (UNKNOWN_RATE, UNKNOWN_RATE) };
    [
        Some(low),
        Some(high),
        Some(SOURCE),
        complete.then_some(source_mode),
        Some(1),
        Some(low),
        Some(high),
        Some(TARGET),
        (room >= 1).then_some(target_mode),
        Some(u32::MAX),
        Some(1),
        Some(1),
        Some(numerator),
        Some(denominator),
        Some(1),
        Some(1),
        Some(1),
        Some(1),
    ]
}

/// 画面のアダプターの LUID の二つの語。
const fn luid_words() -> [u32; 2] {
    let [a, b, c, d, e, f, g, h] = DisplayAdapter::Screen.luid().bytes();
    [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h])]
}

/// 出力の形 (番号 0) と元の形 (番号 1) の、書く語。元の形は大きさ・画素の形・位置だけで、共用体の残りは書かない。
///
/// # 契約
/// - 後: 出力の形は 16 語、元の形は 9 語 @test(sake::guests dispcfg::the_default_host_matches_windows)
fn modes(now: Size<u32>) -> [Vec<u32>; 2] {
    let [low, high] = luid_words();
    let mut target = vec![2, TARGET, low, high];
    target.extend(signal(now));
    let Size { width, height } = now;
    let source = vec![1, SOURCE, low, high, width, height, 4, 0, 0];
    [target, source]
}

/// `QueryDisplayConfig`。
///
/// # Errors
///
/// 読み書きできなければ access violation。測っていない旗と、仮想の形で形の入れ物が足りない呼び方は扱わない。
///
/// # 契約
/// - 後: 旗が悪いか、経路の入れ物が無いか、データベースと問う種類の置き場所の有無が合わなければ 87 (置き場所の無いデータベースは
///   最後のエラーが 998)。形が入りきらなければ 122 で、入る分の形を書く。他は経路と形を書いて 0
///   @test(a_query_fills_or_refuses) @test(sake::guests dispcfg::the_default_host_matches_windows)
pub fn query_display_config(mut view: View<'_>, args: (Flags, Va, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let (flags, path_count, path_at, mode_count, mode_at, topology) = args;
    let [paths] = view.guest.words::<1>(path_count)?;
    let [capacity] = view.guest.words::<1>(mode_count)?;
    let Some(request) = asked(flags)? else { return Ok(Answer::new(INVALID)) };
    if paths < PATHS || path_at.get() == 0 {
        return Ok(Answer::new(INVALID));
    }
    let database = request.scope == Scope::Database;
    if database != (topology.get() != 0) {
        if !database {
            return Ok(Answer::new(INVALID));
        }
        // データベースの問いは、種類を置き場所 (NULL) へ書こうとして失敗し、その値を最後のエラーに残す。
        return match view.guest.write(topology, &0_u32.to_le_bytes()) {
            Err(Halt::Fault(fault)) => Ok(Answer::fail(WinError::of_buffer(fault, Side::Out), INVALID)),
            Err(halt) => Err(halt),
            Ok(()) => Ok(Answer::new(INVALID)),
        };
    }
    let room = if mode_at.get() == 0 { 0 } else { capacity };
    let complete = room >= MODES;
    if request.aware && !complete {
        return Err(Halt::Refused(Case::from(User32Case::DisplayConfig)));
    }
    for (at, mode) in (0_u32..).zip(modes(view.now)).take(sake_num::host_len(room)) {
        view.guest.write(mode_at.wrapping_add(at.wrapping_mul(64)), &bytes(&mode))?;
    }
    for (at, word) in (0_u32..).zip(path(room, request.aware)) {
        if let Some(word) = word {
            view.guest.write(path_at.wrapping_add(at.wrapping_mul(4)), &word.to_le_bytes())?;
        }
    }
    view.guest.write(path_count, &PATHS.to_le_bytes())?;
    if !complete {
        return Ok(Answer::new(INSUFFICIENT));
    }
    view.guest.write(mode_count, &MODES.to_le_bytes())?;
    if database {
        view.guest.write(topology, &1_u32.to_le_bytes())?;
    }
    Ok(Answer::new(0))
}
