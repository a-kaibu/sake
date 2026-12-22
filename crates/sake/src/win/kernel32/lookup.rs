//! 在るファイルを名前で探す (kernel32 の `SearchPathA`・`SearchPathW`・`NeedCurrentDirectoryForExePathA`・`NeedCurrentDirectoryForExePathW`)。
//! winmm の mmioOpen も使う。
//!
//! Windows 実機 (guest/searchpath.golden の search、guest/mmioname.golden の search.*) で測った:
//! - 所を書いていない名前は、中にディレクトリを含んでも、渡した所を順に (`;` で分ける) 探す。所を渡さなければ実行ファイルの
//!   ディレクトリから順に。ドライブの根か区切りで始まる名前と、始めの部分が `.`・`..` で後に区切りの続く名前は、現在のディレクトリからだけ。
//!   `C:ab` のようにドライブだけを書いた名前は見つからない。
//! - 所の並びの中の空の所は現在のディレクトリ。並びが空ならどこも探さない。使えない名前と DOS のデバイスの名前の所は飛ばす。DOS のデバイスの名前は見つからない。
//! - 拡張子は、名前の最後の部分に点が無いときだけ足す。名前の終わりの点と空白は捨て、所の終わりは点一つだけを捨てる (空白で終わる所には何も無い)。
//! - 見つけた名前は、探した所と書いた名前の綴りのまま繋ぐ (記憶域の綴りに直さない)。
//! - W 版は、見つからないか入れ物が足りなければ名前の部分の番地を NULL にする。足りない入れ物には空の名前を書き、既定の並びを
//!   探して見つからないときも書く。A 版はどちらの出力にも触らない。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::host::HostPath;
use crate::run::CodePage;
use crate::text::Wide;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::Kernel32;
use super::child::standard_dirs;
use super::folders::{Chars, is_system_dll, read_text};
use super::look::kind_of;
use super::path::{BACKSLASH, COLON, DOT, Ending, PathError, SPACE, current_units, decode, encode_units, ending_of, resolve_wide, separator, terminated};

/// 名前を探す関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "NeedCurrentDirectoryForExePathA", need_current_directory_a),
    api!(Kernel32, "NeedCurrentDirectoryForExePathW", need_current_directory_w),
    api!(Kernel32, "SearchPathA", search_path_a),
    api!(Kernel32, "SearchPathW", search_path_w),
];

/// 読む文字列の長さの上限 (Windows の UNICODE_STRING に収まる単位の数)。
const MAX_TEXT: usize = 0x7FFF;
/// 所の並びの区切り。
const SEMICOLON: u16 = 0x3B;

/// 名前 `name` が、探すディレクトリの並びを使わずに所を決めているか。
///
/// # 契約
/// - 後: `:` の次が区切りの名前か、区切りで始まるか、始めの部分が `.` か `..` で後に区切りが続けば真 @test(placed_names_are_not_searched) @kani(searched_name_shapes)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn placed(name: &[u16]) -> bool {
    let cut = |at: usize| name.get(at).is_some_and(|unit| separator(*unit));
    let dots = name.iter().take_while(|unit| **unit == DOT).count();
    (name.get(1) == Some(&COLON) && cut(2)) || (dots <= 2 && cut(dots))
}

/// 名前 `name` に空白の他の文字が無いか。
///
/// # 契約
/// - 後: 空か、全ての単位が空白なら真 @test(blank_names_are_refused) @kani(searched_name_shapes)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn blank(name: &[u16]) -> bool {
    name.iter().all(|unit| *unit == SPACE)
}

/// 名前 `name` の最後の部分に点が無いか (拡張子を足すか)。
///
/// # 契約
/// - 後: 最後の区切りの後ろに `.` が無ければ真 @test(extensions_join_undotted_names) @kani(searched_name_shapes)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn undotted(name: &[u16]) -> bool {
    !name.rsplit(|unit| separator(*unit)).next().unwrap_or_default().contains(&DOT)
}

/// 道筋 `name` から、最後の部分の終わりに続く点と空白を除いたもの (完全な名前にするときに Windows が捨てる)。
///
/// # 契約
/// - 後: 終わりの空白を除き、最後の部分が `.` か `..` ならそれまで、他は終わりの点と空白を全て除いたもの (点だけの部分は消え、区切りか空で終わる) @test(extensions_join_undotted_names) @kani(searched_name_shapes)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u16]) -> &[u16])]
fn trimmed(name: &[u16]) -> &[u16] {
    let mut rest = name;
    while let Some((&SPACE, shorter)) = rest.split_last() {
        rest = shorter;
    }
    if dots_only(rest) {
        return rest;
    }
    while let Some((&(SPACE | DOT), shorter)) = rest.split_last() {
        rest = shorter;
    }
    rest
}

/// 道筋 `name` の最後の部分が `.` か `..` か。
///
/// # 契約
/// - 後: 最後の区切りの後ろが `.` か `..` なら真 @test(extensions_join_undotted_names) @kani(searched_name_shapes)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u16]) -> bool)]
fn dots_only(name: &[u16]) -> bool {
    let last = name.rsplit(|unit| separator(*unit)).next().unwrap_or_default();
    last == [DOT] || last == [DOT, DOT]
}

/// 探す所 `place` の、終わりの点を一つ捨てた道筋 (後に区切りと名前が続くので、途中の部分として読む)。
///
/// # 契約
/// - 拒む: 最後の部分が空白で終わるか、点を一つ捨てても点か空白で終われば `None` (その名前のディレクトリは無い)
/// - 後: 最後の部分が `.` か `..` か、点で終わらなければそのまま、他は終わりの点を一つ除いたもの @test(listed_places_lose_one_dot) @test(sake::guests searchpath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u16]) -> Option<&[u16]>)]
fn place_dir(place: &[u16]) -> Option<&[u16]> {
    if dots_only(place) {
        return Some(place);
    }
    let kept = place.strip_suffix(&[DOT]).unwrap_or(place);
    (!matches!(kept.last(), Some(&(DOT | SPACE)))).then_some(kept)
}

/// 所の並び `places` を探すディレクトリにする。
///
/// # 契約
/// - 拒む: [`resolve_wide`] の扱わない所なら `api` の `Unsupported`
/// - 後: 並びが空なら空。他は `;` で分けた各々の所 (空の所は現在のディレクトリ、使えない名前と [`place_dir`] の断るものは飛ばす) @test(sake::guests searchpath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (道筋を作るだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, &[u16]) -> Result<Vec<HostPath>, End>)]
fn listed_dirs(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, places: &[u16]) -> Result<Vec<HostPath>, End> {
    let mut dirs = Vec::new();
    if places.is_empty() {
        return Ok(dirs);
    }
    let current = &ctx.dll().current_dir;
    for place in places.split(|unit| *unit == SEMICOLON) {
        if place.is_empty() {
            dirs.push(current.clone());
            continue;
        }
        let Some(place) = place_dir(place) else {
            continue;
        };
        match resolve_wide(&Wide::new(place.to_vec()), current) {
            Ok(dir) => dirs.push(dir),
            Err(PathError::Guest(_) | PathError::Unsupported(Kernel32Case::DriveOtherThanC | Kernel32Case::DosDeviceName)) => {}
            Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
        }
    }
    Ok(dirs)
}

/// 見つけた完全な名前。
struct Located {
    /// `C:\` からの名前の単位。
    text: Vec<u16>,
    /// 最後の部分の始まり。名前が区切りで終われば名前の先頭。
    part: usize,
}

/// 関数 `api` のために、空でない名前 `name` に拡張子 `extension` を足すか決めて、所 `places` (無ければ既定の並び) から探す。
///
/// # 契約
/// - 拒む: 扱わない名前か、記憶域の失敗なら `End`
/// - 後: 初めに在ったファイルかディレクトリの完全な名前。使えない名前と、どこにも無い名前は `None` @test(sake::guests searchpath::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 探す途中で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (道筋を作るだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Option<&[u16]>, &[u16], &[u16]) -> Result<Option<Located>, End>)]
fn locate(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, places: Option<&[u16]>, name: &[u16], extension: &[u16]) -> Result<Option<Located>, End> {
    let mut wanted = name.to_vec();
    if undotted(name) {
        wanted.extend_from_slice(extension);
    }
    wanted.truncate(trimmed(&wanted).len());
    let dirs = if wanted.get(1) == Some(&COLON) && !wanted.get(2).is_some_and(|unit| separator(*unit)) {
        Vec::new()
    } else if placed(&wanted) {
        vec![ctx.dll().current_dir.clone()]
    } else {
        match places {
            Some(places) => listed_dirs(ctx, api, places)?,
            None => standard_dirs(ctx, api)?,
        }
    };
    // 点だけの部分 (`...`) は消えて、所そのものを区切りで終わる名前で探すことになる。
    let ending = if wanted.is_empty() {
        wanted.push(DOT);
        Ending::Separator
    } else {
        ending_of(&wanted)
    };
    let wanted = Wide::new(wanted);
    for dir in dirs {
        let path = match resolve_wide(&wanted, &dir) {
            Ok(path) => path,
            Err(PathError::Guest(_) | PathError::Unsupported(Kernel32Case::DriveOtherThanC | Kernel32Case::DosDeviceName)) => return Ok(None),
            Err(PathError::Unsupported(case)) => return Err(unsupported(api, case)),
        };
        if kind_of(ctx, &path, ending)?.is_err() && !(ending == Ending::Name && is_system_dll(&path)) {
            continue;
        }
        let mut text = current_units(&path);
        if ending == Ending::Separator && !path.parts().is_empty() {
            text.push(BACKSLASH);
        }
        let start = text.iter().rposition(|unit| *unit == BACKSLASH).map_or(0, |at| at.saturating_add(1));
        let part = if start < text.len() { start } else { 0 };
        return Ok(Some(Located { text, part }));
    }
    Ok(None)
}

/// 関数 `api` のために、名前 `name` (既定の ANSI のバイト) のファイルかディレクトリを、既定の並びから探す。
///
/// # 契約
/// - 拒む: 扱わない名前か、記憶域の失敗なら `End`
/// - 後: 初めに在ったものの、ドライブからの完全な名前 (ANSI のバイト)。空の名前は ERROR_INVALID_PARAMETER、どこにも無ければ ERROR_FILE_NOT_FOUND @test(sake::guests mmioname::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 探す途中で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (道筋を作るだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &[u8]) -> Result<Result<Vec<u8>, WinError>, End>)]
pub(in crate::win) fn find(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &[u8]) -> Result<Result<Vec<u8>, WinError>, End> {
    if name.is_empty() {
        return Ok(Err(WinError::INVALID_PARAMETER));
    }
    let code_page = ctx.core().code_page;
    let refused = |error: PathError| match error {
        PathError::Guest(_) => unsupported(api, Kernel32Case::InvalidName),
        PathError::Unsupported(case) => unsupported(api, case),
    };
    let units = decode(name, code_page).map_err(refused)?;
    match locate(ctx, api, None, &units, &[])? {
        Some(found) => Ok(Ok(encode_units(&found.text, code_page).map_err(refused)?)),
        None => Ok(Err(WinError::FILE_NOT_FOUND)),
    }
}

/// 関数 `api` の文字列の引数 `text` を UTF-16 の単位にして読む。
///
/// # 契約
/// - 拒む: [`MAX_TEXT`] を超える長さか、[`decode`] の扱わない文字なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 単位の並び (A 版は `code_page` から)。NULL は `None`。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, CodePage, u32) -> Result<Result<Option<Vec<u16>>, Reply>, End>)]
pub(super) fn read_units(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, code_page: CodePage, text: u32) -> Result<Result<Option<Vec<u16>>, Reply>, End> {
    if text == 0 {
        return Ok(Ok(None));
    }
    let at = ctx.at();
    match chars {
        Chars::Wide => match abi::read_wide(ctx.process(), ctx.env(), Va::new(text), MAX_TEXT).or_raise(at)? {
            Ok(units) => Ok(Ok(Some(units.ok_or_else(|| unsupported(api, Kernel32Case::TextTooLong))?.units().to_vec()))),
            Err(reply) => Ok(Err(reply)),
        },
        Chars::Ansi => match read_name_bytes(ctx, api, text)? {
            Ok(bytes) => match decode(&bytes, code_page) {
                Ok(units) => Ok(Ok(Some(units))),
                Err(PathError::Guest(_)) => Err(unsupported(api, Kernel32Case::InvalidName)),
                Err(PathError::Unsupported(case)) => Err(unsupported(api, case)),
            },
            Err(reply) => Ok(Err(reply)),
        },
    }
}

/// 関数 `api` の ANSI の文字列の引数 `text` (NULL でない) のバイト。
///
/// # 契約
/// - 拒む: [`MAX_TEXT`] を超える長さなら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 終わりの 0 の前のバイトの並び。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
pub(super) fn read_name_bytes(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, text: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    let at = ctx.at();
    abi::read_name(ctx.process(), ctx.env(), Va::new(text), MAX_TEXT, unsupported(api, Kernel32Case::TextTooLong)).or_raise(at)
}

/// SearchPathA・SearchPathW の引数。
struct Search {
    /// 所の並び。NULL なら既定の並び。
    places: u32,
    /// 名前。
    name: u32,
    /// 拡張子。NULL なら足さない。
    extension: u32,
    /// 入れ物の大きさ (文字の形の単位)。
    size: u32,
    /// 入れ物。
    buffer: u32,
    /// 名前の部分の番地を書く所。NULL なら書かない。
    part: u32,
}

/// SearchPathA・SearchPathW の手順。
///
/// # 契約
/// - 拒む: [`read_units`] と [`locate`] の拒むもの、答えの文字がコードページに無ければ `Unsupported`
/// - 後: 名前が NULL か、空か、空白だけなら 0 と ERROR_INVALID_PARAMETER、見つからなければ 0 と ERROR_FILE_NOT_FOUND。見つかれば、入れ物に収まるなら名前と終わりの 0 を書いて名前の部分の番地を `part` に書き長さを返し、収まらなければ終わりの 0 を含めた長さを返す (最後のエラーは変えない)。W 版の失敗と不足は `part` を NULL にし、不足 (大きさ 0 を除く) と既定の並びを探した失敗は空の名前を書く @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, Search) -> Result<Reply, End>)]
fn search_path(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, search: Search) -> Result<Reply, End> {
    let wide = chars == Chars::Wide;
    if wide && search.part != 0 && let Err(reply) = ctx.write_or_raise(Va::new(search.part), &[0; 4])? {
        return Ok(reply);
    }
    let code_page = ctx.core().code_page;
    let name = match read_units(ctx, api, chars, code_page, search.name)? {
        Ok(Some(name)) if !blank(&name) => name,
        Ok(Some(_) | None) => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        Err(reply) => return Ok(reply),
    };
    let places = match read_units(ctx, api, chars, code_page, search.places)? {
        Ok(places) => places,
        Err(reply) => return Ok(reply),
    };
    let extension = match read_units(ctx, api, chars, code_page, search.extension)? {
        Ok(extension) => extension.unwrap_or_default(),
        Err(reply) => return Ok(reply),
    };
    let buffer = Va::new(search.buffer);
    let Some(found) = locate(ctx, api, places.as_deref(), &name, &extension)? else {
        if wide && places.is_none() && name.get(1) != Some(&COLON) && !placed(&name) && search.size != 0 && let Err(reply) = ctx.write_or_raise(buffer, &[0; 2])? {
            return Ok(reply);
        }
        return ctx.fail(WinError::FILE_NOT_FOUND, 0);
    };
    let Written { bytes, units: needed, part } = written(ctx, api, chars, &found)?;
    if needed > search.size {
        if wide && search.size != 0 && let Err(reply) = ctx.write_or_raise(buffer, &[0; 2])? {
            return Ok(reply);
        }
        return Ok(Reply::Return(needed));
    }
    if let Err(reply) = ctx.write_or_raise(buffer, &bytes)? {
        return Ok(reply);
    }
    if search.part != 0 {
        let at = search.buffer.wrapping_add(part);
        if let Err(reply) = ctx.write_or_raise(Va::new(search.part), &at.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(needed.saturating_sub(1)))
}

/// 見つけた名前の、入れ物に書く形。
struct Written {
    /// 名前と終わりの 0 のバイト。
    bytes: Vec<u8>,
    /// 終わりの 0 を含む長さ (文字の形の単位)。
    units: u32,
    /// 名前の部分の始まり (入れ物の先頭からのバイト)。
    part: u32,
}

/// 見つけた名前 `found` を `chars` の文字の形で書く形。
///
/// # 契約
/// - 拒む: 答えの文字がコードページに無ければ `api` の `Unsupported`
/// - 後: 名前と終わりの 0 のバイト、その長さ、名前の部分の始まり @test(sake::guests searchpath::the_default_host_matches_windows)
fn written(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, found: &Located) -> Result<Written, End> {
    let counted = |count: usize| u32::try_from(count).map_err(|_| unsupported(api, Kernel32Case::TextTooLong));
    let head = found.text.get(..found.part).unwrap_or_default();
    match chars {
        Chars::Wide => Ok(Written {
            bytes: terminated(&found.text),
            units: counted(found.text.len().saturating_add(1))?,
            part: counted(head.len().saturating_mul(2))?,
        }),
        Chars::Ansi => {
            let bytes = ansi(ctx, api, &found.text)?;
            Ok(Written {
                units: counted(bytes.len())?,
                bytes,
                part: counted(ansi(ctx, api, head)?.len().saturating_sub(1))?,
            })
        }
    }
}

/// 単位 `text` を既定の ANSI のコードページのバイトと終わりの 0 にする。
///
/// # 契約
/// - 拒む: コードページに無い文字なら `api` の `Unsupported`
/// - 後: [`encode_units`] のバイトと終わりの 0 @test(sake::guests searchpath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, &str, &[u16]) -> Result<Vec<u8>, End>)]
pub(super) fn ansi(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, text: &[u16]) -> Result<Vec<u8>, End> {
    match encode_units(text, ctx.core().code_page) {
        Ok(mut bytes) => {
            bytes.push(0);
            Ok(bytes)
        }
        Err(PathError::Guest(_)) => Err(unsupported(api, Kernel32Case::InvalidName)),
        Err(PathError::Unsupported(case)) => Err(unsupported(api, case)),
    }
}

/// `SearchPathA(所の並び, 名前, 拡張子, 大きさ, 入れ物, 名前の部分の番地)`。
///
/// # 契約
/// - 拒む: [`search_path`] の拒むもの
/// - 後: [`search_path`] の答え @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn search_path_a(ctx: &mut Ctx<'_, '_, Kernel32>, (places, name, extension, size, buffer, part): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    search_path(ctx, "SearchPathA", Chars::Ansi, Search { places, name, extension, size, buffer, part })
}

/// `SearchPathW(所の並び, 名前, 拡張子, 大きさ, 入れ物, 名前の部分の番地)`。
///
/// # 契約
/// - 拒む: [`search_path`] の拒むもの
/// - 後: [`search_path`] の答え @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn search_path_w(ctx: &mut Ctx<'_, '_, Kernel32>, (places, name, extension, size, buffer, part): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    search_path(ctx, "SearchPathW", Chars::Wide, Search { places, name, extension, size, buffer, part })
}

/// 実行ファイルの名前 `name` を探すのに現在のディレクトリを使うかの答え。
///
/// # 契約
/// - 拒む: 環境変数 `NoDefaultCurrentDirectoryInExePath` があるとき、[`read_text`] の拒むもの
/// - 後: その環境変数が無ければ TRUE、あれば名前が `\` を含むか。最後のエラーは変えない @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, u32) -> Result<Reply, End>)]
fn need_current_directory(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, name: u32) -> Result<Reply, End> {
    let name = match read_text(ctx, api, name, chars)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let always = ctx.dll().environment.value(b"NoDefaultCurrentDirectoryInExePath").is_none();
    Ok(Reply::Return(u32::from(always || name.units().contains(&BACKSLASH))))
}

/// `NeedCurrentDirectoryForExePathA(名前)`。
///
/// # 契約
/// - 拒む: [`need_current_directory`] の拒むもの
/// - 後: [`need_current_directory`] の答え @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn need_current_directory_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    need_current_directory(ctx, "NeedCurrentDirectoryForExePathA", Chars::Ansi, name)
}

/// `NeedCurrentDirectoryForExePathW(名前)`。
///
/// # 契約
/// - 拒む: [`need_current_directory`] の拒むもの
/// - 後: [`need_current_directory`] の答え @test(sake::guests searchpath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn need_current_directory_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (u32,)) -> Result<Reply, End> {
    need_current_directory(ctx, "NeedCurrentDirectoryForExePathW", Chars::Wide, name)
}

#[cfg(test)]
mod tests {
    use super::{blank, place_dir, placed, trimmed, undotted};

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn placed_names_are_not_searched() {
        for name in ["C:\\a", "c:/", "\\a", "/a", ".\\a", "..\\a", "../a"] {
            assert!(placed(&units(name)), "{name:?}");
        }
        for name in ["a", "a\\b", ".a", "..a\\b", "", ".", "..", "...\\a", "c:a"] {
            assert!(!placed(&units(name)), "{name:?}");
        }
    }

    #[test]
    fn blank_names_are_refused() {
        for (name, empty) in [("", true), (" ", true), ("   ", true), (" a", false), (".", false), ("\t", false)] {
            assert_eq!(blank(&units(name)), empty, "{name:?}");
        }
    }

    #[test]
    fn listed_places_lose_one_dot() {
        for (place, kept) in [("a", Some("a")), ("a.", Some("a")), ("a..", None), ("a ", None), ("a .", None), (". ", None), (".", Some(".")), ("a\\..", Some("a\\..")), ("a\\", Some("a\\"))] {
            assert_eq!(place_dir(&units(place)).map(<[u16]>::to_vec), kept.map(units), "{place:?}");
        }
    }

    #[test]
    fn extensions_join_undotted_names() {
        for (name, plain) in [("ab", true), ("ab.", false), ("a.b\\c", true), ("a.b/c", true), ("c\\a.b", false), ("", true)] {
            assert_eq!(undotted(&units(name)), plain, "{name:?}");
        }
        assert_eq!(trimmed(&units(" a b  ")), units(" a b"));
        for (name, kept) in [("  ", ""), ("a. .", "a"), (".", "."), (". ", "."), ("a\\..", "a\\.."), ("a\\...", "a\\"), ("...", ""), (". .", ""), ("a\\", "a\\")] {
            assert_eq!(trimmed(&units(name)), units(kept), "{name:?}");
        }
    }
}
