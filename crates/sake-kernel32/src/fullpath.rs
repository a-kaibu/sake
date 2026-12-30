//! 完全な名前 (kernel32 の `GetFullPathNameA`・`GetFullPathNameW`)。
//!
//! 名前を開かずに、文字だけで畳む (guest/fullname.golden・guest/fullpathw.golden)。
//! - 頭は、`\\サーバー\共有`、`\\?\`・`\\.\`、`X:\`、`\` (現在のドライブ)、`X:` (現在のドライブなら現在のディレクトリ、他は大文字にした
//!   ドライブの根)、他は現在のディレクトリ。`..` は頭より上へ行かない。
//! - 区切りは `\` と `/` で、`\` にして続きを一つにする。
//! - 終わりの部分は点と空白を全て落とし (空になれば区切りで終わる名前)、途中の部分は前が点でない終わりの点を一つだけ落とす。
//! - DOS のデバイスの名前 (終わりの点・空白・コロンを除いて比べる) は `\\.\` を付けただけの名前になる。道筋の中では `NUL` だけがデバイス。
//! - 使えない字 (`*`・`?`) も無いドライブもそのまま。成功は最後のエラーを変えず、空の名前は ERROR_INVALID_NAME で 0。
//!
//! A 版は、名前を UTF-16 にして同じに畳み、既定の ANSI コードページのバイトへ戻す。

use sake_kernel32_core::counts::Slot;
use sake::win::portable::WordOut;
use sake_num::{Absent, OrAbsent as _};
pub use sake_kernel32_core::files::fullpath::Full;
use sake_kernel32_core::files::fullpath::{MOST_UNITS, fold};
use sake::end::End;
use sake::guest::Va;
use sake::host::HostPath;
use sake::win::{Reply, abi, access_violation, state};
use sake::win::abi::Guest;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::DataLength;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::names::NamePage;
use crate::names::name_page;
use crate::path::{answer_units, current_units, terminated};
use sake::win::kernel32::path::{MAX_PATH_CHARS, PathError, decode};

/// 完全な名前の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetFullPathNameA", portable get_full_path_name_a),
    api!(Kernel32, "GetFullPathNameW", portable get_full_path_name_w),
];

/// UTF-16 の名前 `name` の、現在のディレクトリ `current` での完全な名前 ([`fold`])。
///
/// # 契約
/// - 拒む: [`fold`] の拒む名前は `None`
/// - 後: [`fold`] の答え @test(sake::guests fullname::the_default_host_matches_windows) @test(sake::guests fullpathw::the_default_host_matches_windows)
#[must_use]
pub fn full_units(name: &[u16], current: &HostPath) -> Option<Full<u16>> {
    fold(name, &current_units(current))
}

/// ANSI の名前 `name` の、現在のディレクトリ `current` での完全な名前。
///
/// # 契約
/// - 拒む: `decode`・[`answer_units`] の拒む名前。[`full_units`] の拒む名前は `None`
/// - 後: UTF-16 にした名前の [`full_units`] のバイトと、最後の部分の始まりのバイトの位置。日本語版 Windows 実機と同じ (guest/sjispath.ja-golden の full.*) @test(sake::guests japan::sjispath::the_japanese_host_matches_windows)
pub fn full_name(name: &[u8], page: NamePage, current: &HostPath) -> Result<Option<Full<u8>>, PathError> {
    let Some(Full { bytes: units, part, joined }) = full_units(&decode(name, page)?, current) else { return Ok(None) };
    let part = match part {
        Some(at) => Some(answer_units(units.get(..at).absent_default(Absent::PastEnd), page.answers())?.len()),
        None => None,
    };
    Ok(Some(Full { bytes: answer_units(&units, page.answers())?, part, joined }))
}

/// 名前を文字かバイトにできなかった `error` で `api` を止める理由。
#[must_use]
pub fn name_error(api: &'static str, error: PathError) -> End {
    match error {
        PathError::Unsupported(case) => unsupported(api, case),
        PathError::Guest(_) => state("名前を畳むだけの関数の、ゲストへ返すエラー"),
    }
}

/// 最後の部分の位置 `part` (単位の大きさ `width` の数) の、入れ物 `buffer` の中の番地。
fn part_address(buffer: u32, part: Option<usize>, width: u32) -> Result<u32, End> {
    let Some(part) = part else { return Ok(0) };
    u32::try_from(part).ok().and_then(|index| (Slot { table: buffer, index, width }).address()).ok_or(state("名前の部分の番地"))
}

/// # 契約
/// - 拒む: 名前が収まる大きさの NULL の入れ物と、既定の ANSI コードページで読めない名前なら `Unsupported`
/// - 後: 入れ物に収まれば完全な名前と終わりの 0 を書き、名前の部分の位置を `file_part` に書いて (区切りで終われば NULL)、名前の長さを返す。収まらなければ何も書かずに終わりの 0 を含めた長さを返す。どちらも最後のエラーは変えない。NULL と空と空白だけの名前は 0 と ERROR_INVALID_NAME、32766 バイトを超える名前は 0 と ERROR_INVALID_PARAMETER、畳む前の長さが 259 を超える名前は 0 と ERROR_FILENAME_EXCED_RANGE (32766 を超えれば ERROR_INVALID_NAME) @test(sake::guests fullname::the_default_host_matches_windows) @test(sake::guests japan::sjispath::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength, Va, WordOut)) -> Result<Reply, End>)]
fn get_full_path_name_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, size, buffer, file_part): (Va, DataLength, Va, WordOut)) -> Result<Reply, End> {
    const API: &str = "GetFullPathNameA";
    let at = ctx.at();
    if name.get() == 0 {
        return ctx.fail(WinError::INVALID_NAME, 0);
    }
    let text = match abi::read_c_string(ctx.process(), ctx.env(), name, MOST_UNITS.saturating_add(1)).or_raise(at)? {
        Ok(Some(text)) => text,
        Ok(None) => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        Err(reply) => return Ok(reply),
    };
    let Some(full) = full_name(&text, name_page(ctx), &ctx.dll().current_dir).map_err(|error| name_error(API, error))? else {
        return ctx.fail(WinError::INVALID_NAME, 0);
    };
    if full.joined > MAX_PATH_CHARS {
        return ctx.fail(WinError::FILENAME_EXCED_RANGE, 0);
    }
    let length = u32::try_from(full.bytes.len()).map_err(|_| state("完全な名前の長さ"))?;
    if length >= size.0 {
        return Ok(Reply::Return(length.saturating_add(1)));
    }
    if buffer.get() == 0 {
        return Err(unsupported(API, Kernel32Case::NullBuffer));
    }
    if let Err(reply) = abi::write_c_string(ctx.process(), ctx.env(), buffer, &full.bytes).or_raise(at)? {
        return Ok(reply);
    }
    if file_part.at().get() != 0
        && let Err(reply) = ctx.write_or_raise(file_part.at(), &file_part.encoded(part_address(buffer.get(), full.part, 1)?))?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(length))
}

/// # 契約
/// - 拒む: 32766 単位を超える名前なら `Unsupported`
/// - 後: NULL と [`full_units`] の拒む名前は 0 と ERROR_INVALID_NAME (何も書かない)。入れ物に収まれば完全な名前と終わりの 0 を書いて名前の長さを返す。収まらなければ (大きさが 0 でなければ終わりの 0 だけを書いて) 終わりの 0 を含めた長さを返す。`file_part` には最後の部分の番地 (無いか収まらなければ NULL)。最後のエラーは変えない @test(sake::guests fullpathw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, DataLength, Va, WordOut)) -> Result<Reply, End>)]
fn get_full_path_name_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, size, buffer, file_part): (Va, DataLength, Va, WordOut)) -> Result<Reply, End> {
    const API: &str = "GetFullPathNameW";
    let at = ctx.at();
    if name.get() == 0 {
        return ctx.fail(WinError::INVALID_NAME, 0);
    }
    let text = match abi::read_wide(ctx.process(), ctx.env(), name, MOST_UNITS.saturating_add(1)).or_fault()? {
        Ok(Some(text)) => text.into_units(),
        Ok(None) => return Err(unsupported(API, Kernel32Case::NameOverMaxPath)),
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let Some(full) = full_units(&text, &ctx.dll().current_dir) else {
        return ctx.fail(WinError::INVALID_NAME, 0);
    };
    let length = u32::try_from(full.bytes.len()).map_err(|_| state("完全な名前の長さ"))?;
    let fits = length < size.0;
    if size.0 != 0 {
        let shown = if fits { full.bytes.as_slice() } else { &[] };
        if let Err(reply) = ctx.write_or_raise(buffer, &terminated(shown))? {
            return Ok(reply);
        }
    }
    if file_part.at().get() != 0 {
        let part = if fits { part_address(buffer.get(), full.part, 2)? } else { 0 };
        if let Err(reply) = ctx.write_or_raise(file_part.at(), &file_part.encoded(part))? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(if fits { length } else { length.saturating_add(1) }))
}
