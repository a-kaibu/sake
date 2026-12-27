//! user32 の SystemParametersInfoA と SystemParametersInfoW。
//!
//! 全て Windows 実機 (guest/spi.golden、1252 の CI の画面) で測った。単純な操作の答え・最後のエラー・書くバイトと
//! 構造の中身の表は build.rs が guest/spi.golden から作る (build/spi.rs)。測った規則:
//! - プロセスで最初の SystemParametersInfoA は最後のエラーを 0 にする。この準備は GetSystemMetrics の最初の呼び出しと共にする
//!   (guest/spifirst.c。吉里吉里2 と同じ前置きで先に GetSystemMetrics を呼べば 0 にしない、guest/spi.c)。最初の
//!   SPI_GETNONCLIENTMETRICS も 0 にし、これは最初の SM_CXSIZE と同じ準備 ([`super::frame::MetricsOnce`])。
//! - SPI_GETNONCLIENTMETRICS は uiParam を見ず、cbSize 344 と 340 (iPaddedBorderWidth の無い形) の中身を書く。cbSize が
//!   0 か 100 か、出力先が NULL なら何も書かず、最後のエラーを変えずに FALSE。
//! - SPI_GETICONTITLELOGFONT は uiParam 0 でも 60 でも LOGFONTA を書く。
//! - 無い操作 (0x7FFF) と 0x78・0x7A・0x7C は ERROR_CALL_NOT_IMPLEMENTED、0x5C は ERROR_INVALID_PARAMETER で FALSE。
//!   0x12 は 0 を書いて ERROR_INVALID_SPI_VALUE で FALSE。
//! - SPI_GETANIMATION (guest/spianim.c) は cbSize 8 と uiParam 8 だけ ANIMATIONINFO を書いて TRUE。cbSize 8 で uiParam が他
//!   (Delphi の VCL の 0 など) なら iMinAnimate を 0 にして FALSE、cbSize が他か出力先が NULL なら何も書かずに FALSE。どれも
//!   最後のエラーを変えない。
//! - 読む操作に fWinIni (SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) を付けると、同じ値を書いて最後のエラーを変えずに FALSE。
//! - スクリーンセーバーの設定 (guest/spisaver.golden、[`saver`]) は他と違う。SPI_GETSCREENSAVEACTIVE はどの fWinIni でも TRUE。
//!   SPI_SETSCREENSAVEACTIVE は受けて TRUE を返すが、スクリーンセーバーの選ばれていない機械では読む値は 0 のまま変わらず、
//!   SPIF_SENDCHANGE を付けても呼んだスレッドのウィンドウに WM_SETTINGCHANGE は届かない。
//! - SystemParametersInfoW (guest/spiw.c・spifirstw.c・spiworkw.c) は A 版と同じ形で、違うのは LOGFONTW を含む構造 (NONCLIENTMETRICSW は
//!   504 と 500 を受け、344 は断る) と、操作 0x6E の答え (0) だけ。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};
use sake_num::Clamped;
use sake::win::args::{Flags, Number};
use std::borrow::Cow;

use sake::run::Screen;
use sake_user32_core::cascade::{Area, Extent};
use sake_user32_core::metrics::{Layout, Sizing, sizing};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use crate::Encoding;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use super::accesskeys::{self, Access};
use super::frame::{Borders, Once};
use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake::win::error::{Side, WinError};
use sake::win::{Reply, state};

/// SystemParametersInfoA と SystemParametersInfoW。
pub static APIS: [Api; 2] = [
    row!(User32, "SystemParametersInfoA", system_parameters_info_a, crate::frame::FirstUse::SharesMetrics, loads Metrics),
    row!(User32, "SystemParametersInfoW", system_parameters_info_w, crate::frame::FirstUse::SharesMetrics, loads Metrics),
];

/// 呼ばれた版の名前 (理由の報告に使う)。
///
/// 篩型で絞らない: 決まった名前を返すだけ
const fn api_name(encoding: Encoding) -> &'static str {
    match encoding {
        Encoding::Ansi => "SystemParametersInfoA",
        Encoding::Wide => "SystemParametersInfoW",
    }
}

/// 単純な操作の測った結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Simple {
    /// 操作 (SPI_GET*)。
    action: u32,
    /// TRUE を返すか。
    ok: bool,
    /// 最後のエラー (`None` は変えない)。
    error: Option<WinError>,
    /// 出力先の先頭から書く語。
    words: &'static [u32],
}

include!(concat!(env!("OUT_DIR"), "/spi_table.rs"));

/// SPI_GETICONTITLELOGFONT。
const ICON_TITLE_LOGFONT: u32 = 0x1F;
/// SPI_GETWORKAREA。
const WORK_AREA: u32 = 0x30;

/// 1280x720 の画面の作業の領域 (guest/screenhd.golden の work)。
const HD_WORK_AREA: [u32; 4] = [0, 0, 1280, 672];
/// 800x600 の画面の作業の領域 (guest/screen800.golden の work)。
const SVGA_WORK_AREA: [u32; 4] = [0, 0, 800, 552];

/// 画面 `screen` の作業の領域の語 (SPI_GETWORKAREA の測った RECT)。
///
/// # 契約
/// - 拒む: 表に SPI_GETWORKAREA の行が無ければ `None`
/// - 後: 測った 4 語 @test(the_spi_scenario_translated_matches_windows) @test(sake::guests screenhd::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画面の種類ごとに決まった値を返すだけ
fn work_words(screen: Screen) -> Option<&'static [u32]> {
    match screen {
        Screen::Xga => Some(SPI_SIMPLE.iter().find(|simple| simple.action == WORK_AREA)?.words),
        Screen::Svga => Some(&SVGA_WORK_AREA),
        Screen::Hd => Some(&HD_WORK_AREA),
        // 640x480 の作業の領域は測っていない。
        Screen::Vga => None,
    }
}

/// 画面 `screen` の作業の領域 (GetMonitorInfoA の rcWork も同じ)。
///
/// # 契約
/// - 拒む: 測った語が 4 つでなければ `None`
/// - 後: [`work_words`] の RECT @test(the_monitors_scenario_translated_matches_windows)
pub(crate) fn work_area(screen: Screen) -> Option<super::Rect> {
    let words = work_words(screen)?;
    if words.len() != 4 {
        return None;
    }
    let word = |at: usize| words.get(at).map(|word| word.cast_signed());
    Some(super::Rect { left: word(0)?, top: word(1)?, right: word(2)?, bottom: word(3)? })
}
/// 画面 `screen` と作業の領域の大きさ ([`work_area`] の無い画面は `None`)。
pub(crate) fn area(screen: Screen) -> Option<Area> {
    let work = work_area(screen)?;
    let (width, height) = screen.size();
    Some(Area { screen: Extent { width, height }, work: Extent { width: work.right.saturating_sub(work.left), height: work.bottom.saturating_sub(work.top) } })
}

/// SPI_GETNONCLIENTMETRICS。
const NONCLIENT: u32 = 0x29;
/// SPI_GETMINIMIZEDMETRICS。
const MINIMIZED: u32 = 0x2B;
/// SPI_GETICONMETRICS。
const ICON: u32 = 0x2D;
/// SPI_GETANIMATION。
const ANIMATION: u32 = 0x48;
/// NONCLIENTMETRICSA の今の大きさ (W 版はこれを断る)。
const NONCLIENT_METRICS_A_SIZE: u32 = 344;

/// 操作の答え: 出力先の `offset` バイト目から書く語と、成否と最後のエラー。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Answer {
    pub(super) offset: u32,
    pub(super) words: Cow<'static, [u32]>,
    pub(super) ok: bool,
    pub(super) error: Option<WinError>,
}

/// 書かずに最後のエラーを変えない FALSE。
const REFUSED: Answer = Answer { offset: 0, words: Cow::Borrowed(&[]), ok: false, error: None };

/// cbSize で始まる構造を書く答え (cbSize の後ろから)。
fn sized(words: &'static [u32]) -> Answer {
    Answer { offset: 4, words: Cow::Borrowed(words.get(1..).absent(Absent::PastEnd, &[])), ok: true, error: None }
}

/// 出力先の最初の 4 バイト (cbSize)。
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Va) -> Result<u32, End>)]
fn read_size(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, out: Va) -> Result<u32, End> {
    match ctx.read_or_raise::<[u8; 4]>(out)? {
        Ok(bytes) => Ok(u32::from_le_bytes(bytes)),
        Err(_) => Err(unsupported(api_name(encoding), User32Case::UnreadableStructOut)),
    }
}

/// cbSize と uiParam が構造の大きさの、決まった大きさの構造の答え。
///
/// # 契約
/// - 拒む: uiParam か cbSize が `words` の大きさでないか、読めない出力先なら `End`
/// - 後: [`sized`] の答え @test(the_spi_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — cbSize を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Request, &[u32]) -> Result<Answer, End>)]
fn fixed(ctx: &mut Ctx<'_, '_, User>, request: Request, words: &'static [u32]) -> Result<Answer, End> {
    let Request { encoding, param, out, .. } = request;
    let size = u32::clamped(words.len().saturating_mul(4));
    if param != size || read_size(ctx, encoding, out)? != size {
        return Err(unsupported(api_name(encoding), User32Case::UnmeasuredStructParam));
    }
    Ok(sized(words))
}

/// キー操作の補助の設定の操作の答え。
///
/// # 契約
/// - 拒む: NULL か読めない構造、構造より大きいのが uiParam と cbSize の片方だけの読む操作なら `End`
/// - 後: 読む操作は [`AccessKeys::read`](accesskeys::AccessKeys::read) の答え、書く操作は [`accesskeys::fits`] なら構造の cbSize の後の語を覚えて TRUE、違えば何も変えず FALSE (最後のエラーは変えない) @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests spikeys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 構造を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Access, Request) -> Result<Answer, End>)]
fn access_keys(ctx: &mut Ctx<'_, '_, User>, access: Access, request: Request) -> Result<Answer, End> {
    let Request { encoding, param, out, .. } = request;
    let api = api_name(encoding);
    let (Access::Get(kind) | Access::Set(kind)) = access;
    if out.get() == 0 {
        return Err(unsupported(api, User32Case::UnmeasuredStructCall));
    }
    let size = read_size(ctx, encoding, out)?;
    match access {
        Access::Get(_) => ctx.dll().access.read(kind, param, size).ok_or(unsupported(api, User32Case::UnmeasuredStructParam)),
        Access::Set(_) if !accesskeys::fits(kind, param, size) => Ok(Answer { offset: 0, words: Cow::Borrowed(&[]), ok: false, error: None }),
        Access::Set(_) => {
            let mut words = Vec::new();
            for at in 1..=ctx.dll().access.words(kind).len() {
                let offset = u32::try_from(at.saturating_mul(4)).map_err(|_| sake::win::state("補助の設定の大きさ"))?;
                words.push(read_size(ctx, encoding, out.wrapping_add(offset))?);
            }
            for (slot, word) in ctx.dll_mut().access.words_mut(kind).iter_mut().zip(words) {
                *slot = word;
            }
            Ok(Answer { offset: 0, words: Cow::Borrowed(&[]), ok: true, error: None })
        }
    }
}

/// SPI_GETSCREENSAVEACTIVE。
const SAVER_GET: u32 = 0x10;
/// SPI_SETSCREENSAVEACTIVE。
const SAVER_SET: u32 = 0x11;
/// SPIF_SENDCHANGE。
const SEND_CHANGE: u32 = 2;
/// SPI_GETSCREENSAVEACTIVE で測った fWinIni の最も大きい値 (SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)。
const SAVER_GET_FLAGS: u32 = 3;
/// SPI_SETSCREENSAVEACTIVE で測った、BOOL でない uiParam。
const SAVER_NOT_BOOL: u32 = 5;

/// スクリーンセーバーの設定の操作の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Saver {
    /// 今の設定を書いて TRUE。
    Read,
    /// 書く先が無い: 最後のエラーを ERROR_NOACCESS にして FALSE。
    NoPlace,
    /// 変える求めを受けて TRUE。
    Accepted,
    /// 変える求めを断って FALSE。
    Refused,
}

/// SystemParametersInfoA(`action`, `param`, 出力先 (`null` なら NULL), `flags`) の、スクリーンセーバーの設定としての結果。
///
/// # 契約
/// - 拒む: 読む操作の 0 でない uiParam、3 を超える fWinIni、NULL の出力先と 0 でない fWinIni の組、変える操作の SPIF_UPDATEINIFILE (利用者の設定をレジストリに書く) と、0・1・5 でない uiParam (測っていない) は、その場合
/// - 後: 他の操作なら `None`。読む操作は [`Saver::Read`] か (NULL なら) [`Saver::NoPlace`]、変える操作は uiParam が 0 か 1 なら [`Saver::Accepted`]、5 なら [`Saver::Refused`] (出力先は見ない) @test(sake::guests spisaver::the_default_host_matches_windows) @kani(user_saver)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
pub(crate) const fn saver(action: u32, param: u32, null: bool, flags: u32) -> Result<Option<Saver>, User32Case> {
    match action {
        SAVER_GET if param != 0 => Err(User32Case::UnmeasuredUiParam),
        SAVER_GET if flags > SAVER_GET_FLAGS || (null && flags != 0) => Err(User32Case::UnmeasuredWinIni),
        SAVER_GET => Ok(Some(if null { Saver::NoPlace } else { Saver::Read })),
        SAVER_SET if flags & !SEND_CHANGE != 0 => Err(User32Case::UnmeasuredWinIni),
        SAVER_SET => match param {
            0 | 1 => Ok(Some(Saver::Accepted)),
            SAVER_NOT_BOOL => Ok(Some(Saver::Refused)),
            _ => Err(User32Case::UnmeasuredUiParam),
        },
        _ => Ok(None),
    }
}

/// スクリーンセーバーの設定の結果 `saver` の答え。
///
/// # 契約
/// - 拒む: 表に SPI_GETSCREENSAVEACTIVE の行が無いか、kome の失敗なら `End`
/// - 後: 読めば表の今の設定の語を書く TRUE、書く先が無ければ触れられなかったバッファのエラーの FALSE、変えれば何も書かず最後のエラーを変えない成否 @test(sake::guests spisaver::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く先を確かめる途中で止まる
fn saver_answer(ctx: &mut Ctx<'_, '_, User>, saver: Saver) -> Result<Answer, End> {
    let quiet = |ok, error| Answer { offset: 0, words: Cow::Borrowed(&[]), ok, error };
    match saver {
        Saver::Read => {
            let row = SPI_SIMPLE.iter().find(|simple| simple.action == SAVER_GET).ok_or(state("SPI_GETSCREENSAVEACTIVE の行が無い"))?;
            Ok(Answer { offset: 0, words: Cow::Borrowed(row.words), ok: true, error: None })
        }
        Saver::NoPlace => {
            let written = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(0), &[0; 4]).or_fault()?;
            Ok(quiet(false, written.err().map(|fault| WinError::of_buffer(fault, Side::Out))))
        }
        Saver::Accepted => Ok(quiet(true, None)),
        Saver::Refused => Ok(quiet(false, None)),
    }
}

/// fWinIni `flags` を付けた読む操作の答え。
///
/// # 契約
/// - 拒む: [`answer`] の拒むもの、測っていない 0 でない fWinIni、失敗する操作の 0 でない fWinIni なら `End`
/// - 後: [`answer`] の答え。fWinIni が 0 でなければ成否だけを測ったものに替える @test(the_spi_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — cbSize を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Request) -> Result<Answer, End>)]
fn flagged(ctx: &mut Ctx<'_, '_, User>, request: Request) -> Result<Answer, End> {
    let Request { encoding, action, flags, .. } = request;
    let api = api_name(encoding);
    let mut answer = answer(ctx, request)?;
    if flags != 0 {
        let Some(&(_, _, ok)) = SPI_FLAGS.iter().find(|&&(measured, value, _)| measured == action && value == flags) else {
            return Err(unsupported(api, User32Case::UnmeasuredWinIni));
        };
        if answer.error.is_some() || !answer.ok {
            return Err(unsupported(api, User32Case::NonzeroWinIniOnFailure));
        }
        answer.ok = ok;
    }
    Ok(answer)
}

/// SPI_GETANIMATION の答えの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AnimationShape {
    /// ANIMATIONINFO を書いて TRUE。
    Filled,
    /// iMinAnimate を 0 にして、最後のエラーを変えずに FALSE。
    Zeroed,
    /// 何も書かず、最後のエラーを変えずに FALSE。
    Refused,
}

/// SPI_GETANIMATION の uiParam `param` と cbSize `size` の答えの形 (Windows 実機 guest/spianim.golden。Delphi の VCL は
/// uiParam 0 で呼ぶ)。
///
/// # 契約
/// - 後: cbSize が 8 でなければ Refused、8 で uiParam も 8 なら Filled、8 で uiParam が他なら Zeroed @test(sake::guests spianim::the_default_host_matches_windows) @kani(user_animation_shape)
///
/// 篩型で絞らない: uiParam と cbSize はどの値でも (比べるだけ)
#[must_use]
pub(crate) const fn animation_shape(param: u32, size: u32) -> AnimationShape {
    const ANIMATION_INFO_LEN: u32 = 8;
    match (size == ANIMATION_INFO_LEN, param == ANIMATION_INFO_LEN) {
        (false, _) => AnimationShape::Refused,
        (true, true) => AnimationShape::Filled,
        (true, false) => AnimationShape::Zeroed,
    }
}

/// 操作の答えを決める。
///
/// # 契約
/// - 拒む: 測っていない操作・uiParam・cbSize・NULL の出力先、読めない出力先なら `End`
/// - 後: モジュールの説明の規則の答え @test(the_spi_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — cbSize を読む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Request) -> Result<Answer, End>)]
fn answer(ctx: &mut Ctx<'_, '_, User>, request: Request) -> Result<Answer, End> {
    let Request { encoding, action, param, out, .. } = request;
    let api = api_name(encoding);
    if let Some(access) = accesskeys::action(action) {
        return access_keys(ctx, access, request);
    }
    match action {
        NONCLIENT | ANIMATION if out.get() == 0 => Ok(REFUSED),
        NONCLIENT => nonclient_metrics(ctx, encoding, out),
        ICON_TITLE_LOGFONT if out.get() != 0 && (param == 0 || param == structures(encoding).font_size) => Ok(Answer { offset: 0, words: Cow::Borrowed(structures(encoding).icon_title_font), ok: true, error: None }),
        ICON if out.get() != 0 => fixed(ctx, request, structures(encoding).icon_metrics),
        MINIMIZED if out.get() != 0 => fixed(ctx, request, &MINIMIZED_METRICS),
        ANIMATION => Ok(match animation_shape(param, read_size(ctx, encoding, out)?) {
            AnimationShape::Filled => sized(&ANIMATION_INFO),
            AnimationShape::Zeroed => Answer { offset: 4, words: Cow::Borrowed(&[0]), ok: false, error: None },
            AnimationShape::Refused => REFUSED,
        }),
        ICON_TITLE_LOGFONT | ICON | MINIMIZED => Err(unsupported(api, User32Case::UnmeasuredStructCall)),
        _ => {
            let Some(simple) = SPI_SIMPLE.iter().find(|simple| simple.action == action) else {
                return Err(unsupported(api, User32Case::UnmeasuredAction));
            };
            if param != 0 && !SPI_PARAMS.contains(&(action, param)) {
                return Err(unsupported(api, User32Case::UnmeasuredUiParam));
            }
            if out.get() == 0 {
                let Some(&(_, error)) = SPI_NULLS.iter().find(|(measured, _)| *measured == action) else {
                    return Err(unsupported(api, User32Case::UnmeasuredNullOut));
                };
                return Ok(Answer { offset: 0, words: Cow::Borrowed(&[]), ok: false, error: Some(error) });
            }
            let measured = match encoding {
                Encoding::Ansi => simple.words,
                Encoding::Wide => SPI_WIDE.iter().find(|(wide, _)| *wide == action).map(|&(_, words)| words).absent(Absent::NotFound, simple.words),
            };
            let words = if action == WORK_AREA { work_words(ctx.dll().desktop.screen()).absent(Absent::Declined, measured) } else { measured };
            Ok(Answer { offset: 0, words: Cow::Borrowed(words), ok: simple.ok, error: simple.error })
        }
    }
}

/// NONCLIENTMETRICS と、A 版と W 版で違う大きさの構造。
struct Structures {
    /// 今の NONCLIENTMETRICS の中身 (cbSize を含む)。
    nonclient: &'static [u32],
    /// LOGFONT の大きさ (バイト)。
    font_size: u32,
    /// SPI_GETICONTITLELOGFONT の中身。
    icon_title_font: &'static [u32],
    /// ICONMETRICS の中身 (cbSize を含む)。
    icon_metrics: &'static [u32],
}

/// 版ごとの構造。
///
/// # 契約
/// - 後: A 版は guest/spi.golden、W 版は guest/spiw.golden の構造 @test(sake::guests spiw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 決まった表を返すだけ
const fn structures(encoding: Encoding) -> Structures {
    match encoding {
        Encoding::Ansi => Structures { nonclient: &NONCLIENT_METRICS, font_size: 60, icon_title_font: &ICON_TITLE_FONT, icon_metrics: &ICON_METRICS },
        Encoding::Wide => Structures { nonclient: &NONCLIENT_METRICS_W, font_size: 92, icon_title_font: &ICON_TITLE_FONT_W, icon_metrics: &ICON_METRICS_W },
    }
}

/// SPI_GETNONCLIENTMETRICS の答え。
///
/// # 契約
/// - 拒む: [`sizing`] が測っていないとする cbSize と、読めない出力先なら `End`
/// - 後: 受ける大きさなら cbSize の後の中身を書いて TRUE。枠の幅は実行ファイルの版の値 @test(sake::guests spiw::the_default_host_matches_windows) @test(the_spi_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — cbSize を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Va) -> Result<Answer, End>)]
fn nonclient_metrics(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, out: Va) -> Result<Answer, End> {
    let api = api_name(encoding);
    let size = read_size(ctx, encoding, out)?;
    let measured = structures(encoding).nonclient;
    let also_refused = match encoding {
        Encoding::Ansi => None,
        Encoding::Wide => Some(NONCLIENT_METRICS_A_SIZE),
    };
    let layout = Layout { words: u32::clamped(measured.len()), also_refused };
    match sizing(size, layout) {
        Sizing::Words(count) => {
            let mut words = measured.to_vec();
            let border = words.get(1).copied().ok_or(state("NONCLIENTMETRICS の枠の語"))?;
            let padded = words.last().copied().ok_or(state("NONCLIENTMETRICS の余白の語"))?;
            let Borders { border, padded } = super::frame::era(api, ctx.core())?.nonclient(Borders { border, padded });
            *words.get_mut(1).ok_or(state("NONCLIENTMETRICS の枠の語"))? = border;
            *words.last_mut().ok_or(state("NONCLIENTMETRICS の余白の語"))? = padded;
            let body = words.get(1..sake::guest::host_len(count)).absent(Absent::PastEnd, &[]).to_vec();
            Ok(Answer { offset: 4, words: Cow::Owned(body), ok: true, error: None })
        }
        Sizing::Refused => Ok(REFUSED),
        Sizing::Unmeasured => Err(unsupported(api, User32Case::UnmeasuredMetricsSize)),
    }
}

/// SystemParametersInfo の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Request {
    /// 呼ばれた版。
    encoding: Encoding,
    /// 操作 (SPI_*)。
    action: u32,
    /// uiParam。
    param: u32,
    /// pvParam。
    out: Va,
    /// fWinIni。
    flags: u32,
}

/// 引数の版の SystemParametersInfo。
///
/// # 契約
/// - 拒む: [`saver`] と [`flagged`] の拒むもの、プロセスで最初の呼び出しが測っていない操作か user32 の測っていない関数の後なら `End`。
///   スクリーンセーバーの設定の規則と、キー操作の補助・スクリーンセーバーを最初に呼ぶときは A 版だけを測った
/// - 後: 答えの語を書き、成否を返す。プロセスで最初の呼び出しと、最初の SPI_GETNONCLIENTMETRICS は最後のエラーを 0 にする @test(the_spi_scenario_translated_matches_windows) @test(sake::guests spiw::the_default_host_matches_windows) @test(sake::guests spifirstw::the_default_host_matches_windows) @test(sake::guests spiworkw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 語か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Request) -> Result<Reply, End>)]
fn system_parameters_info(ctx: &mut Ctx<'_, '_, User>, request: Request) -> Result<Reply, End> {
    let at = ctx.at();
    let Request { encoding, action, param, out, flags } = request;
    let api = api_name(encoding);
    let screen_saver = match encoding {
        Encoding::Ansi => saver(action, param, out.get() == 0, flags).map_err(|case| unsupported(api, case))?,
        Encoding::Wide => None,
    };
    let answer = match screen_saver {
        Some(saver) => saver_answer(ctx, saver)?,
        None => flagged(ctx, request)?,
    };
    let once = ctx.dll().local.metrics;
    let measured_first = SPI_FIRST.contains(&action) || (encoding == Encoding::Ansi && (accesskeys::FIRST.contains(&action) || action == SAVER_GET));
    let called = match once.called() {
        Once::Pending if measured_first && answer.ok && answer.error.is_none() => true,
        Once::Pending => return Err(unsupported(api, User32Case::FirstCallUnmeasuredAction)),
        Once::Unknown => return Err(unsupported(api, User32Case::FirstCallAfterUnmeasured)),
        Once::Done => false,
    };
    let nonclient = match (once.sized(), action == NONCLIENT && answer.ok) {
        (Once::Pending, true) => true,
        (Once::Unknown, true) => return Err(unsupported(api, User32Case::FirstNonClientMetricsAfterUnmeasured)),
        (Once::Pending | Once::Unknown | Once::Done, false) | (Once::Done, true) => false,
    };
    let bytes: Vec<u8> = sake::guest::le_bytes(&answer.words);
    if !bytes.is_empty() && abi::write_bytes(ctx.core().process, ctx.env(), out.wrapping_add(answer.offset), &bytes).or_raise(at)?.is_err() {
        return Err(unsupported(api, User32Case::UnwritableOut));
    }
    ctx.dll_mut().local.metrics.done(nonclient);
    let value = u32::from(answer.ok);
    match (called || nonclient, answer.error) {
        (true, _) => ctx.fail(WinError::SUCCESS, value),
        (false, Some(error)) => ctx.fail(error, value),
        (false, None) => Ok(Reply::Return(value)),
    }
}

/// SystemParametersInfoA。
///
/// # 契約
/// - 拒む: [`system_parameters_info`] の拒むもの
/// - 後: A 版の答え @test(the_spi_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 語か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Flags, Number, Va, Flags)) -> Result<Reply, End>)]
fn system_parameters_info_a(ctx: &mut Ctx<'_, '_, User>, (action, param, out, flags): (Flags, Number, Va, Flags)) -> Result<Reply, End> {
    system_parameters_info(ctx, Request { encoding: Encoding::Ansi, action: action.0, param: param.0, out, flags: flags.0 })
}

/// SystemParametersInfoW。
///
/// # 契約
/// - 拒む: [`system_parameters_info`] の拒むもの
/// - 後: W 版の答え @test(sake::guests spiw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 語か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Flags, Number, Va, Flags)) -> Result<Reply, End>)]
fn system_parameters_info_w(ctx: &mut Ctx<'_, '_, User>, (action, param, out, flags): (Flags, Number, Va, Flags)) -> Result<Reply, End> {
    system_parameters_info(ctx, Request { encoding: Encoding::Wide, action: action.0, param: param.0, out, flags: flags.0 })
}
