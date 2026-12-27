//! 日付と時刻の文字列 (kernel32 の `GetDateFormatA`・`GetDateFormatW`・`GetTimeFormatA`・`GetTimeFormatW`)。
//!
//! 全て Windows 実機 (guest/datefmt.golden・guest/eradate.golden) で測った。地域は英語 (米国)・日本語 (日本) と地域によらない 0x7F。
//! - 断る順は、大きさと地域の ERROR_INVALID_PARAMETER、A 版の書式の読み、旗の ERROR_INVALID_FLAGS、日付か時刻と 256 単位からの書式の ERROR_INVALID_PARAMETER。
//! - A 版は答えが 128 文字から最後のエラーを 0 にする。
//! - 日付の関数は日付の欄だけ、時刻の関数は時刻の欄だけを確かめる。曜日の欄は見ずに日付から決める。秒は 60 まで受け付ける。
//! - 書式を渡すと、書式を選ぶ旗 (短い・長い・年と月・利用者の上書きを使わない) は渡せない。
//! - 地域の別の暦の旗は、日本語では和暦の書式と元号に、英語では英語のグレゴリオ暦の書式にする。元号を初めて読むと最後のエラーを 0 にする。
//! - 読む向きの印は各々の書式の文字の前に置く。A 版は自動の旗だけを受け付け、印は `?` になる。
//! - 入れ物が足りなければ 0 と ERROR_INSUFFICIENT_BUFFER で、A 版は収まるバイトまで書き、W 版は何も書かない。

use sake_kernel32_core::dates::flags::{Call, DateFlags, USE_DEFAULT_CODE_PAGE, date_flags, time_flags};
use sake_kernel32_core::dates::render::{Clock, Date, Language, Omit, Time};
use sake_num::{Absent, OrAbsent as _};

use sake::end::End;
use sake::guest::Va;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, Flags, LocaleNumber};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

use sake::win::kernel32::Kernel32;
use sake::win::kernel32::codepage::{cp932_bytes, drawn_japanese, western_fit, wide};
use sake::win::kernel32::folders::Chars;
use sake::win::kernel32::lookup::{read_name_bytes, read_units};
use sake::win::kernel32::names::NamePage;
use sake::win::kernel32::path::terminated;

/// 日付と時刻の文字列の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "GetDateFormatA", get_date_format_a),
    api!(Kernel32, "GetDateFormatW", portable get_date_format_w),
    api!(Kernel32, "GetTimeFormatA", get_time_format_a),
    api!(Kernel32, "GetTimeFormatW", portable get_time_format_w),
];

/// 書式と答えの長さの上限と、A 版が最後のエラーを変え始める長さ (終わりの 0 を含まない単位の数)。
const TEXT_LIMIT: usize = 256;
const HEAP_ANSWER: usize = 128;
/// 地域の番号の予約のビット。
const RESERVED_LOCALE: u32 = 0xFFF0_0000;
/// 文字にするもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    /// 日付。
    Date,
    /// 時刻。
    Time,
}

/// 地域の番号 `locale` の言葉とコードページ。`acp` は既定の ANSI コードページ。
///
/// # 契約
/// - 拒む: 予約のビットのある番号は ERROR_INVALID_PARAMETER、測っていない地域は `Unsupported`
/// - 後: 0x409 は英語と 1252、0x411 は日本語と 932、0x7F は地域によらない言葉と 1252、既定の番号 (0x400・0x800・0) は `acp` の地域 @test(sake::guests datefmt::the_default_host_matches_windows)
///
/// 篩型で絞らない: 地域の番号はどの値でも (表と比べるだけ)
fn language_of(api: &'static str, locale: u32, acp: CodePage) -> Result<Result<(Language, CodePage), WinError>, End> {
    Ok(match locale {
        0x0409 => Ok((Language::English, CodePage::Western)),
        0x0411 => Ok((Language::Japanese, CodePage::Japanese)),
        0x007F => Ok((Language::Invariant, CodePage::Western)),
        0 | 0x0400 | 0x0800 => Ok(match acp {
            CodePage::Western => (Language::English, CodePage::Western),
            CodePage::Japanese => (Language::Japanese, CodePage::Japanese),
        }),
        0xFFFF => Err(WinError::INVALID_PARAMETER),
        _ if locale & RESERVED_LOCALE != 0 => Err(WinError::INVALID_PARAMETER),
        _ => return Err(unsupported(api, Kernel32Case::DateLocaleUnmeasured)),
    })
}

/// 関数の引数。
struct Request {
    /// 地域の番号。
    locale: u32,
    /// 旗。
    flags: u32,
    /// SYSTEMTIME の番地。NULL なら今の地方時。
    moment: u32,
    /// 書式の番地。NULL なら旗で決まる書式。
    format: u32,
    /// 入れ物の番地。
    text: u32,
    /// 入れ物の大きさ (文字の形の単位)。
    size: u32,
}

/// 旗と書式から決まる、文字の作り方。
enum Plan {
    /// 日付。
    Date(DateFlags),
    /// 時刻 (省く部分と、24 時間にするか)。
    Time(Omit, bool),
}

/// 四つの関数の手順。
///
/// # 契約
/// - 拒む: [`language_of`] と [`read_units`] の拒むもの、932 で読めない A 版の書式は `Unsupported`
/// - 後: 冒頭の順で断り、書式の文字と終わりの 0 を書いてその長さ (終わりの 0 を含む) を返す。大きさ 0 なら書かずに長さだけを返す。成功は、元号を初めて読んだときと A 版の長い答えで最後のエラーを 0 にする他は変えない @test(sake::guests datefmt::the_default_host_matches_windows) @test(sake::guests eradate::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn format(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, what: What, chars: Chars, request: &Request) -> Result<Reply, End> {
    if request.size.cast_signed() < 0 || (request.text == 0 && request.size != 0) {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let (language, code_page) = match language_of(api, request.locale, ctx.core().code_page)? {
        Ok((language, own)) => (language, if request.flags & USE_DEFAULT_CODE_PAGE == 0 { own } else { ctx.core().code_page }),
        Err(error) => return ctx.fail(error, 0),
    };
    let (ansi_at, wide_at) = if chars == Chars::Ansi { (request.format, 0) } else { (0, request.format) };
    let narrow = match ansi_format(ctx, api, code_page, ansi_at)? {
        Ok(narrow) => narrow,
        Err(reply) => return Ok(reply),
    };
    let given = request.format != 0;
    let plan = match what {
        What::Date => date_flags(request.flags, Call { given, wide: chars == Chars::Wide }).map(Plan::Date),
        What::Time => time_flags(request.flags, given).map(|(omit, twenty_four)| Plan::Time(omit, twenty_four)),
    };
    let Some(plan) = plan else {
        return ctx.fail(WinError::INVALID_FLAGS, 0);
    };
    let pattern = match read_units(ctx, api, Chars::Wide, NamePage::ansi(code_page), wide_at)? {
        Ok(pattern) => pattern.or(narrow),
        Err(reply) => return Ok(reply),
    };
    let fields = match moment(ctx, what, request.moment)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    let length = pattern.as_ref().map(Vec::len).absent(Absent::Omitted, 0);
    if length >= TEXT_LIMIT {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let [year, month, _, day, hour, minute, second, milliseconds] = fields;
    let mut eras = false;
    let text = match plan {
        Plan::Date(DateFlags { style, eras: wanted, mark }) => {
            let Some(date) = Date::checked(Date { year, month, day }) else {
                return ctx.fail(WinError::INVALID_PARAMETER, 0);
            };
            eras = wanted && language == Language::Japanese;
            date.render(&pattern.absent_with(Absent::Omitted, || language.date_format(style, wanted)), language, eras, mark)
        }
        Plan::Time(omit, twenty_four) => {
            let Some(time) = Time::checked(Clock { hour, minute, second, milliseconds }) else {
                return ctx.fail(WinError::INVALID_PARAMETER, 0);
            };
            time.render(&pattern.absent_with(Absent::Omitted, || language.time_format()), language, twenty_four, omit)
        }
    };
    if text.len() >= TEXT_LIMIT {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let first_eras = eras && !ctx.dll().eras_read;
    ctx.dll_mut().eras_read |= eras;
    if first_eras || (chars == Chars::Ansi && text.len() >= HEAP_ANSWER) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    write(ctx, api, chars, code_page, &text, request)
}

/// A 版の書式の番地 `format` の文字列を、コードページ `code_page` から UTF-16 にする。
///
/// # 契約
/// - 拒む: [`read_name_bytes`] の拒むもの、変換できなければ `Unsupported`
/// - 後: MultiByteToWideChar の置き換えの変換の単位 (932 の終わりの先頭のバイトだけの文字は U+30FB)。NULL は `None`、読めなければアクセス違反の返事 @test(sake::guests eradate::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, CodePage, u32) -> Result<Result<Option<Vec<u16>>, Reply>, End>)]
fn ansi_format(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, code_page: CodePage, format: u32) -> Result<Result<Option<Vec<u16>>, Reply>, End> {
    if format == 0 {
        return Ok(Ok(None));
    }
    let bytes = match read_name_bytes(ctx, api, format)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    let units = match code_page {
        CodePage::Western => wide(&bytes, code_page),
        CodePage::Japanese => drawn_japanese(&bytes),
    };
    Ok(Ok(Some(units.ok_or_else(|| unsupported(api, Kernel32Case::NameUnreadableIn932))?)))
}

/// 作った文字 `text` を入れ物に書いて答える。
///
/// # 契約
/// - 拒む: 長さを表せなければ `Unsupported`
/// - 後: 大きさ 0 なら終わりの 0 を含む長さだけを返し、収まれば書いて同じ長さを返す。収まらなければ 0 と ERROR_INSUFFICIENT_BUFFER で、A 版は収まるバイトまで書く @test(sake::guests datefmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, CodePage, &[u16], &Request) -> Result<Reply, End>)]
fn write(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, code_page: CodePage, text: &[u16], request: &Request) -> Result<Reply, End> {
    let (bytes, count) = match chars {
        Chars::Wide => (terminated(text), text.len().saturating_add(1)),
        Chars::Ansi => {
            let mut bytes = match code_page {
                CodePage::Western => text.iter().map(|unit| western_fit(*unit)).collect::<Vec<u8>>(),
                CodePage::Japanese => cp932_bytes(text),
            };
            bytes.push(0);
            let count = bytes.len();
            (bytes, count)
        }
    };
    let needed = u32::try_from(count).map_err(|_| unsupported(api, Kernel32Case::TextTooLong))?;
    let out = Va::new(request.text);
    if request.size == 0 {
        return Ok(Reply::Return(needed));
    }
    if needed > request.size {
        let room = usize::try_from(request.size).map_err(|_| unsupported(api, Kernel32Case::TextTooLong))?;
        if chars == Chars::Ansi && let Err(reply) = ctx.write_or_raise(out, bytes.get(..room).absent_default(Absent::PastEnd))? {
            return Ok(reply);
        }
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    Ok(Reply::after(ctx.write_or_raise(out, &bytes)?, Reply::Return(needed)))
}

/// バイトの列の 16 ビットの語を、順に `fields` へ入れる。
///
/// # 契約
/// - 後: 語のある欄はその値、他の欄は前のまま @test(sake::guests datefmt::the_default_host_matches_windows)
/// - 変える: fields
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut [u64], &[u8]))]
fn put_words(fields: &mut [u64], bytes: &[u8]) {
    for (field, pair) in fields.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *field = u64::from(u16::from_le_bytes(*pair));
    }
}

/// SYSTEMTIME の番地 `moment` の欄 (年・月・曜日・日・時・分・秒・ミリ秒)。時刻は後ろの半分だけを使う。
///
/// # 契約
/// - 拒む: 読めなければアクセス違反の返事
/// - 後: 番地の 8 つの欄 (時刻なら後ろの 4 つを読み、前の 4 つは 0)。NULL なら壁時計の今の地方時 @test(sake::guests datefmt::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, What, u32) -> Result<Result<[u64; 8], Reply>, End>)]
fn moment(ctx: &mut Ctx<'_, '_, Kernel32>, what: What, moment: u32) -> Result<Result<[u64; 8], Reply>, End> {
    let mut fields = [0_u64; 8];
    if what == What::Time && moment != 0 {
        return Ok(ctx.read_or_raise::<[u8; 8]>(Va::new(moment.wrapping_add(8)))?.map(|bytes| {
            put_words(fields.split_at_mut(4).1, &bytes);
            fields
        }));
    }
    let bytes = if moment == 0 { Ok(sake::win::kernel32::clock::local_now(ctx)) } else { ctx.read_or_raise::<[u8; 16]>(Va::new(moment))? };
    Ok(bytes.map(|bytes| {
        put_words(&mut fields, &bytes);
        fields
    }))
}

/// `GetDateFormatA(地域, 旗, 日付, 書式, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`format`] の拒むもの
/// - 後: 日付の [`format`] の答え @test(sake::guests datefmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_date_format_a(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, flags, moment, format, text, size): (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Reply, End> {
    self::format(ctx, "GetDateFormatA", What::Date, Chars::Ansi, &Request { locale: locale.0, flags: flags.0, moment: moment.get(), format: format.get(), text: text.get(), size: size.0 })
}

/// `GetDateFormatW(地域, 旗, 日付, 書式, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`format`] の拒むもの
/// - 後: 日付の [`format`] の答え @test(sake::guests datefmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_date_format_w(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, flags, moment, format, text, size): (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Reply, End> {
    self::format(ctx, "GetDateFormatW", What::Date, Chars::Wide, &Request { locale: locale.0, flags: flags.0, moment: moment.get(), format: format.get(), text: text.get(), size: size.0 })
}

/// `GetTimeFormatA(地域, 旗, 時刻, 書式, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`format`] の拒むもの
/// - 後: 時刻の [`format`] の答え @test(sake::guests datefmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_time_format_a(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, flags, moment, format, text, size): (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Reply, End> {
    self::format(ctx, "GetTimeFormatA", What::Time, Chars::Ansi, &Request { locale: locale.0, flags: flags.0, moment: moment.get(), format: format.get(), text: text.get(), size: size.0 })
}

/// `GetTimeFormatW(地域, 旗, 時刻, 書式, 入れ物, 大きさ)`。
///
/// # 契約
/// - 拒む: [`format`] の拒むもの
/// - 後: 時刻の [`format`] の答え @test(sake::guests datefmt::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Reply, End>)]
fn get_time_format_w(ctx: &mut Ctx<'_, '_, Kernel32>, (locale, flags, moment, format, text, size): (LocaleNumber, Flags, Va, Va, Va, DataLength)) -> Result<Reply, End> {
    self::format(ctx, "GetTimeFormatW", What::Time, Chars::Wide, &Request { locale: locale.0, flags: flags.0, moment: moment.get(), format: format.get(), text: text.get(), size: size.0 })
}
