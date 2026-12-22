//! ボリュームの情報 (kernel32 の `GetVolumeInformationA`・`GetVolumeInformationW`)。
//!
//! sake の機械の C: は、Windows を入れたときの既定のラベル "Windows" の NTFS ([`crate::win::kernel32::volume`] と同じ機械の決まり)。
//! 旗と部分の名前の最も長い長さは Windows 実機の NTFS と同じ値 (guest/volinfo.golden の flags・longest)、通し番号は機械ごとの値なので
//! sake の機械の決まりの値。
//!
//! 書く順は実機と同じ (guest/volinfo.golden の system_size・label_size): 使えない大きさの入れ物があれば何もせずに
//! ERROR_MORE_DATA。ラベル、通し番号、ファイルシステムの順に進み、入れ物が足りなければそこで ERROR_BAD_LENGTH で止まる。A 版は
//! 文字を終わりにまとめて書くので、途中で止まればラベルも書かない。

use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::folders::Chars;
use crate::win::{Reply, state};

use super::place::{Place, Target, look};
use super::put;

/// ボリュームの情報の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetVolumeInformationA", get_volume_information_a),
    api!(Kernel32, "GetVolumeInformationW", get_volume_information_w),
];

/// C: のラベル。
const LABEL: &[u8] = b"Windows";
/// C: のファイルシステム。
const SYSTEM: &[u8] = b"NTFS";
/// C: の通し番号。
const SERIAL: u32 = 0x5A4B_4531;
/// 部分の名前の最も長い長さ。
const LONGEST: u32 = 255;
/// NTFS の旗。
const FLAGS: u32 = 0x03E7_2EFF;
/// 問い合わせに使えるラベルの入れ物の最も小さい大きさ (guest/volinfo.golden の label_size)。
const LEAST_LABEL: u32 = 4;
/// 問い合わせに使えるファイルシステムの名前の入れ物の最も小さい大きさ (guest/volinfo.golden の system_size)。
const LEAST_SYSTEM: u32 = 2;

/// 文字の入れ物の、名前と終わりの 0 が入るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Room {
    /// 入れ物が無いか、足りる。
    Enough,
    /// 足りない。
    Short,
    /// 問い合わせに使えない大きさ。
    Unusable,
}

/// 書くものと、止まった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Written {
    /// ラベルを書く。
    pub(super) label: bool,
    /// 通し番号を書く。
    pub(super) serial: bool,
    /// 部分の名前の長さと旗とファイルシステムの名前を書く。
    pub(super) system: bool,
    /// 止まった理由 (全て書けば `None`)。
    pub(super) error: Option<WinError>,
}

/// 入れ物の大きさから、書くものを決める。
///
/// # 契約
/// - 後: 使えない大きさがあれば何も書かずに ERROR_MORE_DATA。ラベルが足りなければ何も書かずに ERROR_BAD_LENGTH。ファイルシステムの名前が足りなければ、通し番号と (W 版だけ) ラベルを書いて ERROR_BAD_LENGTH。他は全て書く @kani(volume_information_writes) @test(sake::guests volinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(Chars, Room, Room) -> Written)]
pub(super) const fn writes(chars: Chars, label: Room, system: Room) -> Written {
    const NOTHING: Written = Written { label: false, serial: false, system: false, error: None };
    match (label, system) {
        (Room::Unusable, _) | (_, Room::Unusable) => Written { error: Some(WinError::MORE_DATA), ..NOTHING },
        (Room::Short, _) => Written { error: Some(WinError::BAD_LENGTH), ..NOTHING },
        (Room::Enough, Room::Short) => Written { label: matches!(chars, Chars::Wide), serial: true, system: false, error: Some(WinError::BAD_LENGTH) },
        (Room::Enough, Room::Enough) => Written { label: true, serial: true, system: true, error: None },
    }
}

/// 名前の指すもの `place` のボリュームを答えない理由。
///
/// # 契約
/// - 拒む: なし
/// - 後: 根の形か区切りで終わる名前で C: の根を指せば `None`。空の名前・C: でないドライブ・途中の無い名前は ERROR_PATH_NOT_FOUND、区切りで終わらない名前と使えない名前は ERROR_INVALID_NAME、根でないディレクトリは ERROR_DIR_NOT_ROOT、ファイルは ERROR_DIRECTORY、無い名前は ERROR_FILE_NOT_FOUND @kani(volume_names_answer) @test(sake::guests volinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(Place) -> Option<WinError>)]
pub(super) const fn refusal(place: Place) -> Option<WinError> {
    match (place.closed, place.target) {
        (_, Target::Empty) | (true, Target::OtherDrive | Target::NoPath) => Some(WinError::PATH_NOT_FOUND),
        (false, _) | (true, Target::Invalid | Target::Device) => Some(WinError::INVALID_NAME),
        (true, Target::Root) => None,
        (true, Target::Directory) => Some(WinError::DIR_NOT_ROOT),
        (true, Target::File) => Some(WinError::DIRECTORY),
        (true, Target::NoFile) => Some(WinError::FILE_NOT_FOUND),
    }
}

/// 文字 `text` (ASCII) と終わりの 0 の、文字の形 `chars` のバイト。
///
/// # 契約
/// - 後: A 版は文字ごとに 1 バイト、W 版は 2 バイト @test(sake::guests volinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&[u8], Chars) -> Vec<u8>)]
fn spelled(text: &[u8], chars: Chars) -> Vec<u8> {
    let mut bytes = Vec::new();
    for byte in text.iter().chain(&[0]) {
        bytes.push(*byte);
        if chars == Chars::Wide {
            bytes.push(0);
        }
    }
    bytes
}

/// 入れ物 (在れば `given`、大きさ `size` 文字) に、長さ `length` の文字と終わりの 0 が入るか。`least` は問い合わせに使える
/// 最も小さい大きさ (Windows の中では、大きさから作る答えの構造体の、文字の他の部分が入る大きさ)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 入れ物が無ければ大きさを見ずに `Enough`。`least` より小さければ `Unusable`、終わりの 0 まで入らなければ `Short` @kani(volume_information_rooms) @test(sake::guests volinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(bool, u32, u32, u32) -> Room)]
pub(super) const fn room(given: bool, size: u32, least: u32, length: u32) -> Room {
    if !given {
        Room::Enough
    } else if size < least {
        Room::Unusable
    } else if size <= length {
        Room::Short
    } else {
        Room::Enough
    }
}

/// A 版か W 版の GetVolumeInformation。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの。書けない出力先はアクセス違反の返事
/// - 後: 名前が C: の根なら、[`writes`] の決めたものを NULL でない出力先へ書き、全て書けば TRUE (最後のエラーは変えない)、途中で止まればその理由で FALSE。他は [`refusal`] のエラーで FALSE @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Va, u32, Va, Va, Va, Va, u32)) -> Result<Reply, End>)]
fn get_volume_information(
    ctx: &mut Ctx<'_, '_, Kernel32>,
    api: &'static str,
    chars: Chars,
    (root, label, label_size, serial, longest, flags, system, system_size): (Va, Va, u32, Va, Va, Va, Va, u32),
) -> Result<Reply, End> {
    match look(ctx, api, root, chars)? {
        Ok(place) => {
            if let Some(error) = refusal(place) {
                return ctx.fail(error, FALSE);
            }
        }
        Err(reply) => return Ok(reply),
    }
    let length = |text: &[u8]| u32::try_from(text.len()).map_err(|_| state("ボリュームの文字の長さ"));
    let written = writes(chars, room(label.get() != 0, label_size, LEAST_LABEL, length(LABEL)?), room(system.get() != 0, system_size, LEAST_SYSTEM, length(SYSTEM)?));
    let outputs = [
        (written.label, label, spelled(LABEL, chars)),
        (written.serial, serial, SERIAL.to_le_bytes().to_vec()),
        (written.system, longest, LONGEST.to_le_bytes().to_vec()),
        (written.system, flags, FLAGS.to_le_bytes().to_vec()),
        (written.system, system, spelled(SYSTEM, chars)),
    ];
    for (write, out, bytes) in outputs {
        if write && let Err(reply) = put(ctx, out, &bytes)? {
            return Ok(reply);
        }
    }
    match written.error {
        Some(error) => ctx.fail(error, FALSE),
        None => Ok(Reply::Return(TRUE)),
    }
}

/// # 契約
/// - 拒む: `get_volume_information` の拒むもの
/// - 後: `get_volume_information` の答え (名前は既定の ANSI コードページ) @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_volume_information` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, u32, Va, Va, Va, Va, u32)) -> Result<Reply, End>)]
fn get_volume_information_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Va, u32, Va, Va, Va, Va, u32)) -> Result<Reply, End> {
    get_volume_information(ctx, "GetVolumeInformationA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: `get_volume_information` の拒むもの
/// - 後: `get_volume_information` の答え (名前は UTF-16) @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_volume_information` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, u32, Va, Va, Va, Va, u32)) -> Result<Reply, End>)]
fn get_volume_information_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Va, u32, Va, Va, Va, Va, u32)) -> Result<Reply, End> {
    get_volume_information(ctx, "GetVolumeInformationW", Chars::Wide, args)
}
