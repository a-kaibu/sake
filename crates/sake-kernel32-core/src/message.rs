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

use crate::codepage::{self, CodePage};
use crate::counts::Word;
use crate::thread::frames::Select;

pub mod inserts;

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
pub enum Language {
    /// 英語版 Windows の文。
    English,
    /// 日本語版 Windows の文。
    Japanese,
}

/// 文の終わり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// CRLF (幅の指定 0)。
    Line,
    /// 空白一つ (幅の指定 0xFF)。
    Space,
}

/// 旗から読んだ頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 入れ物を作る (FORMAT_MESSAGE_ALLOCATE_BUFFER)。
    pub allocate: bool,
    /// 文の終わり。
    pub ending: Ending,
}

/// 旗の頼み。
///
/// # 契約
/// - 拒む: FROM_SYSTEM の無い旗、IGNORE_INSERTS の無い ARGUMENT_ARRAY、IGNORE_INSERTS・ARGUMENT_ARRAY・ALLOCATE_BUFFER・幅の他の旗、幅が 0 と 0xFF の他なら `None` (Windows で測っていない)
/// - 後: ALLOCATE_BUFFER の有無と、幅 0 なら CRLF、0xFF なら空白の終わり @kani(message_request_rules)
#[must_use]
pub const fn request_of(flags: u32) -> Option<Request> {
    if flags & FROM_SYSTEM == 0 || flags & !(FROM_SYSTEM | IGNORE_INSERTS | ARGUMENT_ARRAY | ALLOCATE_BUFFER | WIDTH_MASK) != 0 {
        return None;
    }
    if flags & (IGNORE_INSERTS | ARGUMENT_ARRAY) == ARGUMENT_ARRAY {
        return None;
    }
    let ending = match (Select { flags, keep: WIDTH_MASK, set: 0 }).apply() {
        0 => Ending::Line,
        NO_BREAKS => Ending::Space,
        _ => return None,
    };
    Some(Request { allocate: flags & ALLOCATE_BUFFER != 0, ending })
}

/// 言語の指定を引いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chosen {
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
#[must_use]
pub const fn language_of(requested: u32, code_page: CodePage) -> Option<Chosen> {
    match (requested, code_page) {
        (0 | NEUTRAL_DEFAULT | JA_JP, CodePage::Japanese) => Some(Chosen::Text(Language::Japanese)),
        (0 | NEUTRAL_DEFAULT, CodePage::Western) | (EN_US, _) => Some(Chosen::Text(Language::English)),
        (JA_JP | KO_KR | ZH_CN, CodePage::Western) => Some(Chosen::Missing),
        _ => None,
    }
}

/// 番号を表で引いた結果。
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    /// 文 (終わりを含めない)。
    Text(&'static str),
    /// Windows に無いと測った番号。
    Absent,
    /// 文を測っていない番号。
    Unmeasured,
}

/// Win32 の番号を包んだ HRESULT (FACILITY_WIN32) の上位 16 ビット。
const WIN32_HRESULT: u32 = 0x8007;

/// 表を引く番号: Win32 の番号を包んだ HRESULT は、包んだ番号の文を持つ。
///
/// # 契約
/// - 後: 上位 16 ビットが [`WIN32_HRESULT`] なら下位 16 ビット、他は `id` @test(sake::guests fmthresult::the_default_host_matches_windows)
const fn win32_code(id: u32) -> u32 {
    if Word(id).high() == WIN32_HRESULT { Word(id).low() } else { id }
}

/// 番号の文。
///
/// # 契約
/// - 後: 表にあればその言語の文、[`ABSENT`] なら無い、他は測っていない @test(sake::guests formatmsg::the_default_host_matches_windows)
#[must_use]
pub fn find(id: u32, language: Language) -> Found {
    let id = win32_code(id);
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
pub enum Placed {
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
fn cut_on_single(bytes: &[u8], kept: usize) -> bool {
    let mut at = 0usize;
    while at < kept {
        let step = match bytes.get(at) {
            Some(byte) if codepage::is_lead(*byte) => 2,
            Some(_) => 1,
            None => return false,
        };
        at = at.saturating_add(step);
    }
    at == kept && bytes.get(kept).is_some_and(|byte| !codepage::is_lead(*byte))
}

/// 文と終わり。
#[must_use]
pub fn ended(text: &str, ending: Ending) -> Vec<u16> {
    let tail = match ending {
        Ending::Line => "\r\n",
        Ending::Space => " ",
    };
    text.encode_utf16().chain(tail.encode_utf16()).collect()
}

/// 渡した文の頼み (FORMAT_MESSAGE_FROM_STRING)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Given {
    /// 入れ物を作る (FORMAT_MESSAGE_ALLOCATE_BUFFER)。
    pub allocate: bool,
    /// 差し込まない (FORMAT_MESSAGE_IGNORE_INSERTS)。
    pub raw: bool,
    /// 引数は並びそのもの (FORMAT_MESSAGE_ARGUMENT_ARRAY)。偽なら va_list の番地。
    pub array: bool,
}

/// 旗 `flags` の、渡した文の頼み。
///
/// # 契約
/// - 拒む: FROM_STRING が無いか、他の出所か幅の旗があれば `None`
/// - 後: 旗の通りの頼み @kani(message_given_rules)
#[flux_rs::spec(fn(u32) -> Option<Given>)]
#[must_use]
pub const fn given_of(flags: u32) -> Option<Given> {
    if flags & FROM_STRING == 0 || flags & !(FROM_STRING | IGNORE_INSERTS | ARGUMENT_ARRAY | ALLOCATE_BUFFER) != 0 {
        return None;
    }
    Some(Given { allocate: flags & ALLOCATE_BUFFER != 0, raw: flags & IGNORE_INSERTS != 0, array: flags & ARGUMENT_ARRAY != 0 })
}

/// 置くのに使う要素の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// A 版 (バイト)。
    Narrow,
    /// W 版 (UTF-16 の単位)。
    Wide,
}

impl Width {
    /// この幅の関数の名前。
    ///
    /// # 契約
    /// - 後: 幅ごとの名前 @test(blocks_hold_the_text_its_nul_and_the_asked_size)
    #[must_use]
    pub const fn api(self) -> &'static str {
        match self {
            Width::Narrow => "FormatMessageA",
            Width::Wide => "FormatMessageW",
        }
    }

    /// 一つの要素のバイトの数。
    ///
    /// # 契約
    /// - 後: A 版は 1、W 版は 2 @test(blocks_hold_the_text_its_nul_and_the_asked_size)
    #[must_use]
    pub const fn bytes(self) -> u32 {
        match self {
            Width::Narrow => 1,
            Width::Wide => 2,
        }
    }

    /// 終わりの 0 の要素。
    ///
    /// # 契約
    /// - 後: 要素一つ分の 0 のバイト @test(blocks_hold_the_text_its_nul_and_the_asked_size)
    #[must_use]
    pub const fn nul(self) -> &'static [u8] {
        match self {
            Width::Narrow => &[0],
            Width::Wide => &[0, 0],
        }
    }

    /// 長さ `len` の文と終わりの 0 を入れる、頼んだ大きさ `asked` 要素より小さくしないブロックのバイトの数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに入らなければ `None`
    /// - 後: (`len` + 1 と `asked` の大きい方) 個の要素のバイトの数 @test(blocks_hold_the_text_its_nul_and_the_asked_size)
    #[must_use]
    pub fn block(self, Measured { len, size: asked }: Measured) -> Option<u32> {
        len.checked_add(1).map(|count| count.max(asked)).and_then(|count| count.checked_mul(self.bytes()))
    }
}

/// 文の長さと、入れ物の大きさ (どちらも要素の数)。
#[derive(Clone, Copy, Debug)]
pub struct Measured {
    /// 文の長さ。
    pub len: u32,
    /// 入れ物の大きさ。
    pub size: u32,
}

/// 入れ物に置く文。
#[derive(Debug, PartialEq, Eq)]
pub struct Laid {
    /// 置くバイト (W 版は単位ごとに小さい方から)。
    pub bytes: Vec<u8>,
    /// 要素の数 (返す長さ)。
    pub len: u32,
    /// 置く分。
    pub placed: Placed,
}

/// 文が置けない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uncut {
    /// 長さが 32 ビットに入らない。
    TooLong,
    /// A 版の切る所が二バイトの文字の中。
    InsideChar,
}

/// W 版の文 `units` の、大きさ `size` 単位の入れ物へ置く分。
///
/// # 契約
/// - 拒む: 32 ビットを超える長さは [`Uncut::TooLong`]
/// - 後: [`wide_placed`] の分のバイト (下位が先) @test(wide_texts_are_cut_to_whole_units)
pub fn lay_wide(units: &[u16], size: u32) -> Result<Laid, Uncut> {
    let len = u32::try_from(units.len()).map_err(|_| Uncut::TooLong)?;
    let placed = wide_placed(len, size);
    let kept = match placed {
        Placed::Cut(kept) => usize::try_from(kept).map_err(|_| Uncut::TooLong)?,
        Placed::All | Placed::Nothing => units.len(),
    };
    let bytes = units.iter().take(kept).flat_map(|unit| unit.to_le_bytes()).collect();
    Ok(Laid { bytes, len, placed })
}

/// A 版の文のバイト `bytes` (W 版で長さ `wide` 単位) の、大きさ `size` バイトの入れ物へ置く分。
///
/// # 契約
/// - 拒む: 32 ビットを超える長さは [`Uncut::TooLong`]、切る所が二バイトの文字の中なら [`Uncut::InsideChar`]
/// - 後: [`narrow_placed`] の分のバイト @test(narrow_texts_are_cut_only_before_single_bytes)
pub fn lay_narrow(mut bytes: Vec<u8>, Measured { len: wide, size }: Measured) -> Result<Laid, Uncut> {
    let len = u32::try_from(bytes.len()).map_err(|_| Uncut::TooLong)?;
    let placed = narrow_placed(wide, len, size);
    if let Placed::Cut(kept) = placed {
        let kept = usize::try_from(kept).map_err(|_| Uncut::TooLong)?;
        if !cut_on_single(&bytes, kept) {
            return Err(Uncut::InsideChar);
        }
        bytes.truncate(kept);
    }
    Ok(Laid { bytes, len, placed })
}

/// va_list の語の位置。
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// 並びの初めの番地。
    pub list: u32,
    /// 前にある語の数。
    pub count: u32,
    /// 並びの一語が 8 バイト (x64 のプログラムの va_list と DWORD_PTR の配列) か。
    pub wide: bool,
}

/// 差し込みで読む va_list の `count` 番目の語の番地。
///
/// # 契約
/// - 拒む: 32 ビットのアドレスを超えるなら `None`
/// - 後: `list` + 一語のバイト数 (4 か、`wide` なら 8) * `count` @test(list_slots_step_by_one_word)
#[must_use]
pub fn slot(Slot { list, count, wide }: Slot) -> Option<u32> {
    count.checked_mul(if wide { 8 } else { 4 }).and_then(|offset| list.checked_add(offset))
}

/// 言語の番号 `lcid` の第一言語が、コードページ `code_page` の設定の言語か。
///
/// # 契約
/// - 後: 932 は日本語 (0x11)、1252 は英語 (0x09) の第一言語なら真 @test(locales_speak_the_language_of_their_primary_id)
#[must_use]
pub const fn speaks(lcid: u32, code_page: CodePage) -> bool {
    let primary = match code_page {
        CodePage::Japanese => 0x11,
        CodePage::Western => 0x09,
    };
    lcid & 0x3FF == primary
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
