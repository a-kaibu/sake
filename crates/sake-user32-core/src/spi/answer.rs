//! 操作ごとの答え (出力先のどこへ何を書き、何を返すか)。

use std::borrow::Cow;

use sake_kernel32_core::encoding::Encoding;
use sake_num::{Absent, Clamped, OrAbsent};
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::rules::{AnimationCall, AnimationShape, BorderForm, Borders, Saver, SAVER_GET, animation_shape};
use super::tables::*;
use super::{Request, View, refused};
use crate::accesskeys::{self, Access, Reading, Sizes};
use crate::cases::User32Case;
use crate::metrics::{Layout, Sizing, sizing};
use crate::paging::word_bytes;

/// SPI_GETICONTITLELOGFONT。
const ICON_TITLE_LOGFONT: u32 = 0x1F;
/// SPI_GETNONCLIENTMETRICS。
pub(super) const NONCLIENT: u32 = 0x29;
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
pub(super) struct Outcome {
    pub(super) offset: u32,
    pub(super) words: Cow<'static, [u32]>,
    pub(super) ok: bool,
    pub(super) error: Option<WinError>,
}

/// 何も書かない答え。
const fn quiet(ok: bool, error: Option<WinError>) -> Outcome {
    Outcome { offset: 0, words: Cow::Borrowed(&[]), ok, error }
}

/// 書かずに最後のエラーを変えない FALSE。
const REFUSED: Outcome = quiet(false, None);

/// cbSize で始まる構造を書く答え (cbSize の後ろから)。
fn sized(words: &'static [u32]) -> Outcome {
    Outcome { offset: 4, words: Cow::Borrowed(words.get(1..).absent(Absent::PastEnd, &[])), ok: true, error: None }
}

/// 出力先の 4 バイト (cbSize)。読めなければ扱わない使い方。
fn read_size(guest: &mut Guest<'_>, at: Va) -> Result<u32, Halt> {
    match guest.read::<4>(at) {
        Ok(bytes) => Ok(u32::from_le_bytes(bytes)),
        Err(Halt::Fault(_)) => Err(refused(User32Case::UnreadableStructOut)),
        Err(other) => Err(other),
    }
}

/// cbSize と uiParam が構造の大きさの、決まった大きさの構造の答え。
///
/// # 契約
/// - 拒む: uiParam か cbSize が `words` の大きさでないか、読めない出力先
/// - 後: [`sized`] の答え @test(sake::translated guest::spi::the_translated_run_matches_windows)
fn fixed(view: &mut View<'_>, request: Request, words: &'static [u32]) -> Result<Outcome, Halt> {
    let Request { param, out, .. } = request;
    let size = u32::clamped(word_bytes(words.len()));
    if param != size || read_size(&mut view.guest, out)? != size {
        return Err(refused(User32Case::UnmeasuredStructParam));
    }
    Ok(sized(words))
}

/// キー操作の補助の設定の操作の答え。
///
/// # 契約
/// - 拒む: NULL か読めない構造、構造より大きいのが uiParam と cbSize の片方だけの読む操作
/// - 後: 読む操作は [`accesskeys::AccessKeys::read`] の答え、書く操作は [`accesskeys::fits`] なら構造の cbSize の後の語を覚えて TRUE、違えば何も変えず FALSE (最後のエラーは変えない) @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests spikeys::the_default_host_matches_windows)
fn access_keys(view: &mut View<'_>, access: Access, request: Request) -> Result<Outcome, Halt> {
    let Request { param, out, .. } = request;
    let (Access::Get(kind) | Access::Set(kind)) = access;
    if out.get() == 0 {
        return Err(refused(User32Case::UnmeasuredStructCall));
    }
    let size = read_size(&mut view.guest, out)?;
    match access {
        Access::Get(_) => view.access.read(kind, Sizes { param, size }).map(|Reading { words, ok }| Outcome { offset: 4, words: words.into(), ok, error: None }).ok_or(refused(User32Case::UnmeasuredStructParam)),
        Access::Set(_) if !accesskeys::fits(kind, Sizes { param, size }) => Ok(quiet(false, None)),
        Access::Set(_) => {
            let mut words = Vec::new();
            for at in 1..=view.access.words(kind).len() {
                let offset = u32::try_from(word_bytes(at)).map_err(|_| Halt::Broken(sake_core::end::Broken::State("補助の設定の大きさ")))?;
                words.push(read_size(&mut view.guest, Va::new(crate::masks::Rva { base: out.get(), offset }.address()))?);
            }
            view.access.set(kind, &words);
            Ok(quiet(true, None))
        }
    }
}

/// スクリーンセーバーの設定の結果 `saver` の答え。
///
/// # 契約
/// - 拒む: 表に SPI_GETSCREENSAVEACTIVE の行が無い
/// - 後: 読めば表の今の設定の語を書く TRUE、書く先が無ければ触れられなかったバッファのエラーの FALSE、変えれば何も書かず最後のエラーを変えない成否 @test(sake::guests spisaver::the_default_host_matches_windows)
pub(super) fn saver_answer(view: &mut View<'_>, saver: Saver) -> Result<Outcome, Halt> {
    match saver {
        Saver::Read => {
            let row = SPI_SIMPLE.iter().find(|simple| simple.action == SAVER_GET).ok_or(Halt::Broken(sake_core::end::Broken::State("SPI_GETSCREENSAVEACTIVE の行が無い")))?;
            Ok(Outcome { offset: 0, words: Cow::Borrowed(row.words), ok: true, error: None })
        }
        Saver::NoPlace => match view.guest.write(Va::new(0), &[0; 4]) {
            Ok(()) => Ok(quiet(false, None)),
            Err(Halt::Fault(fault)) => Ok(quiet(false, Some(WinError::of_buffer(fault, Side::Out)))),
            Err(other) => Err(other),
        },
        Saver::Accepted => Ok(quiet(true, None)),
        Saver::Refused => Ok(quiet(false, None)),
    }
}

/// fWinIni を付けた読む操作の答え。
///
/// # 契約
/// - 拒む: [`answer`] の拒むもの、測っていない 0 でない fWinIni、失敗する操作の 0 でない fWinIni
/// - 後: [`answer`] の答え。fWinIni が 0 でなければ成否だけを測ったものに替える @test(sake::translated guest::spi::the_translated_run_matches_windows)
pub(super) fn flagged(view: &mut View<'_>, request: Request) -> Result<Outcome, Halt> {
    let Request { action, flags, .. } = request;
    let mut answered = answer(view, request)?;
    if flags != 0 {
        let Some(&(_, _, ok)) = SPI_FLAGS.iter().find(|&&(measured, value, _)| measured == action && value == flags) else {
            return Err(refused(User32Case::UnmeasuredWinIni));
        };
        if answered.error.is_some() || !answered.ok {
            return Err(refused(User32Case::NonzeroWinIniOnFailure));
        }
        answered.ok = ok;
    }
    Ok(answered)
}

/// 操作の答えを決める。
///
/// # 契約
/// - 拒む: 測っていない操作・uiParam・cbSize・NULL の出力先、読めない出力先
/// - 後: モジュールの説明の規則の答え @test(sake::translated guest::spi::the_translated_run_matches_windows)
fn answer(view: &mut View<'_>, request: Request) -> Result<Outcome, Halt> {
    let Request { encoding, action, param, out, .. } = request;
    if let Some(access) = accesskeys::action(action) {
        return access_keys(view, access, request);
    }
    match action {
        NONCLIENT | ANIMATION if out.get() == 0 => Ok(REFUSED),
        NONCLIENT => nonclient_metrics(view, encoding, out),
        ICON_TITLE_LOGFONT if out.get() != 0 && (param == 0 || param == structures(encoding).font_size) => Ok(Outcome { offset: 0, words: Cow::Borrowed(structures(encoding).icon_title_font), ok: true, error: None }),
        ICON if out.get() != 0 => fixed(view, request, structures(encoding).icon_metrics),
        MINIMIZED if out.get() != 0 => fixed(view, request, &MINIMIZED_METRICS),
        ANIMATION => Ok(match animation_shape(AnimationCall { param, size: read_size(&mut view.guest, out)? }) {
            AnimationShape::Filled => sized(&ANIMATION_INFO),
            AnimationShape::Zeroed => Outcome { offset: 4, words: Cow::Borrowed(&[0]), ok: false, error: None },
            AnimationShape::Refused => REFUSED,
        }),
        ICON_TITLE_LOGFONT | ICON | MINIMIZED => Err(refused(User32Case::UnmeasuredStructCall)),
        _ => simple_answer(view, request),
    }
}

/// 表にある単純な操作の答え。
///
/// # 契約
/// - 拒む: 表に無い操作、測っていない 0 でない uiParam と NULL の出力先
/// - 後: 表の語と成否と最後のエラー。SPI_GETWORKAREA は画面の作業の領域 @test(sake::translated guest::spi::the_translated_run_matches_windows)
fn simple_answer(view: &View<'_>, request: Request) -> Result<Outcome, Halt> {
    let Request { encoding, action, param, out, .. } = request;
    let Some(simple) = SPI_SIMPLE.iter().find(|simple| simple.action == action) else {
        return Err(refused(User32Case::UnmeasuredAction));
    };
    if param != 0 && !SPI_PARAMS.contains(&(action, param)) {
        return Err(refused(User32Case::UnmeasuredUiParam));
    }
    if out.get() == 0 {
        let Some(&(_, error)) = SPI_NULLS.iter().find(|(measured, _)| *measured == action) else {
            return Err(refused(User32Case::UnmeasuredNullOut));
        };
        return Ok(quiet(false, Some(error)));
    }
    let measured = match encoding {
        Encoding::Ansi => simple.words,
        Encoding::Wide => SPI_WIDE.iter().find(|(wide, _)| *wide == action).map(|&(_, words)| words).absent(Absent::NotFound, simple.words),
    };
    let words = if action == WORK_AREA { work_words(view.screen).absent(Absent::Declined, measured) } else { measured };
    Ok(Outcome { offset: 0, words: Cow::Borrowed(words), ok: simple.ok, error: simple.error })
}

/// SPI_GETNONCLIENTMETRICS の答え。
///
/// # 契約
/// - 拒む: [`sizing`] が測っていないとする cbSize と、読めない出力先、4.0 より古い版の実行ファイル
/// - 後: 受ける大きさなら cbSize の後の中身を書いて TRUE。枠の幅は実行ファイルの版の値 @test(sake::guests spiw::the_default_host_matches_windows) @test(sake::translated guest::spi::the_translated_run_matches_windows)
fn nonclient_metrics(view: &mut View<'_>, encoding: Encoding, out: Va) -> Result<Outcome, Halt> {
    let size = read_size(&mut view.guest, out)?;
    let measured = structures(encoding).nonclient;
    let also_refused = match encoding {
        Encoding::Ansi => None,
        Encoding::Wide => Some(NONCLIENT_METRICS_A_SIZE),
    };
    let layout = Layout { words: u32::clamped(measured.len()), also_refused };
    match sizing(size, layout) {
        Sizing::Words(count) => {
            let missing = |what| Halt::Broken(sake_core::end::Broken::State(what));
            let mut words = measured.to_vec();
            let border = words.get(1).copied().ok_or(missing("NONCLIENTMETRICS の枠の語"))?;
            let padded = words.last().copied().ok_or(missing("NONCLIENTMETRICS の余白の語"))?;
            let form: BorderForm = view.borders.map_err(refused)?;
            let Borders { border, padded } = form.borders(Borders { border, padded });
            *words.get_mut(1).ok_or(missing("NONCLIENTMETRICS の枠の語"))? = border;
            *words.last_mut().ok_or(missing("NONCLIENTMETRICS の余白の語"))? = padded;
            let taken = usize::try_from(count).map_err(|_| missing("NONCLIENTMETRICS の大きさ"))?;
            let body = words.get(1..taken).absent(Absent::PastEnd, &[]).to_vec();
            Ok(Outcome { offset: 4, words: Cow::Owned(body), ok: true, error: None })
        }
        Sizing::Refused => Ok(REFUSED),
        Sizing::Unmeasured => Err(refused(User32Case::UnmeasuredMetricsSize)),
    }
}
