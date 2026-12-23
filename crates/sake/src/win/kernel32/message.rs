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
//! - 成功は最後のエラーを変えない。無い番号は ERROR_MR_MID_NOT_FOUND で、入れ物を変えない。
//! - 差し込み (`%1` など) の無い文は、FORMAT_MESSAGE_IGNORE_INSERTS が無くても同じ答え (guest/fmtnoins.golden)。
//! - FORMAT_MESSAGE_MAX_WIDTH_MASK (0xFF) は終わりの CRLF を空白一つにする。
//! - FORMAT_MESSAGE_ALLOCATE_BUFFER は文と同じ長さの入れ物を LocalAlloc で作り、その指し先を書く (LocalFree で返せる)。
//! - 英語版 Windows に資源の無い言語 (日本語 0x411・韓国語 0x412・中国語 (簡体字) 0x804) を渡すと、プロセスで初めて引いた
//!   言語は ERROR_MUI_FILE_NOT_FOUND、二度目からは ERROR_MUI_FILE_NOT_LOADED で 0 (A 版・W 版を問わず、
//!   guest/formatlang.golden)。入れ物は変えない。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::codepage::cp932;
use crate::win::kernel32::{heap, path};
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::run::CodePage;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use std::collections::BTreeSet;

mod inserts;

use self::inserts::Part;

/// 渡した文と差し込む文字列の、読む単位の上限。
const GIVEN_LIMIT: usize = 65_536;

/// システムのメッセージの関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "FormatMessageA", format_message_a),
    api!(Kernel32, "FormatMessageW", format_message_w),
];

/// FORMAT_MESSAGE_FROM_SYSTEM。
const FROM_SYSTEM: u32 = 0x1000;
/// FORMAT_MESSAGE_FROM_STRING。
const FROM_STRING: u32 = 0x0400;
/// FORMAT_MESSAGE_IGNORE_INSERTS。
const IGNORE_INSERTS: u32 = 0x0200;
/// FORMAT_MESSAGE_ARGUMENT_ARRAY (差し込みを読まないので文は変わらない)。
const ARGUMENT_ARRAY: u32 = 0x2000;
/// FORMAT_MESSAGE_ALLOCATE_BUFFER。
const ALLOCATE_BUFFER: u32 = 0x0100;
/// FORMAT_MESSAGE_MAX_WIDTH_MASK。
const WIDTH_MASK: u32 = 0x00FF;
/// 行の幅を決めない (改行を空白にする) 幅の値。
const NO_BREAKS: u32 = 0x00FF;

/// LANG_NEUTRAL/SUBLANG_DEFAULT。
const NEUTRAL_DEFAULT: u32 = 0x0400;
/// 英語 (米国)。
const EN_US: u32 = 0x0409;
/// 日本語 (日本)。
const JA_JP: u32 = 0x0411;

/// 韓国語 (韓国)。英語版 Windows (1252 の設定) で資源が無いと測った (guest/formatlang.golden)。
const KO_KR: u32 = 0x0412;
/// 中国語 (簡体字、中国)。英語版 Windows で資源が無いと測った。
const ZH_CN: u32 = 0x0804;

/// FormatMessage が一度引いた、資源の無い言語。
pub(in crate::win) type MissingLanguages = BTreeSet<u32>;

/// Windows 実機で、システムのメッセージに無いと測った番号 (guest/formatmsg.golden の unknown、guest/msgunassigned.golden)。
const ABSENT: [u32; 2] = [0xFFFF, 0x4C78_3AFB];

/// 表の一つの文 (終わりの CRLF を含めない)。
struct Message {
    /// エラーコード。
    id: u32,
    /// 英語版 Windows の文。
    english: &'static str,
    /// 日本語版 Windows の文。
    japanese: &'static str,
}

/// Windows 実機で測った文。
static MESSAGES: [Message; 17] = [
    Message { id: 0, english: "The operation completed successfully.", japanese: "この操作を正しく終了しました。" },
    Message { id: 2, english: "The system cannot find the file specified.", japanese: "指定されたファイルが見つかりません。" },
    Message { id: 3, english: "The system cannot find the path specified.", japanese: "指定されたパスが見つかりません。" },
    Message { id: 4, english: "The system cannot open the file.", japanese: "ファイルを開くことができません。" },
    Message { id: 5, english: "Access is denied.", japanese: "アクセスが拒否されました。" },
    Message { id: 6, english: "The handle is invalid.", japanese: "ハンドルが無効です。" },
    Message { id: 8, english: "Not enough memory resources are available to process this command.", japanese: "このコマンドを処理するにはメモリ リソースが足りません。" },
    Message { id: 32, english: "The process cannot access the file because it is being used by another process.", japanese: "プロセスはファイルにアクセスできません。別のプロセスが使用中です。" },
    Message { id: 80, english: "The file exists.", japanese: "ファイルがあります。" },
    Message { id: 87, english: "The parameter is incorrect.", japanese: "パラメーターが間違っています。" },
    Message { id: 112, english: "There is not enough space on the disk.", japanese: "ディスクに十分な空き領域がありません。" },
    Message { id: 122, english: "The data area passed to a system call is too small.", japanese: "システム コールに渡されるデータ領域が小さすぎます。" },
    Message { id: 126, english: "The specified module could not be found.", japanese: "指定されたモジュールが見つかりません。" },
    Message { id: 127, english: "The specified procedure could not be found.", japanese: "指定されたプロシージャが見つかりません。" },
    Message { id: 183, english: "Cannot create a file when that file already exists.", japanese: "既に存在するファイルを作成することはできません。" },
    Message { id: 998, english: "Invalid access to memory location.", japanese: "メモリ ロケーションへのアクセスが無効です。" },
    Message { id: 1400, english: "Invalid window handle.", japanese: "ウィンドウ ハンドルが無効です。" },
];

/// 差し込み (`%`) の無い文か。
///
/// # 契約
/// - 後: どの文も `%` を含まない (含めばコンパイルの誤り)
///
/// 篩型で絞らない: 文の並びはどれでも (読むだけ)
#[flux_rs::spec(fn(&[Message]) -> bool)]
const fn without_inserts(messages: &[Message]) -> bool {
    let mut rest = messages;
    while let Some((message, tail)) = rest.split_first() {
        if has_percent(message.english.as_bytes()) || has_percent(message.japanese.as_bytes()) {
            return false;
        }
        rest = tail;
    }
    true
}

/// `%` のバイトを含むか (UTF-8 の続きのバイトは `%` と重ならない)。
///
/// # 契約
/// - 後: どれかのバイトが `%` か
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> bool)]
const fn has_percent(text: &[u8]) -> bool {
    let mut rest = text;
    while let Some((byte, tail)) = rest.split_first() {
        if *byte == b'%' {
            return true;
        }
        rest = tail;
    }
    false
}

// 差し込みの無い文だけなので、IGNORE_INSERTS の有無で文は変わらない (guest/fmtnoins.golden の same)。
const _: () = assert!(without_inserts(&MESSAGES));

/// 文の言語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Language {
    English,
    Japanese,
}

/// 文の終わり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ending {
    /// CRLF (幅の指定 0)。
    Line,
    /// 空白一つ (幅の指定 0xFF)。
    Space,
}

/// 旗から読んだ頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Request {
    /// 入れ物を作る (FORMAT_MESSAGE_ALLOCATE_BUFFER)。
    allocate: bool,
    /// 文の終わり。
    ending: Ending,
}

/// 旗の頼み。
///
/// # 契約
/// - 拒む: FROM_SYSTEM の無い旗、IGNORE_INSERTS の無い ARGUMENT_ARRAY、IGNORE_INSERTS・ARGUMENT_ARRAY・ALLOCATE_BUFFER・幅の他の旗、幅が 0 と 0xFF の他なら `None` (Windows で測っていない)
/// - 後: ALLOCATE_BUFFER の有無と、幅 0 なら CRLF、0xFF なら空白の終わり @kani(message_request_rules)
///
/// 篩型で絞らない: 旗はゲストが渡すどの値でも (ビットを調べるだけ)
#[flux_rs::sig(fn(u32) -> Option<Request>)]
const fn request_of(flags: u32) -> Option<Request> {
    if flags & FROM_SYSTEM == 0 || flags & !(FROM_SYSTEM | IGNORE_INSERTS | ARGUMENT_ARRAY | ALLOCATE_BUFFER | WIDTH_MASK) != 0 {
        return None;
    }
    if flags & (IGNORE_INSERTS | ARGUMENT_ARRAY) == ARGUMENT_ARRAY {
        return None;
    }
    let ending = match flags & WIDTH_MASK {
        0 => Ending::Line,
        NO_BREAKS => Ending::Space,
        _ => return None,
    };
    Some(Request { allocate: flags & ALLOCATE_BUFFER != 0, ending })
}

/// 言語の指定を引いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chosen {
    /// その言語の文。
    Text(Language),
    /// Windows にその言語の資源が無い。
    Missing,
}

/// 言語の指定の言語。
///
/// # 契約
/// - 拒む: 0・0x400・0x409、932 の設定の 0x411、1252 の設定の 0x411・0x412・0x804 の他は `None` (Windows で測っていない)
/// - 後: 0 と 0x400 は設定の言語 (932 なら日本語、1252 なら英語)、0x409 は英語、932 の設定の 0x411 は日本語、1252 の設定の 0x411・0x412・0x804 は資源が無い @kani(message_language_rules)
///
/// 篩型で絞らない: 言語の指定はゲストが渡すどの値でも (比べるだけ)
#[flux_rs::sig(fn(u32, CodePage) -> Option<Chosen>)]
const fn language_of(requested: u32, code_page: CodePage) -> Option<Chosen> {
    match (requested, code_page) {
        (0 | NEUTRAL_DEFAULT | JA_JP, CodePage::Japanese) => Some(Chosen::Text(Language::Japanese)),
        (0 | NEUTRAL_DEFAULT, CodePage::Western) | (EN_US, _) => Some(Chosen::Text(Language::English)),
        (JA_JP | KO_KR | ZH_CN, CodePage::Western) => Some(Chosen::Missing),
        _ => None,
    }
}

/// 番号を表で引いた結果。
#[derive(Debug, PartialEq, Eq)]
enum Found {
    /// 文 (終わりを含めない)。
    Text(&'static str),
    /// Windows に無いと測った番号。
    Absent,
    /// 文を測っていない番号。
    Unmeasured,
}

/// 番号の文。
///
/// # 契約
/// - 後: 表にあればその言語の文、[`ABSENT`] なら無い、他は測っていない @test(sake::guests formatmsg::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はゲストが渡すどの値でも (表を引くだけ)
#[flux_rs::sig(fn(u32, Language) -> Found)]
fn find(id: u32, language: Language) -> Found {
    match MESSAGES.iter().find(|message| message.id == id) {
        Some(message) => Found::Text(match language {
            Language::English => message.english,
            Language::Japanese => message.japanese,
        }),
        None if ABSENT.contains(&id) => Found::Absent,
        None => Found::Unmeasured,
    }
}

/// 入れ物へ置く分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Placed {
    /// 文と終わりの 0 を置いて長さを返す。
    All,
    /// 先頭からこの数の要素と 0 を置き、ERROR_INSUFFICIENT_BUFFER で 0 を返す。
    Cut(u32),
    /// 何も置かず、ERROR_INSUFFICIENT_BUFFER で 0 を返す。
    Nothing,
}

/// W 版の、長さ `len` 単位の文を大きさ `size` 単位の入れ物へ置く分。
///
/// # 契約
/// - 後: `size` が `len` より大きければ全て、0 なら何も置かない、他は `size` - 1 単位 @kani(message_placement_rules)
///
/// 篩型で絞らない: 長さと大きさはどの値でも (比べるだけ)
#[flux_rs::sig(fn(u32, u32) -> Placed)]
const fn wide_placed(len: u32, size: u32) -> Placed {
    if size > len {
        Placed::All
    } else if let Some(kept) = size.checked_sub(1) {
        Placed::Cut(kept)
    } else {
        Placed::Nothing
    }
}

/// A 版の、W 版で長さ `wide` 単位・バイトで長さ `narrow` の文を大きさ `size` バイトの入れ物へ置く分。
///
/// # 契約
/// - 後: `size` が `wide` 以下なら何も置かない、`narrow` より大きければ全て、他は `size` - 1 バイト @kani(message_placement_rules)
///
/// 篩型で絞らない: 長さと大きさはどの値でも (比べるだけ)
#[flux_rs::sig(fn(u32, u32, u32) -> Placed)]
const fn narrow_placed(wide: u32, narrow: u32, size: u32) -> Placed {
    if size <= wide {
        Placed::Nothing
    } else if size > narrow {
        Placed::All
    } else {
        Placed::Cut(size.saturating_sub(1))
    }
}

/// A 版で `kept` バイトで切るとき、切った所が一バイトの文字の始まりか (Windows で測ったのはこの切り方だけ)。
///
/// # 契約
/// - 後: 先頭から文字ごとに進んで `kept` に着き、そこの文字が一バイトなら真 @kani(message_cut_rules)
///
/// 篩型で絞らない: バイトはどの値でも (先頭から読むだけ)
#[flux_rs::sig(fn(&[u8], usize) -> bool)]
fn cut_on_single(bytes: &[u8], kept: usize) -> bool {
    let mut at = 0usize;
    while at < kept {
        let step = match bytes.get(at) {
            Some(byte) if cp932::is_lead(*byte) => 2,
            Some(_) => 1,
            None => return false,
        };
        at = at.saturating_add(step);
    }
    at == kept && bytes.get(kept).is_some_and(|byte| !cp932::is_lead(*byte))
}

/// 文と終わり。
///
/// # 契約
/// - 後: `text` に CRLF か空白を足した UTF-16 の文
///
/// 篩型で絞らない: 文字列はどの長さでも (足すだけ)
#[flux_rs::sig(fn(&str, Ending) -> Vec<u16>)]
fn ended(text: &str, ending: Ending) -> Vec<u16> {
    let tail = match ending {
        Ending::Line => "\r\n",
        Ending::Space => " ",
    };
    text.encode_utf16().chain(tail.encode_utf16()).collect()
}

/// `FormatMessageA`。
///
/// # 契約
/// - 拒む: [`message`] と同じ
/// - 後: [`message`] (バイトの文。日本語は 932 のバイト) @test(sake::guests formatmsg::the_default_host_matches_windows) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(the_japanese_texts_match_japanese_windows) @test(sake::nls nls::the_japanese_messages_match_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`message`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, Va, u32, u32)) -> Result<Reply, End>)]
fn format_message_a(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, _source, id, language, buffer, size, _arguments): (u32, u32, u32, u32, Va, u32, u32)) -> Result<Reply, End> {
    message(ctx, Width::Narrow, flags, id, language, buffer, size)
}

/// `FormatMessageW`。
///
/// # 契約
/// - 拒む: [`message`] と同じ
/// - 後: [`message`] (UTF-16 の文) @test(sake::guests formatmsg::the_default_host_matches_windows) @test(the_japanese_texts_match_japanese_windows) @test(sake::nls nls::the_japanese_messages_match_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`message`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32, Va, u32, u32)) -> Result<Reply, End>)]
fn format_message_w(ctx: &mut Ctx<'_, '_, Kernel32>, (flags, source, id, language, buffer, size, arguments): (u32, u32, u32, u32, Va, u32, u32)) -> Result<Reply, End> {
    if let Some(given) = given_of(flags) {
        let text = inserted(ctx, given, Va::new(source), arguments)?;
        return lay(ctx, Width::Wide, &text, given.allocate, buffer, size);
    }
    message(ctx, Width::Wide, flags, id, language, buffer, size)
}

/// 文の要素の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Width {
    /// A 版 (バイト)。
    Narrow,
    /// W 版 (UTF-16 の単位)。
    Wide,
}

impl Width {
    /// この幅の関数の名前。
    ///
    /// # 契約
    /// - 後: 幅ごとの名前
    const fn api(self) -> &'static str {
        match self {
            Width::Narrow => "FormatMessageA",
            Width::Wide => "FormatMessageW",
        }
    }
}

/// 渡した文の頼み (FORMAT_MESSAGE_FROM_STRING)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Given {
    /// 入れ物を作る (FORMAT_MESSAGE_ALLOCATE_BUFFER)。
    allocate: bool,
    /// 差し込まない (FORMAT_MESSAGE_IGNORE_INSERTS)。
    raw: bool,
    /// 引数は並びそのもの (FORMAT_MESSAGE_ARGUMENT_ARRAY)。偽なら va_list の番地。
    array: bool,
}

/// 旗 `flags` の、渡した文の頼み。
///
/// # 契約
/// - 拒む: FROM_STRING が無いか、他の出所か幅の旗があれば `None`
/// - 後: 旗の通りの頼み @kani(message_given_rules)
///
/// 篩型で絞らない: 旗はどの値でも (測っていない旗は拒む)
#[flux_rs::spec(fn(u32) -> Option<Given>)]
const fn given_of(flags: u32) -> Option<Given> {
    if flags & FROM_STRING == 0 || flags & !(FROM_STRING | IGNORE_INSERTS | ARGUMENT_ARRAY | ALLOCATE_BUFFER) != 0 {
        return None;
    }
    Some(Given { allocate: flags & ALLOCATE_BUFFER != 0, raw: flags & IGNORE_INSERTS != 0, array: flags & ARGUMENT_ARRAY != 0 })
}

/// 番地 `source` の文に引数を差し込んだ文 (W 版)。
///
/// # 契約
/// - 拒む: 読めないか [`GIVEN_LIMIT`] を超える文、測っていない書式、読めない引数なら `End`
/// - 後: 差し込んだ文。va_list は、使った一番大きい番号の次の引数へ進む @test(sake::guests fmtinsert::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 引数を読む途中か、va_list を進めるときに止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Given, Va, u32) -> Result<Vec<u16>, End>)]
fn inserted(ctx: &mut Ctx<'_, '_, Kernel32>, given: Given, source: Va, arguments: u32) -> Result<Vec<u16>, End> {
    const API: &str = "FormatMessageW";
    let long = unsupported(API, Kernel32Case::MessageTextUnmeasured);
    let unreadable = Kernel32Case::MessageTextUnreadable;
    let text = abi::read_wide(ctx.process(), ctx.env(), source, GIVEN_LIMIT).or_unsupported(API, unreadable)?.ok_or(long)?;
    if given.raw {
        return inserts::ignored(text.units()).ok_or(unsupported(API, Kernel32Case::MessageTextUnmeasured));
    }
    let parts = inserts::parts(text.units()).ok_or(unsupported(API, Kernel32Case::MessageTextUnmeasured))?;
    let mut list = None;
    let mut taken = 0u32;
    let mut made = Vec::new();
    for part in parts {
        match part {
            Part::Unit(unit) => made.push(unit),
            Part::Insert { at, form } => {
                let list = match list {
                    Some(list) => list,
                    None if given.array => *list.insert(arguments),
                    None => *list.insert(abi::read_value(ctx.process(), ctx.env(), Va::new(arguments)).or_unsupported(API, unreadable)?),
                };
                taken = taken.max(at.saturating_add(1));
                let place = at.checked_mul(4).and_then(|at| list.checked_add(at)).ok_or(unsupported(API, unreadable))?;
                let word: u32 = abi::read_value(ctx.process(), ctx.env(), Va::new(place)).or_unsupported(API, unreadable)?;
                match inserts::written(form, word) {
                    Some(number) => made.extend(number.encode_utf16()),
                    None => {
                        let text = abi::read_wide(ctx.process(), ctx.env(), Va::new(word), GIVEN_LIMIT).or_unsupported(API, unreadable)?;
                        made.extend_from_slice(text.ok_or(unsupported(API, Kernel32Case::MessageTextUnmeasured))?.units());
                    }
                }
            }
        }
    }
    if let Some(list) = list.filter(|_| !given.array) {
        let after = taken.checked_mul(4).and_then(|taken| list.checked_add(taken)).ok_or(unsupported(API, unreadable))?;
        abi::write_u32(ctx.process(), ctx.env(), Va::new(arguments), after).or_unsupported(API, unreadable)?;
    }
    Ok(made)
}

/// 入れ物に置く文。
struct Laid {
    /// 置くバイト (W 版は単位ごとに小さい方から)。
    bytes: Vec<u8>,
    /// 要素の数 (返す長さ)。
    len: u32,
    /// 置く分。
    placed: Placed,
}

/// 文を要素にして、置く分を決める。
///
/// # 契約
/// - 拒む: 文が 4 GiB を超えるか 932 に無い文字なら `End`、A 版で文字の途中で切るなら `End` (Windows で測っていない)
/// - 後: 要素のバイト・長さ・[`wide_placed`] か [`narrow_placed`] の置く分 (Cut は置くバイトだけに縮める)
///
/// 篩型で絞らない: 大きさはゲストが渡すどの値でも (比べるだけ)
#[flux_rs::spec(fn(&str, Width, &str, CodePage, u32) -> Result<Laid, End>)]
fn laid(api: &'static str, width: Width, units: &[u16], code_page: CodePage, size: u32) -> Result<Laid, End> {
    let wide = u32::try_from(units.len()).map_err(|_| unsupported(api, Kernel32Case::ConversionOver4GiB))?;
    let (mut bytes, len, placed) = match width {
        Width::Wide => (crate::guest::le_bytes(units), wide, wide_placed(wide, size)),
        Width::Narrow => {
            let bytes = path::encode_units(units, code_page).map_err(|_| unsupported(api, Kernel32Case::CharNotIn932))?;
            let narrow = u32::try_from(bytes.len()).map_err(|_| unsupported(api, Kernel32Case::ConversionOver4GiB))?;
            let placed = narrow_placed(wide, narrow, size);
            if let Placed::Cut(kept) = placed {
                let kept = usize::try_from(kept).map_err(|_| unsupported(api, Kernel32Case::ConversionOver4GiB))?;
                if !cut_on_single(&bytes, kept) {
                    return Err(unsupported(api, Kernel32Case::MessageCutInsideChar));
                }
            }
            (bytes, narrow, placed)
        }
    };
    if let Placed::Cut(kept) = placed {
        let per = match width {
            Width::Narrow => 1usize,
            Width::Wide => 2,
        };
        let kept = usize::try_from(kept).ok().and_then(|kept| kept.checked_mul(per)).ok_or(unsupported(api, Kernel32Case::ConversionOver4GiB))?;
        bytes.truncate(kept);
    }
    Ok(Laid { bytes, len, placed })
}

/// 二つの版の共通。
///
/// # 契約
/// - 拒む: [`request_of`]・[`language_of`] の拒む指定、文を測っていない番号 (資源の無い言語では無いと測った番号も)、[`laid`] の拒む文、入れ物へ書けなければ `End`
/// - 後: 資源の無い言語は、プロセスで初めてなら ERROR_MUI_FILE_NOT_FOUND、二度目からは ERROR_MUI_FILE_NOT_LOADED で 0 (入れ物は変えない)。無いと測った番号は ERROR_MR_MID_NOT_FOUND で 0 (入れ物は変えない)。ALLOCATE_BUFFER なら文と 0 を入れた LocalAlloc のブロック (大きさ `size` 要素より小さくしない) の指し先を `buffer` へ書いて長さ (空の文は NULL を書いて ERROR_NO_WORK_DONE で 0、取れなければ ERROR_NOT_ENOUGH_MEMORY で 0)。他は [`Placed`] の通りに置いて、全てなら長さ (最後のエラーは変えない)、他は ERROR_INSUFFICIENT_BUFFER で 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後か入れ物の途中で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Width, u32, u32, u32, Va, u32) -> Result<Reply, End>)]
fn message(ctx: &mut Ctx<'_, '_, Kernel32>, width: Width, flags: u32, id: u32, language: u32, buffer: Va, size: u32) -> Result<Reply, End> {
    let api = width.api();
    let code_page = ctx.core().code_page;
    let request = request_of(flags).ok_or(unsupported(api, Kernel32Case::MessageFlagsUnmeasured))?;
    let requested = language;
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後か入れ物の途中で書けずに止まる
///
/// 篩型で絞らない: 番地と大きさはどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Width, &[u16], bool, Va, u32) -> Result<Reply, End>)]
fn lay(ctx: &mut Ctx<'_, '_, Kernel32>, width: Width, text: &[u16], allocate: bool, buffer: Va, size: u32) -> Result<Reply, End> {
    let api = width.api();
    let code_page = ctx.core().code_page;
    let (per, nul): (u32, &[u8]) = match width {
        Width::Narrow => (1, &[0]),
        Width::Wide => (2, &[0, 0]),
    };
    if allocate {
        let Laid { mut bytes, len, .. } = laid(api, width, text, code_page, u32::MAX)?;
        if len == 0 {
            return if abi::write_u32(ctx.process(), ctx.env(), buffer, 0).or_fault()?.is_err() { Err(unsupported(api, Kernel32Case::MessageBufferUnwritable)) } else { ctx.fail(WinError::NO_WORK_DONE, 0) };
        }
        bytes.extend_from_slice(nul);
        let wanted = len.checked_add(1).map(|count| count.max(size)).and_then(|count| count.checked_mul(per)).ok_or(unsupported(api, Kernel32Case::ConversionOver4GiB))?;
        let Some(block) = heap::alloc_bytes(ctx, wanted, false)? else {
            return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0);
        };
        if abi::write_bytes(ctx.process(), ctx.env(), Va::new(block), &bytes).or_fault()?.is_err() || abi::write_u32(ctx.process(), ctx.env(), buffer, block).or_fault()?.is_err() {
            return Err(unsupported(api, Kernel32Case::MessageBufferUnwritable));
        }
        return Ok(Reply::Return(len));
    }
    let Laid { mut bytes, len, placed } = laid(api, width, text, code_page, size)?;
    if placed == Placed::Nothing {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    bytes.extend_from_slice(nul);
    if abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_fault()?.is_err() {
        return Err(unsupported(api, Kernel32Case::MessageBufferUnwritable));
    }
    match placed {
        Placed::All if len == 0 => ctx.fail(WinError::NO_WORK_DONE, 0),
        Placed::All => Ok(Reply::Return(len)),
        Placed::Cut(_) | Placed::Nothing => ctx.fail(WinError::INSUFFICIENT_BUFFER, 0),
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
