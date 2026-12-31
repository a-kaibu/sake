//! 一つの文字列をまとめて測る ScriptStringAnalyse と、その結果 (SCRIPT_STRING_ANALYSIS) を読む関数。
//!
//! 結果の番地は、ゲストの読む寸法と文字の数と切れ目を置いたヒープのブロックで、残りは [`Analysed`] に持つ。
//! 答えは Windows 実機 (guest/uspstr.golden) で測った。

use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::portable::TabDefAt;
use sake_winapi::args::Hdc;
use sake_winapi::step::Answer;
use sake_winapi::step::Halt;
use sake_gdi32_core::logfont::Font;
use sake_gdi32_core::shaping;
use crate::cases::Usp10Case;
use crate::Uniscribe;
use crate::refused;
use crate::cleared;
use sake_usp10_core::places::{Kept, Width};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_usp10_core::itemize::{Mode, divided, mode_of};
use sake_usp10_core::justify::justified;
use sake_usp10_core::kinds::breaks;
use sake_usp10_core::string::{Fit, fitted};

mod reads;
pub(crate) use reads::run_of;
pub use reads::{
    script_string_cp_to_x, script_string_free, script_string_get_logical_widths, script_string_log_attr, script_string_out_chars,
    script_string_size, script_string_x_to_cp,
};

use crate::cache::lasting_cell;
use crate::itemize::settings;
use crate::justify::weights_of;
use crate::memory::{read_text_bytes, read_units, store_bytes, write_slot};
use crate::script::{E_INVALIDARG, S_OK};
use crate::shape::{E_PENDING, placed, shaped};

sake_winapi::word_args! {
    u32, std::convert::identity;
    /// ScriptStringAnalyse の文字の数。
    StringUnits,
    /// ScriptStringAnalyse のグリフを置ける数。
    StringRoom,
    /// ScriptStringAnalyse の文字集合。
    Charset,
    /// ScriptStringAnalyse の印。
    StringFlags,
    /// ScriptStringAnalyse の収める幅。
    StringWidth,
    /// SCRIPT_STRING_ANALYSIS の番地。
    StringHandle,
}
sake_winapi::portable_low!(StringUnits, StringRoom, Charset, StringFlags, StringWidth);
sake_winapi::portable_address!(StringHandle);

/// SSA_PASSWORD: 最初の文字を文字の数だけ並べる。
const PASSWORD: u32 = 1;
/// SSA_CLIP: 幅に収まる文字だけを残す。
const CLIP: u32 = 4;
/// SSA_FIT: 幅に合わせて割り振る。
const FIT: u32 = 8;
/// SSA_DZWG: 幅の無いグリフ。
const DZWG: u32 = 0x10;
/// SSA_FALLBACK: 書体に無い字を別の書体で描く。
const FALLBACK: u32 = 0x20;
/// SSA_BREAK: 切れ目を求める。
const BREAK: u32 = 0x40;
/// SSA_GLYPHS: グリフと幅を求める。
const GLYPHS: u32 = 0x80;
/// SSA_LINK: 書体に無い字を結んだ書体で描く。
const LINK: u32 = 0x1000;
/// SSA_FULLMEASURE: 幅に収まる文字の数を答える。
const FULL_MEASURE: u32 = 0x400_0000;

/// ブロックの中の、文字の数の位置。
const CHARS_AT: u32 = 8;
/// ブロックの中の、切れ目の並びの位置。
const BREAKS_AT: u32 = 12;

/// E_FAIL。
pub(crate) const E_FAIL: u32 = 0x8000_4005;

/// 一つの部分のグリフ。
#[derive(Clone, Debug, Save)]
pub(crate) struct Part {
    /// 最初の文字の番号。
    at: usize,
    /// 描くときの種類の番号。書体に数字の無い数字の部分は 0。
    pub(crate) script: u16,
    /// グリフの番号 (文字と同じ数)。
    pub(crate) glyphs: Vec<u16>,
}

/// グリフを求めた文字列。
#[derive(Clone, Debug, Save)]
pub(crate) struct Run {
    /// 残した部分。
    pub(crate) parts: Vec<Part>,
    /// 残した文字の幅。
    pub(crate) widths: Vec<i32>,
    /// 幅を余らせた切り詰めが部分の境目で終わったときの、残さなかった最初の部分の文字ごとの幅。Windows はこの部分の番号に、文字列の始めの文字の幅で答える。
    dropped: Vec<i32>,
    /// 測った DC (ScriptStringOut はここへ描く)。
    pub(crate) dc: u32,
    /// 行の高さ (測った書体の tmHeight)。
    pub(crate) height: i32,
}

/// ScriptStringAnalyse の結果。
#[derive(Clone, Debug, Save)]
pub(crate) struct Analysed {
    /// グリフ (SSA_GLYPHS のときだけ)。
    run: Option<Run>,
    /// 切れ目の並びがあるか。
    broken: bool,
    /// ScriptStringXtoCP が断ったことがあるか (Windows は手放すときに E_FAIL を答える)。
    refused: bool,
}

/// 幅の求め方の引数。
#[derive(Clone, Copy, Debug)]
struct Request {
    /// 測る DC。
    dc: u32,
    /// ScriptStringAnalyse の印。
    flags: u32,
    /// 収める幅。
    width: i32,
}

/// 測った文字列。
struct Measured {
    /// 残した部分。
    parts: Vec<Part>,
    /// 残した文字の幅。
    widths: Vec<i32>,
    /// [`Run`] の `dropped`。
    dropped: Vec<i32>,
    /// 全体の幅。
    size: i32,
    /// pcOutChars の答え。
    chars: usize,
}

impl Request {
    /// 書体 `font` で、文字列 `units` を測る。
    ///
    /// # 契約
    /// - 拒む: 測っていない文字、グリフを引けない書体、書体に無い字を別の書体で描く頼み、溢れる幅なら `Halt`
    /// - 後: 部分ごとのグリフと、文字ごとの幅。書体に数字の無い数字の部分は、種類 0 の部分として扱う。SSA_CLIP は幅に収まる文字だけを残し (幅を使い切った後に始まる部分は、幅の無い文字も残さない)、SSA_FIT は残した文字の幅を割り振る。寸法は割り振る前の幅の和。幅は書体の SCRIPT_CACHE に覚える @test(sake::guests uspstr::the_default_host_matches_windows)
    /// - 失敗: 変えうる view — 途中まで幅を覚えて止まる
    fn measured(self, view: &mut dyn Uniscribe, font: &Font, units: &[u16], mode: Mode) -> Result<Measured, Halt> {
        let items = divided(units, mode).ok_or(refused(Usp10Case::UnmeasuredCharacter))?;
        let cell = lasting_cell(view, font)?;
        let ends = items.iter().skip(1).map(|item| item.at).chain([units.len()]);
        let (mut parts, mut visible, mut widths) = (Vec::new(), Vec::new(), Vec::new());
        for (item, end) in items.iter().zip(ends) {
            let text = units.get(item.at..end).ok_or(refused(Usp10Case::TooWide))?;
            let (found, script) = match shaped(view, font, text, u16::from(item.script))? {
                Some(found) => (found, u16::from(item.script)),
                None => (shaped(view, font, text, 0)?.ok_or(refused(Usp10Case::UnmeasuredCharacter))?, 0),
            };
            if self.flags & (FALLBACK | LINK) != 0 && found.glyphs.contains(&0) {
                return Err(refused(Usp10Case::FallbackFont));
            }
            widths.extend(placed(view, self.dc, cell, &found.glyphs, &found.visible)?.steps);
            visible.extend(found.visible);
            parts.push(Part { at: item.at, script, glyphs: found.glyphs });
        }
        let starts: Vec<usize> = parts.iter().map(|part| part.at).collect();
        let Fit { chars: fit, inside, mut size } = fitted(&widths, &starts, self.width).ok_or(refused(Usp10Case::TooWide))?;
        let mut next = 0usize;
        if self.flags & CLIP != 0 {
            size = inside;
            next = parts.iter().find(|part| fit != 0 && size < self.width && part.at == fit).map(|part| part.glyphs.len()).absent(Absent::NotFound, 0);
            widths.truncate(fit);
            visible.truncate(fit);
            parts.retain(|part| part.at < fit);
            for part in &mut parts {
                part.glyphs.truncate(Kept(fit).room_from(part.at));
            }
        }
        if self.flags & FIT != 0 {
            widths = justified(&weights_of(&visible)?, &widths, Width { room: self.width, used: size }.slack());
        }
        let dropped = widths.iter().copied().take(next).collect();
        let chars = if self.flags & (CLIP | FULL_MEASURE) == 0 { units.len() } else { fit };
        Ok(Measured { parts, widths, dropped, size, chars })
    }
}

/// ScriptStringAnalyse の文字列。
///
/// # 契約
/// - 拒む: Unicode (-1) と ANSI_CHARSET (0) の他の文字集合、ASCII の外のバイト、読めない文字列なら `Refused`
/// - 後: UTF-16 の文字。SSA_PASSWORD なら最初の文字を `count` 個 @test(sake::guests uspstr::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる
fn units_of(view: &mut dyn Uniscribe, text: u32, count: u32, charset: u32, flags: u32) -> Result<Vec<u16>, Halt> {
    let mut units = match charset {
        u32::MAX => read_units(view, text, count)?,
        0 => {
            let bytes = read_text_bytes(view, text, count)?;
            if !bytes.is_ascii() {
                return Err(refused(Usp10Case::OtherCharset));
            }
            bytes.into_iter().map(u16::from).collect()
        }
        _ => return Err(refused(Usp10Case::OtherCharset)),
    };
    if flags & PASSWORD != 0 {
        let first = units.first().copied().absent(Absent::Empty, 0);
        units.fill(first);
    }
    Ok(units)
}

/// ScriptStringAnalyse: 文字列をまとめて区切り、グリフと幅と切れ目を求める。
///
/// # 契約
/// - 拒む: 読めない引数、測っていない印と文字集合と進みと並び、グリフも切れ目も頼まない印、測っていない文字、フォントの分からない DC、[`Request::measured`] の拒むもの、書けない出力先なら `Refused`
/// - 後: NULL の出力先は E_INVALIDARG で最後のエラーを変えない。他は最後のエラーを 0 にして、断るとき出力先に NULL を書く: グリフを頼んで DC が NULL なら E_PENDING、NULL の文字列と 1 より少ない文字は E_INVALIDARG、文字より少ないグリフは E_FAIL。他は結果の番地を書いて S_OK @test(sake::guests uspstr::the_default_host_matches_windows)
pub fn script_string_analyse(
    view: &mut dyn Uniscribe,
    (dc, text, StringUnits(count), StringRoom(room), Charset(charset), StringFlags(flags), StringWidth(width), control, state, steps, tabs, class, out): (Hdc, Va, StringUnits, StringRoom, Charset, StringFlags, StringWidth, Va, Va, Va, TabDefAt, Va, WordOut),
) -> Result<Answer, Halt> {
    let dc = dc.0;
    if out.at().get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if flags & !(PASSWORD | CLIP | FIT | DZWG | FALLBACK | BREAK | GLYPHS | LINK | FULL_MEASURE) != 0 || flags & (GLYPHS | BREAK) == 0 {
        return Err(refused(Usp10Case::OtherStringFlags));
    }
    if steps.get() != 0 || tabs.at().get() != 0 || class.get() != 0 {
        return Err(refused(Usp10Case::OtherStringLayout));
    }
    write_slot(view, out, 0)?;
    let glyphs = flags & GLYPHS != 0;
    if text.get() == 0 || count.cast_signed() <= 0 {
        return Ok(cleared(E_INVALIDARG));
    }
    if glyphs && dc == 0 {
        return Ok(cleared(E_PENDING));
    }
    if glyphs && room < count {
        return Ok(cleared(E_FAIL));
    }
    let units = units_of(view, text.get(), count, charset, flags)?;
    let mode = match settings(view, control, state)? {
        Some((control, state)) => mode_of(&units, control, state),
        None => Mode::Plain,
    };
    let attributes = if flags & BREAK == 0 { Vec::new() } else { breaks(&units).ok_or(refused(Usp10Case::UnmeasuredCharacter))? };
    let (mut head, mut run) = ([0u32; 3], None);
    if glyphs {
        let font = shaping::font(view.fonts(), dc).ok_or(refused(Usp10Case::UnknownFont))?;
        let height = shaping::height(view.fonts(), &font)?;
        let found = Request { dc, flags, width: width.cast_signed() }.measured(view, &font, &units, mode)?;
        let chars = u32::try_from(found.chars).map_err(|_| refused(Usp10Case::TooWide))?;
        head = [found.size.cast_unsigned(), height.cast_unsigned(), chars];
        run = Some(Run { parts: found.parts, widths: found.widths, dropped: found.dropped, dc, height });
    }
    let mut bytes: Vec<u8> = head.iter().flat_map(|word| word.to_le_bytes()).collect();
    bytes.extend(&attributes);
    let size = u32::try_from(bytes.len()).map_err(|_| refused(Usp10Case::TooWide))?;
    let block = view.take(size)?.ok_or(refused(Usp10Case::StringsRunOut))?;
    store_bytes(view, block, &bytes)?;
    write_slot(view, out, block)?;
    view.own_mut().strings.insert(block, Analysed { run, broken: flags & BREAK != 0, refused: false });
    Ok(cleared(S_OK))
}
