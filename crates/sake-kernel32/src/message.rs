//! システムのメッセージの文 (kernel32 の `FormatMessageA`・`FormatMessageW` の FORMAT_MESSAGE_FROM_SYSTEM)。
//!
//! 文は Windows 実機で測った表 ([`MESSAGES`]): 英語は英語版 Windows (guest/trialmisc.golden・guest/formatmsg.golden)、
//! 日本語は日本語版 Windows (808、ACP 932) で測った UTF-16 の文。言語の指定 0 と LANG_NEUTRAL/SUBLANG_DEFAULT は
//! 実行の設定の既定の ANSI コードページの言語 (932 なら日本語、1252 なら英語)。
//!
//! 測った規則 (guest/formatmsg.c):
//! - 文の終わりは CRLF。返す長さは終わりの 0 を数えない (A 版はバイト、W 版は UTF-16 の単位)。
//! - W 版は入れ物が長さ + 1 単位に足りなければ、入れ物の大きさ - 1 単位までを書いて 0 を置き、0 を返して
//!   ERROR_INSUFFICIENT_BUFFER。大きさ 0 なら何も書かない。
//! - A 版は、入れ物の大きさを W 版の文の単位の数と見て足りなければ (大きさ ≦ W 版の長さ) 何も書かない。足りれば
//!   バイトへ変え、バイトの長さ + 1 に足りなければ大きさ - 1 バイトまでを書いて 0 を置く (どちらも 0 を返して
//!   ERROR_INSUFFICIENT_BUFFER)。
//! - Win32 の番号を包んだ HRESULT (0x8007xxxx) は、包んだ番号の文 (guest/fmthresult.golden)。
//! - 成功は最後のエラーを変えない。無い番号は ERROR_MR_MID_NOT_FOUND で、入れ物を変えない。
//! - 差し込み (`%1` など) の無い文は、FORMAT_MESSAGE_IGNORE_INSERTS が無くても同じ答え (guest/fmtnoins.golden)。
//! - FORMAT_MESSAGE_MAX_WIDTH_MASK (0xFF) は終わりの CRLF を空白一つにする。
//! - FORMAT_MESSAGE_ALLOCATE_BUFFER は文と同じ長さの入れ物を LocalAlloc で作り、その指し先を書く (LocalFree で返せる)。
//! - 英語版 Windows に資源の無い言語 (日本語 0x411・韓国語 0x412・中国語 (簡体字) 0x804) を渡すと、プロセスで初めて引いた
//!   言語は ERROR_MUI_FILE_NOT_FOUND、二度目からは ERROR_MUI_FILE_NOT_LOADED で 0 (A 版・W 版を問わず、
//!   guest/formatlang.golden)。入れ物は変えない。

use sake_kernel32_core::message::inserts::Part;
use sake_kernel32_core::message::{Chosen, Found, Given, Laid, Language, Measured, Placed, Slot, Uncut, Width, ended, find, given_of, inserts, language_of, lay_narrow, lay_wide, request_of, slot, speaks};
use sake::win::args::{DataLength, Flags, Number};
use sake::win::cases::Kernel32Case;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::error::WinError;
use sake::win::kernel32::heap;
use sake::win::Reply;
use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use sake::win::{ctx::Ctx, portable::WordOut};
use sake::win::kernel32::Kernel32;

/// 渡した文と差し込む文字列の、読む単位の上限。
const GIVEN_LIMIT: usize = 65_536;

/// システムのメッセージの関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "FormatMessageA", format_message_a),
    api!(Kernel32, "FormatMessageW", portable format_message_w),
];

/// `FormatMessageA`。
///
/// # 契約
/// - 拒む: [`message`] と同じ
/// - 後: [`message`] (バイトの文。日本語は 932 のバイト) @test(sake::guests formatmsg::the_default_host_matches_windows) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(the_japanese_texts_match_japanese_windows) @test(sake::guests japan::formatmsg::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — [`message`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, Va, Number, Number, Va, DataLength, Va)) -> Result<Reply, End>)]
fn format_message_a(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, _source, id, language, buffer, size, _arguments): (Flags, Va, Number, Number, Va, DataLength, Va)) -> Result<Reply, End> {
    message(ctx, Width::Narrow, flags.0, id.0, language.0, WordOut::narrow(buffer), size.0)
}

/// `FormatMessageW`。
///
/// # 契約
/// - 拒む: [`message`] と同じ
/// - 後: [`message`] (UTF-16 の文) @test(sake::guests formatmsg::the_default_host_matches_windows) @test(the_japanese_texts_match_japanese_windows) @test(sake::guests japan::formatmsg::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — [`message`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Flags, Va, Number, Number, WordOut, DataLength, WordOut)) -> Result<Reply, End>)]
fn format_message_w(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, source, id, language, buffer, size, arguments): (Flags, Va, Number, Number, WordOut, DataLength, WordOut)) -> Result<Reply, End> {
    if let Some(given) = given_of(flags.0) {
        let text = inserted(ctx, given, source, arguments)?;
        return lay(ctx, Width::Wide, &text, given.allocate, buffer, size.0);
    }
    message(ctx, Width::Wide, flags.0, id.0, language.0, buffer, size.0)
}

/// 番地 `source` の文に引数を差し込んだ文 (W 版)。
///
/// # 契約
/// - 拒む: 読めないか [`GIVEN_LIMIT`] を超える文、測っていない書式、読めない引数なら `End`
/// - 後: 差し込んだ文。va_list は、使った一番大きい番号の次の引数へ進む @test(sake::guests fmtinsert::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 引数を読む途中か、va_list を進めるときに止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Given, Va, WordOut) -> Result<Vec<u16>, End>)]
fn inserted(ctx: &mut Ctx<'_, '_, Kernel32>, given: Given, source: Va, arguments: WordOut) -> Result<Vec<u16>, End> {
    const API: &str = "FormatMessageW";
    let long = unsupported(API, Kernel32Case::MessageTextUnmeasured);
    let unreadable = Kernel32Case::MessageTextUnreadable;
    let text = abi::read_wide(ctx.process(), ctx.env(), source, GIVEN_LIMIT).or_unsupported(API, unreadable)?.ok_or(long)?;
    if given.raw {
        return inserts::ignored(text.units()).ok_or(unsupported(API, Kernel32Case::MessageTextUnmeasured));
    }
    let parts = inserts::parts(text.units()).ok_or(unsupported(API, Kernel32Case::MessageTextUnmeasured))?;
    let wide = !arguments.is_narrow();
    let mut list = None;
    let mut taken = 0u32;
    let mut made = Vec::new();
    for part in parts {
        match part {
            Part::Unit(unit) => made.push(unit),
            Part::Insert { at, form } => {
                let list = match list {
                    Some(list) => list,
                    None if given.array => *list.insert(arguments.at().get()),
                    None => *list.insert(pointer(ctx, arguments.at(), wide)?),
                };
                taken = taken.max(at.saturating_add(1));
                let place = slot(Slot { list, count: at, wide }).ok_or(unsupported(API, unreadable))?;
                // 数は一語の下の 32 ビット。文字列の番地は語の全体で、4 GiB より上は読めない。
                let low: u32 = abi::read_value(ctx.process(), ctx.env(), Va::new(place)).or_unsupported(API, unreadable)?;
                if let Some(number) = inserts::written(form, low) {
                    made.extend(number.encode_utf16());
                } else {
                    let word = pointer(ctx, Va::new(place), wide)?;
                    let text = abi::read_wide(ctx.process(), ctx.env(), Va::new(word), GIVEN_LIMIT).or_unsupported(API, unreadable)?;
                    made.extend_from_slice(text.ok_or(unsupported(API, Kernel32Case::MessageTextUnmeasured))?.units());
                }
            }
        }
    }
    if let Some(list) = list.filter(|_| !given.array) {
        let after = slot(Slot { list, count: taken, wide }).ok_or(unsupported(API, unreadable))?;
        abi::write_bytes(ctx.process(), ctx.env(), arguments.at(), &arguments.encoded(after)).or_unsupported(API, unreadable)?;
    }
    Ok(made)
}

/// 番地 `at` の番地の幅の語が指す番地。
///
/// # 契約
/// - 拒む: 読めないか、4 GiB より上の番地なら `End` @test(sake::guests x64text::the_default_host_matches_windows)
/// - 後: 指す番地 @test(sake::guests x64text::the_default_host_matches_windows)
fn pointer(ctx: &mut Ctx<'_, '_, Kernel32>, at: Va, wide: bool) -> Result<u32, End> {
    const API: &str = "FormatMessageW";
    let unreadable = Kernel32Case::MessageTextUnreadable;
    if !wide {
        return abi::read_value(ctx.process(), ctx.env(), at).or_unsupported(API, unreadable);
    }
    let word: u64 = abi::read_value(ctx.process(), ctx.env(), at).or_unsupported(API, unreadable)?;
    u32::try_from(word).map_err(|_| unsupported(API, unreadable))
}

/// 文を要素にして、置く分を決める。
fn laid(width: Width, units: &[u16], code_page: CodePage, size: u32) -> Result<Laid, End> {
    let api = width.api();
    let over = unsupported(api, Kernel32Case::ConversionOver4GiB);
    let placed = match width {
        Width::Wide => lay_wide(units, size),
        Width::Narrow => {
            let bytes = crate::path::encode_units(units, code_page).map_err(|_| unsupported(api, Kernel32Case::CharNotIn932))?;
            let wide = u32::try_from(units.len()).map_err(|_| over.clone())?;
            lay_narrow(bytes, Measured { len: wide, size })
        }
    };
    placed.map_err(|refused| match refused {
        Uncut::TooLong => over,
        Uncut::InsideChar => unsupported(api, Kernel32Case::MessageCutInsideChar),
    })
}

/// 二つの版の共通。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Width, u32, u32, u32, WordOut, u32) -> Result<Reply, End>)]
fn message(ctx: &mut Ctx<'_, '_, Kernel32>, width: Width, flags: u32, id: u32, language: u32, buffer: WordOut, size: u32) -> Result<Reply, End> {
    let api = width.api();
    let code_page = ctx.core().code_page;
    let request = request_of(flags).ok_or(unsupported(api, Kernel32Case::MessageFlagsUnmeasured))?;
    let requested = language;
    if requested == 0 && ctx.core().thread_locale(ctx.thread()).is_some_and(|locale| !speaks(locale.lcid, code_page)) {
        return Err(unsupported(api, Kernel32Case::ThreadLocaleMessage));
    }
    let language = match language_of(requested, code_page).ok_or(unsupported(api, Kernel32Case::MessageLanguageUnmeasured))? {
        Chosen::Text(language) => language,
        // 資源の無い言語は、文を測った番号でだけ測った。
        Chosen::Missing => {
            return match find(id, Language::English) {
                Found::Text(_) => {
                    let first = ctx.dll_mut().missing_languages.insert(requested);
                    ctx.fail(if first { WinError::MUI_FILE_NOT_FOUND } else { WinError::MUI_FILE_NOT_LOADED }, 0)
                }
                Found::Absent | Found::Unmeasured => Err(unsupported(api, Kernel32Case::MessageLanguageUnmeasured)),
            };
        }
    };
    let text = match find(id, language) {
        Found::Text(text) => ended(text, request.ending),
        Found::Absent => return ctx.fail(WinError::MR_MID_NOT_FOUND, 0),
        Found::Unmeasured => return Err(unsupported(api, Kernel32Case::MessageIdUnmeasured)),
    };
    lay(ctx, width, &text, request.allocate, buffer, size)
}

/// 文 `text` をゲストの頼んだ所へ置く。
///
/// # 契約
/// - 拒む: [`laid`] の拒む文か、入れ物へ書けなければ `End`
/// - 後: `allocate` なら文と 0 を入れた LocalAlloc のブロック (大きさ `size` 要素より小さくしない) の指し先を `buffer` へ書いて長さ (空の文は NULL を書いて ERROR_NO_WORK_DONE で 0、取れなければ ERROR_NOT_ENOUGH_MEMORY で 0)。他は [`Placed`] の通りに置いて、全てなら長さ (最後のエラーは変えないが、空の文は ERROR_NO_WORK_DONE)、他は ERROR_INSUFFICIENT_BUFFER で 0 @test(sake::guests formatmsg::the_default_host_matches_windows) @test(sake::guests fmtinsert::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ブロックを取った後か入れ物の途中で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Width, &[u16], bool, WordOut, u32) -> Result<Reply, End>)]
fn lay(ctx: &mut Ctx<'_, '_, Kernel32>, width: Width, text: &[u16], allocate: bool, out: WordOut, size: u32) -> Result<Reply, End> {
    let api = width.api();
    let code_page = ctx.core().code_page;
    let buffer = out.at();
    if allocate {
        let Laid { mut bytes, len, .. } = laid(width, text, code_page, u32::MAX)?;
        if len == 0 {
            return if abi::write_bytes(ctx.process(), ctx.env(), buffer, &out.encoded(0)).or_fault()?.is_err() { Err(unsupported(api, Kernel32Case::MessageBufferUnwritable)) } else { ctx.fail(WinError::NO_WORK_DONE, 0) };
        }
        bytes.extend_from_slice(width.nul());
        let wanted = width.block(Measured { len, size }).ok_or(unsupported(api, Kernel32Case::ConversionOver4GiB))?;
        let Some(block) = heap::alloc_bytes(ctx, wanted, false)? else {
            return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0);
        };
        if abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), &bytes).or_fault()?.is_err() || abi::write_bytes(ctx.process(), ctx.env(), buffer, &out.encoded(block)).or_fault()?.is_err() {
            return Err(unsupported(api, Kernel32Case::MessageBufferUnwritable));
        }
        return Ok(Reply::Return(len));
    }
    let Laid { mut bytes, len, placed } = laid(width, text, code_page, size)?;
    if placed == Placed::Nothing {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    bytes.extend_from_slice(width.nul());
    if abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_fault()?.is_err() {
        return Err(unsupported(api, Kernel32Case::MessageBufferUnwritable));
    }
    match placed {
        Placed::All if len == 0 => ctx.fail(WinError::NO_WORK_DONE, 0),
        Placed::All => Ok(Reply::Return(len)),
        Placed::Cut(_) | Placed::Nothing => ctx.fail(WinError::INSUFFICIENT_BUFFER, 0),
    }
}

