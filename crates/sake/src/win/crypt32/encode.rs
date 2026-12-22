//! バイトの列を文字列にする `CryptBinaryToStringA`・`CryptBinaryToStringW`。
//!
//! 全て Windows 実機 (guest/cryptenc.golden) で測った。
//! - データが NULL か大きさが 0 なら、長さに触れず ERROR_INVALID_PARAMETER。知らない書式と旗も ERROR_INVALID_PARAMETER で、
//!   CRYPT_STRING_PERCENTESCAPE と十六進の書式の組は ERROR_INVALID_DATA。どちらも、入れ物が NULL なら長さを 0 にする。
//! - 入れ物が NULL なら終わりの 0 を含む長さを、書ければ含まない長さを返す。BINARY には終わりの 0 が無い。
//! - 入れ物が足りなければ ERROR_MORE_DATA。W は何も書かず (大きさ 0 なら ERROR_INVALID_PARAMETER)、A は入る所まで書く。どこで切れる
//!   かは書式の部分ごとに決まる ([`Pieces`])。長さは入れ物の大きさのままで、Base64 の字が全て入っていれば要る長さ。
//! - CRYPT_STRING_HASHDATA は、データの代わりにその SHA-1 を書く。
//! - CRYPT_STRING_PERCENTESCAPE は BASE64 と見出しの書式の `+`・`/`・`=` を `%2B`・`%2F`・`%3D` にし、BASE64_ANY などでは何も変えない。

use sha1::{Digest, Sha1};

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::crypt32::base64::{self, Alphabet};
use crate::win::crypt32::hex::{self, Columns};
use crate::win::crypt32::{Crypt32, PERCENT_ESCAPE, needs};
use crate::win::encoding::Encoding;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// バイトの列を文字列にする関数。
pub static APIS: [Api; 2] = [
    api!(Crypt32, "CryptBinaryToStringA", binary_to_string_a),
    api!(Crypt32, "CryptBinaryToStringW", binary_to_string_w),
];

/// CRYPT_STRING_NOCRLF。
const NO_CRLF: u32 = 0x4000_0000;
/// CRYPT_STRING_NOCR。
const NO_CR: u32 = 0x8000_0000;
/// CRYPT_STRING_HASHDATA。
const HASH_DATA: u32 = 0x1000_0000;
/// 字の列の始まる位置から数えた、行のバイトの欄の幅。
const BYTES_WIDTH: usize = 51;
/// 一行のバイトの数。
const LINE: usize = 16;

/// 書式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// 見出しの間の Base64 (見出しの名前)。
    Header(&'static [u8]),
    Base64(Alphabet),
    Binary,
    /// 列に並べた十六進。
    Hex(Columns),
    /// 続けて書く十六進。
    HexRaw,
}

/// 書式と旗。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Style {
    form: Form,
    eol: &'static [u8],
    /// `+`・`/`・`=` を百分率の形にするか。
    escaped: bool,
}

/// 旗の語 `flags` の書式。
///
/// # 契約
/// - 拒む: 知らない書式か旗は ERROR_INVALID_PARAMETER、十六進 (HEX_ANY の他) と CRYPT_STRING_PERCENTESCAPE の組は ERROR_INVALID_DATA
/// - 後: 下位の値の書式と、NOCRLF なら空・NOCR なら LF・他は CR LF の行の終わり @kani(crypt_encode_styles) @test(sake::guests cryptenc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (断るか書式を返すだけ)
#[flux_rs::spec(fn(u32) -> Result<Style, WinError>)]
const fn style(flags: u32) -> Result<Style, WinError> {
    let percent = flags & PERCENT_ESCAPE != 0;
    let format = flags & !(NO_CRLF | NO_CR | HASH_DATA | PERCENT_ESCAPE);
    let (form, escaped) = match format {
        0 => (Form::Header(b"CERTIFICATE"), percent),
        1 => (Form::Base64(Alphabet::Standard), percent),
        2 => (Form::Binary, false),
        3 => (Form::Header(b"NEW CERTIFICATE REQUEST"), percent),
        6 | 7 => (Form::Base64(Alphabet::Standard), false),
        8 => (Form::Hex(Columns { address: false, units: false }), false),
        9 => (Form::Header(b"X509 CRL"), percent),
        0xD => (Form::Base64(Alphabet::Url), false),
        4 | 5 | 0xA | 0xB | 0xC if percent => return Err(WinError::INVALID_DATA),
        4 | 5 | 0xA | 0xB => (Form::Hex(Columns { address: format >= 0xA, units: format & 1 != 0 }), false),
        0xC => (Form::HexRaw, false),
        _ => return Err(WinError::INVALID_PARAMETER),
    };
    let eol: &[u8] = match (flags & NO_CRLF, flags & NO_CR) {
        (0, 0) => b"\r\n",
        (0, _) => b"\n",
        _ => b"",
    };
    Ok(Style { form, eol, escaped })
}

/// 入れ物が足りないときの、文字列の部分の切れ方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// 後ろの 0 まで入らなければ一つも書かない。書けば 0 を続ける。
    Whole,
    /// 入る字だけを書き、0 を続けない (Base64 の字)。
    Anywhere,
}

/// 文字列と、その部分の終わりと切れ方。
#[derive(Debug, Default)]
struct Pieces {
    text: Vec<u8>,
    ends: Vec<(usize, Cut)>,
}

impl Pieces {
    /// 部分 `text` を足す。
    ///
    /// # 契約
    /// - 後: 空でなければ文字列の後ろに足し、切れ方を覚えた @test(sake::guests cryptenc::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (足すだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8], Cut))]
    fn push(&mut self, text: &[u8], cut: Cut) {
        if !text.is_empty() {
            self.text.extend(text);
            self.ends.push((self.text.len(), cut));
        }
    }

    /// 足りない大きさ `capacity` の入れ物に書く字 (終わりの 0 も) と、返す長さ。
    ///
    /// # 契約
    /// - 後: 字は `capacity` 個まで。長さは `capacity` か、切れて良い部分が全て入っていれば終わりの 0 を含む長さ @kani(crypt_short_pieces) @test(sake::guests cryptenc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, usize) -> (Vec<u8>, usize))]
    fn short(&self, capacity: usize) -> (Vec<u8>, usize) {
        let mut placed = 0usize;
        let mut ended = false;
        let mut length = capacity;
        for &(end, cut) in &self.ends {
            match cut {
                Cut::Whole if end < capacity => (placed, ended) = (end, true),
                Cut::Whole => break,
                Cut::Anywhere if end <= capacity => {
                    (placed, ended) = (end, false);
                    length = self.text.len().saturating_add(1);
                }
                Cut::Anywhere => {
                    if placed < capacity {
                        (placed, ended) = (capacity, false);
                    }
                    break;
                }
            }
        }
        let mut bytes = self.text.get(..placed).unwrap_or_default().to_vec();
        if ended {
            bytes.push(0);
        }
        (bytes, length)
    }
}

/// `text` の `+`・`/`・`=` を百分率の形にした列。
///
/// # 契約
/// - 後: 三つの字は `%2B`・`%2F`・`%3D`、他はそのまま @test(sake::guests cryptenc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&[u8]) -> Vec<u8>)]
fn percent_escaped(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for unit in text {
        match unit {
            b'+' => out.extend(b"%2B"),
            b'/' => out.extend(b"%2F"),
            b'=' => out.extend(b"%3D"),
            _ => out.push(*unit),
        }
    }
    out
}

/// `data` を書式 `style` で書いた文字列 (終わりの 0 を含まない)。
///
/// # 契約
/// - 後: 書式の文字列と、足りない入れ物での切れ方 @test(sake::guests cryptenc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], Style) -> Pieces)]
fn pieces(data: &[u8], style: Style) -> Pieces {
    let mut out = Pieces::default();
    let base64 = |alphabet| {
        let text = base64::written(data, alphabet, style.eol);
        if style.escaped { percent_escaped(&text) } else { text }
    };
    match style.form {
        Form::Header(name) => {
            out.push(&[b"-----BEGIN ", name, b"-----"].concat(), Cut::Whole);
            out.push(style.eol, Cut::Whole);
            out.push(&base64(Alphabet::Standard), Cut::Anywhere);
            out.push(&[b"-----END ", name, b"-----"].concat(), Cut::Whole);
            out.push(style.eol, Cut::Whole);
        }
        Form::Base64(alphabet) => out.push(&base64(alphabet), Cut::Anywhere),
        Form::Binary => out.push(data, Cut::Whole),
        Form::HexRaw => {
            for byte in data {
                out.push(&hex::digits(*byte), Cut::Whole);
            }
            out.push(style.eol, Cut::Whole);
        }
        Form::Hex(columns) => hex_lines(&mut out, data, columns, style.eol),
    }
    out
}

/// 列に並べた十六進の行を `out` へ足す。
///
/// # 契約
/// - 後: 16 バイトごとの行。8 バイト目の後ろは空白が二つで、番地は 4 桁とタブ、字の列は [`BYTES_WIDTH`] の後ろに見える字と `.`。列の
///   無い書式で行の終わりが空なら、一行に空白一つで続ける @test(sake::guests cryptenc::the_default_host_matches_windows)
/// - 変える: out
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Pieces, &[u8], Columns, &[u8]))]
fn hex_lines(out: &mut Pieces, data: &[u8], columns: Columns, eol: &[u8]) {
    let flat = eol.is_empty() && !columns.address && !columns.units;
    let mut lead = Vec::new();
    for (row, line) in data.chunks(LINE).enumerate() {
        if columns.address {
            lead.extend(format!("{:04x}\t", row.saturating_mul(LINE)).into_bytes());
        } else if flat && row > 0 {
            lead.push(b' ');
        }
        let mut width = 0usize;
        for (at, byte) in line.iter().enumerate() {
            let gap: &[u8] = match at {
                0 => b"",
                8 if !flat => b"  ",
                _ => b" ",
            };
            lead.extend(gap);
            lead.extend(hex::digits(*byte));
            width = width.saturating_add(gap.len()).saturating_add(2);
            out.push(&lead, Cut::Whole);
            lead.clear();
        }
        if columns.units {
            out.push(&vec![b' '; BYTES_WIDTH.saturating_sub(width)], Cut::Whole);
            let shown: Vec<u8> = line.iter().map(|byte| if matches!(byte, b' '..=b'~') { *byte } else { b'.' }).collect();
            out.push(&shown, Cut::Whole);
        }
        // 次の行が在れば、行の終わりはその行の始めと一緒に入るか切れるかする。
        lead.extend(eol);
    }
    out.push(&lead, Cut::Whole);
}

/// `CryptBinaryToStringA(データ, 大きさ, 旗, 入れ物, 長さ)`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`binary_to_string`] の A @test(sake::guests cryptenc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, (Va, u32, u32, u32, Va)) -> Result<Reply, End>)]
fn binary_to_string_a(ctx: &mut Ctx<'_, '_, Crypt32>, args: (Va, u32, u32, u32, Va)) -> Result<Reply, End> {
    binary_to_string(ctx, "CryptBinaryToStringA", Encoding::Ansi, args)
}

/// `CryptBinaryToStringW(データ, 大きさ, 旗, 入れ物, 長さ)`。
///
/// # 契約
/// - 拒む: コードページの文字にならないバイトを文字にするなら `Unsupported`、kome の失敗なら `End`
/// - 後: [`binary_to_string`] の W @test(sake::guests cryptenc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, (Va, u32, u32, u32, Va)) -> Result<Reply, End>)]
fn binary_to_string_w(ctx: &mut Ctx<'_, '_, Crypt32>, args: (Va, u32, u32, u32, Va)) -> Result<Reply, End> {
    binary_to_string(ctx, "CryptBinaryToStringW", Encoding::Wide, args)
}

/// CryptBinaryToString の A と W。
///
/// # 契約
/// - 拒む: W で、コードページの文字にならないバイトを文字にするなら `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭。データ・長さ・入れ物に触れられなければ access violation @test(sake::guests cryptenc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, &str, Encoding, (Va, u32, u32, u32, Va)) -> Result<Reply, End>)]
fn binary_to_string(ctx: &mut Ctx<'_, '_, Crypt32>, api: &'static str, encoding: Encoding, (data, size, flags, text, length): (Va, u32, u32, u32, Va)) -> Result<Reply, End> {
    if data.get() == 0 || size == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let style = match style(flags) {
        Ok(style) => style,
        Err(error) => {
            if text == 0
                && let Err(reply) = ctx.write_or_raise(length, &[0; 4])?
            {
                return Ok(reply);
            }
            return ctx.fail(error, FALSE);
        }
    };
    let at = ctx.at();
    let bytes = match abi::read_vec(ctx.process(), ctx.env(), data, host_len(size)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let made = if flags & HASH_DATA == 0 { pieces(&bytes, style) } else { pieces(&Sha1::digest(&bytes), style) };
    let binary = style.form == Form::Binary;
    let needed = made.text.len().saturating_add(usize::from(!binary));
    if text == 0 {
        return answer(ctx, length, needed, None);
    }
    let capacity = match ctx.read_or_raise::<u32>(length)? {
        Ok(capacity) => host_len(capacity),
        Err(reply) => return Ok(reply),
    };
    if capacity < needed {
        return match encoding {
            Encoding::Wide if capacity == 0 => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
            Encoding::Wide => answer(ctx, length, made.short(capacity).1, Some(WinError::MORE_DATA)),
            Encoding::Ansi => {
                let (bytes, count) = made.short(capacity);
                match ctx.write_or_raise(Va::new(text), &bytes)? {
                    Ok(()) => answer(ctx, length, count, Some(WinError::MORE_DATA)),
                    Err(reply) => Ok(reply),
                }
            }
        };
    }
    let count = made.text.len();
    let mut out = made.text;
    if !binary {
        out.push(0);
    }
    // 旗の無い W の BINARY は、データのバイトをそのまま写す。
    if encoding == Encoding::Wide && !(binary && flags & (HASH_DATA | PERCENT_ESCAPE) == 0) {
        out = needs::widened(ctx, api, &out)?.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    }
    match ctx.write_or_raise(Va::new(text), &out)? {
        Ok(()) => answer(ctx, length, count, None),
        Err(reply) => Ok(reply),
    }
}

/// 長さ `count` を `length` へ書き、`error` があれば FALSE とそのエラー、無ければ TRUE を返す。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない長さとスレッド環境へ書けないときは `End`
/// - 後: 触れられない `length` は access violation、他は長さを書いた答え @test(sake::guests cryptenc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長さを書いた後で止まる
///
/// 篩型で絞らない: 長さはどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Crypt32>, Va, usize, Option<WinError>) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Crypt32>, length: Va, count: usize, error: Option<WinError>) -> Result<Reply, End> {
    let count = u32::try_from(count).map_err(|_| End::Limit(kome::Resource::HostMemory))?;
    if let Err(reply) = ctx.write_or_raise(length, &count.to_le_bytes())? {
        return Ok(reply);
    }
    match error {
        Some(error) => ctx.fail(error, FALSE),
        None => Ok(Reply::Return(TRUE)),
    }
}
