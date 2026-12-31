//! SetClipboardData と GetClipboardData。

use sake_save::Save;
use sake_winapi::args::{ClipboardFormat, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Block, Clip, ClipAsk, ClipReply, NOT_OPEN, WM_RENDERFORMAT, convert, opened, send, wrong_reply};
use super::cases::ClipboardCase;
use crate::clipboard::formats::{Source, TextFormat, terminate};
use crate::clipboard::{CF_LOCALE, Data, Format, PlacedBlock};
use crate::keyboard::LANGUAGE;

/// ERROR_NOT_FOUND
const NOT_FOUND: WinError = WinError::code::<1168>();

/// GDI の手か、Global のメモリの手でない中身を置く形式 (CF_BITMAP・CF_METAFILEPICT・CF_DIB・CF_PALETTE・CF_ENHMETAFILE・CF_DIBV5、
/// CF_OWNERDISPLAY から CF_DSPENHMETAFILE、CF_GDIOBJFIRST から CF_GDIOBJLAST)。
const fn drawn_format(format: u32) -> bool {
    matches!(format, 2 | 3 | 8 | 9 | 14 | 17 | 0x80..=0x8E | 0x300..=0x3FF)
}

/// 拒む答え。
fn refused(case: ClipboardCase) -> Halt {
    Halt::Refused(case.into())
}

/// 呼んだプロセスの手。
fn own(clip: &Clip<'_>, block: PlacedBlock) -> Result<u32, Halt> {
    block.within(clip.process).ok_or(refused(ClipboardCase::OtherProcess))
}

/// SetClipboardData の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Setting {
    /// 文字のブロックを読んだ。
    Read {
        /// 形式。
        format: Format,
        /// 置く手。
        handle: u32,
    },
    /// ブロックが動かせるかを尋ねた。
    Moveable {
        /// 形式。
        format: Format,
        /// 置く手。
        handle: u32,
    },
    /// 替えた前の手を解放した。
    Replaced {
        /// 答え。
        answer: Answer,
    },
}

/// `data` を置き、替えた前の手があれば解放してから `answer`。
///
/// # 契約
/// - 拒む: 別のプロセスの前の手
/// - 後: 置いて `answer` @test(sake::guests clipboard::the_default_host_matches_windows)
fn placed(clip: &mut Clip<'_>, format: Format, data: Data, answer: Answer) -> Result<Step<ClipAsk, Setting>, Halt> {
    match clip.board.place(format, data) {
        Some(old) => Ok(Step::Ask(ClipAsk::Free { handle: own(clip, old)? }, Setting::Replaced { answer })),
        None => Ok(Step::Done(answer)),
    }
}

/// SetClipboardData。
pub struct SetClipboardData;

impl Operation for SetClipboardData {
    type Args = (ClipboardFormat, Handle);
    type State<'a> = Clip<'a>;
    type Ask = ClipAsk;
    type Next = Setting;

    fn start(mut clip: Clip<'_>, (format, handle): (ClipboardFormat, Handle)) -> Result<Step<ClipAsk, Setting>, Halt> {
        if !opened(&clip) || format.0 == 0 {
            return Ok(Step::Done(Answer::fail(NOT_OPEN, 0)));
        }
        if drawn_format(format.0) {
            return Err(refused(ClipboardCase::Picture));
        }
        let format = Format(format.0);
        let handle = handle.0;
        if handle == 0 {
            if clip.board.owner().is_none() {
                return Err(refused(ClipboardCase::DelayedWithoutOwner));
            }
            return placed(&mut clip, format, Data::Delayed, Answer::new(0));
        }
        let ask = if TextFormat::of(format).is_some() { (ClipAsk::Read { handle }, Setting::Read { format, handle }) } else { (ClipAsk::Moveable { handle }, Setting::Moveable { format, handle }) };
        Ok(Step::Ask(ask.0, ask.1))
    }

    fn resume(mut clip: Clip<'_>, next: Setting, reply: ClipReply) -> Result<Step<ClipAsk, Setting>, Halt> {
        match (next, reply) {
            (Setting::Read { format, handle }, ClipReply::Block(Block { at, mut bytes })) => {
                let Some(text) = TextFormat::of(format) else { return wrong_reply() };
                if bytes.len() < text.unit() {
                    return Err(refused(ClipboardCase::ShortText));
                }
                terminate(&mut bytes, text);
                clip.guest.write(Va::new(at), &bytes)?;
                Ok(Step::Ask(ClipAsk::Moveable { handle }, Setting::Moveable { format, handle }))
            }
            (Setting::Moveable { format, handle }, ClipReply::Moveable(moveable)) => {
                let answer = if moveable { Answer::fail(WinError::SUCCESS, handle) } else { Answer::new(handle) };
                let data = Data::Placed(PlacedBlock::new(clip.process, handle));
                placed(&mut clip, format, data, answer)
            }
            (Setting::Replaced { answer }, ClipReply::Done) => Ok(Step::Done(answer)),
            (Setting::Read { .. } | Setting::Moveable { .. } | Setting::Replaced { .. }, ClipReply::Value(_) | ClipReply::Done | ClipReply::Block(_) | ClipReply::Moveable(_) | ClipReply::Made(_)) => wrong_reply(),
        }
    }
}

/// GetClipboardData の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Getting {
    /// 持ち主に WM_RENDERFORMAT を送った。
    Rendered {
        /// 描くよう頼んだ形式。
        source: Format,
        /// 取る形式。
        wanted: Format,
    },
    /// 元の文字の形式のブロックを読んだ。
    Source {
        /// 取る形式。
        wanted: Format,
        /// 元と作る形式。
        source: Source,
    },
    /// CF_LOCALE のブロックを読んだ。
    Locale {
        /// 取る形式。
        wanted: Format,
        /// 元と作る形式。
        source: Source,
        /// 元の中身。
        bytes: Vec<u8>,
    },
    /// ブロックを作った。
    Made {
        /// 取る形式。
        wanted: Format,
    },
}

/// 持ち主に形式 `source` を描かせ、戻れば `wanted` を取る。
///
/// # 契約
/// - 拒む: 別のスレッドの持ち主。持ち主がいなければ内部の不変条件の違反 (持ち主の無くなるときに遅い描画の形式は外れる)
/// - 後: 頼んだ形式を覚えて WM_RENDERFORMAT (wParam は `source`) を送る @test(sake::guests clipboard2::the_default_host_matches_windows)
fn render(clip: &mut Clip<'_>, source: Format, wanted: Format) -> Result<Step<ClipAsk, Getting>, Halt> {
    let Some(owner) = clip.board.owner() else { return Err(Halt::Broken(sake_core::end::Broken::State("遅い描画の形式の持ち主がいない"))) };
    clip.board.render(Some(source));
    Ok(Step::Ask(send(clip, owner, WM_RENDERFORMAT, (source.0, 0))?, Getting::Rendered { source, wanted }))
}

/// 中身 `bytes` のブロックを作る頼み。
const fn make(wanted: Format, bytes: Vec<u8>) -> Result<Step<ClipAsk, Getting>, Halt> {
    Ok(Step::Ask(ClipAsk::Make { bytes }, Getting::Made { wanted }))
}

/// `wanted` の中身の手を返す。
///
/// # 契約
/// - 拒む: 別のスレッドの持ち主の遅い描画、別のプロセスの置いた中身、測っていない地域の CF_LOCALE、測っていない字の変換
/// - 後: 無い形式は ERROR_NOT_FOUND で NULL。遅い描画の形式 (か、作る元が遅い描画) なら持ち主へ WM_RENDERFORMAT を送って続ける。置いた形式は置いた手、足した形式は作った新しい手を返して最後のエラーは 0。作れなければ ERROR_NOT_ENOUGH_MEMORY で NULL @test(sake::guests clipboard2::the_default_host_matches_windows)
fn get(clip: &mut Clip<'_>, wanted: Format) -> Result<Step<ClipAsk, Getting>, Halt> {
    match clip.board.data(wanted) {
        None => Ok(Step::Done(Answer::fail(NOT_FOUND, 0))),
        Some(Data::Placed(block)) => Ok(Step::Done(Answer::fail(WinError::SUCCESS, own(clip, block)?))),
        Some(Data::Delayed) => render(clip, wanted, wanted),
        Some(Data::Made) if wanted == CF_LOCALE => make(wanted, LANGUAGE.to_le_bytes().to_vec()),
        Some(Data::Made) => {
            let Some(source) = TextFormat::of(wanted).and_then(|text| clip.board.source(text)) else {
                return Err(Halt::Broken(sake_core::end::Broken::State("足した文字の形式の元が無い")));
            };
            let from = source.from.format();
            let Some(Data::Placed(block)) = clip.board.data(from) else { return render(clip, from, wanted) };
            Ok(Step::Ask(ClipAsk::Read { handle: own(clip, block)? }, Getting::Source { wanted, source }))
        }
    }
}

/// 地域 `locale` の地域のコードページで `bytes` を変換して作る頼み。
fn converted(clip: &Clip<'_>, wanted: Format, source: Source, (bytes, locale): (&[u8], u32)) -> Result<Step<ClipAsk, Getting>, Halt> {
    let page = convert::locale_page(locale).ok_or(refused(ClipboardCase::Locale))?;
    let contents = convert::converted(bytes, source, page, clip.machine).ok_or(refused(ClipboardCase::UnmeasuredChar))?;
    make(wanted, contents)
}

/// GetClipboardData。
pub struct GetClipboardData;

impl Operation for GetClipboardData {
    type Args = (ClipboardFormat,);
    type State<'a> = Clip<'a>;
    type Ask = ClipAsk;
    type Next = Getting;

    fn start(mut clip: Clip<'_>, (format,): (ClipboardFormat,)) -> Result<Step<ClipAsk, Getting>, Halt> {
        if !opened(&clip) {
            return Ok(Step::Done(Answer::fail(NOT_OPEN, 0)));
        }
        get(&mut clip, Format(format.0))
    }

    fn resume(mut clip: Clip<'_>, next: Getting, reply: ClipReply) -> Result<Step<ClipAsk, Getting>, Halt> {
        match (next, reply) {
            (Getting::Rendered { source, wanted }, ClipReply::Value(_)) => {
                clip.board.render(None);
                if !matches!(clip.board.data(source), Some(Data::Placed(_))) {
                    return Ok(Step::Done(Answer::fail(WinError::SUCCESS, 0)));
                }
                get(&mut clip, wanted)
            }
            (Getting::Source { wanted, source }, ClipReply::Block(Block { at: _, bytes })) => match clip.board.data(CF_LOCALE) {
                Some(Data::Placed(block)) => Ok(Step::Ask(ClipAsk::Read { handle: own(&clip, block)? }, Getting::Locale { wanted, source, bytes })),
                Some(Data::Delayed) => Err(refused(ClipboardCase::Locale)),
                Some(Data::Made) | None => converted(&clip, wanted, source, (&bytes, LANGUAGE)),
            },
            (Getting::Locale { wanted, source, bytes }, ClipReply::Block(locale)) => {
                let word = locale.bytes.first_chunk::<4>().ok_or(refused(ClipboardCase::Locale))?;
                converted(&clip, wanted, source, (&bytes, u32::from_le_bytes(*word)))
            }
            (Getting::Made { wanted }, ClipReply::Made(made)) => {
                let Some(handle) = made else { return Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0))) };
                clip.board.keep(wanted, PlacedBlock::new(clip.process, handle));
                Ok(Step::Done(Answer::fail(WinError::SUCCESS, handle)))
            }
            (Getting::Rendered { .. } | Getting::Source { .. } | Getting::Locale { .. } | Getting::Made { .. }, ClipReply::Value(_) | ClipReply::Done | ClipReply::Block(_) | ClipReply::Moveable(_) | ClipReply::Made(_)) => wrong_reply(),
        }
    }
}
