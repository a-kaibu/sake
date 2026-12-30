//! 描画のバッファ (uxtheme の `BeginBufferedPaint` から `EndBufferedPaint` までと、`BufferedPaintInit`・`BufferedPaintUnInit`)。
//!
//! 全て Windows 実機 (808、guest/bufpaint.golden) で測った。規則は docs/measured/uxtheme.md。

use core::marker::PhantomData;

use sake_gdi32_core::surface::Depth;
use sake_num::{Absent, OrAbsent as _};
use sake_raster::geom::{Point, Rect, Size};
use sake_save::Save;
use sake_winapi::args::{Bool32, BufferFormat, Hdc, PaintBuffer};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};
use sake_winapi::portable::{HandleOut, PaintParamsAt};
use sake_winapi::word::Word;

use super::paints::{Buffered, Paint, Surface};
use super::{Params, dib_size, entered, form, handle, left, pieces};
use crate::cases::UxthemeCase;
use crate::themes::Themes;

/// S_OK。
pub(super) const S_OK: u32 = 0;
/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_FAIL。
pub(super) const E_FAIL: u32 = 0x8000_4005;
/// E_POINTER。
pub(super) const E_POINTER: u32 = 0x8000_4003;

/// 描画のバッファの関数の借りるもの。
pub struct Paints<'a, S> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// テーマの問いの状態。
    pub themes: &'a mut Themes,
    /// 描画のバッファ。
    pub buffered: &'a mut Buffered<S>,
}

/// 最後のエラーを 0 にする答え。
pub(super) const fn cleared(value: u32) -> Answer {
    Answer::fail(WinError::SUCCESS, value)
}

/// NULL でないポインタの 16 バイト。
pub(super) fn read_16(guest: &mut Guest<'_>, at: u32) -> Result<Option<[u8; 16]>, Halt> {
    if at == 0 {
        return Ok(None);
    }
    refuse_fault(guest.read::<16>(Va::new(at)), UxthemeCase::UnreadablePaintParams).map(Some)
}

/// 16 バイトの並びの 4 つの語。
const fn words(bytes: [u8; 16]) -> [u32; 4] {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = bytes;
    [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]), u32::from_le_bytes([i, j, k, l]), u32::from_le_bytes([m, n, o, p])]
}

/// NULL でない BP_PAINTPARAMS。
fn params_at(guest: &mut Guest<'_>, at: PaintParamsAt) -> Result<Option<Params>, Halt> {
    if at.at().get() == 0 {
        return Ok(None);
    }
    let mut bytes = [0u8; 24];
    match at.width() {
        Word::Narrow => {
            let narrow = refuse_fault(guest.read::<16>(at.at()), UxthemeCase::UnreadablePaintParams)?;
            for (to, from) in bytes.iter_mut().zip(narrow) {
                *to = from;
            }
        }
        Word::Wide => bytes = refuse_fault(guest.read::<24>(at.at()), UxthemeCase::UnreadablePaintParams)?,
    }
    super::params(at.width(), bytes).map(Some).ok_or(Halt::Refused(UxthemeCase::UnreadablePaintParams.into()))
}

/// NULL でないポインタの RECT。
pub(super) fn rect_at(guest: &mut Guest<'_>, at: u32) -> Result<Option<Rect<i32>>, Halt> {
    Ok(read_16(guest, at)?.map(|bytes| {
        let [left, top, right, bottom] = words(bytes).map(u32::cast_signed);
        Rect { left, top, right, bottom }
    }))
}

/// 答え `bytes` をポインタ `at` へ書く。書けなければ扱わない使い方。
pub(super) fn answer_at(guest: &mut Guest<'_>, at: Va, bytes: &[u8]) -> Result<(), Halt> {
    refuse_fault(guest.write(at, bytes), UxthemeCase::UnwritablePaintAnswer)
}

/// バッファを作る gdi32 への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// 写す先の DC。
    pub target: u32,
    /// DC の論理座標の原点。
    pub origin: Point<i32>,
    /// DIB の大きさ。
    pub size: Size<i32>,
    /// 画素の形式。
    pub depth: Depth,
}

/// 写す先が DC かを問い、DC ならバッファを作る頼み。
pub struct Open<S>(pub Wanted, pub PhantomData<S>);

impl<S> Ask for Open<S> {
    /// 写す先が DC でなければ `None`。
    type Reply = Option<S>;
}

/// 始めるバッファの続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Beginning {
    /// DC を書く所。
    dc: HandleOut,
    /// 写す先の DC。
    target: u32,
    /// 写す先の四角。
    area: Rect<i32>,
    /// 写さない四角。
    exclude: Option<Rect<i32>>,
    /// 混ぜ方。
    blend: Option<u32>,
    /// 画素の形。
    form: super::Form,
}

/// `BeginBufferedPaint(target, rect, format, params, dc)`。`dc` が NULL なら最後のエラーを変えずに 0。始められない引数は `dc` へ NULL を書いて 0。
pub struct Begin<S>(PhantomData<S>);

impl<S: Surface + 'static> Operation for Begin<S> {
    type Args = (Hdc, Va, BufferFormat, PaintParamsAt, HandleOut);
    type State<'a> = Paints<'a, S>;
    type Ask = Open<S>;
    type Next = Beginning;

    fn start(mut view: Paints<'_, S>, (target, rect, format, params, dc): Self::Args) -> Result<Step<Open<S>, Beginning>, Halt> {
        view.themes.called();
        if dc.at().get() == 0 {
            return Ok(Step::Done(Answer::new(0)));
        }
        view.buffered.inits = Some(view.buffered.inits.absent(Absent::Omitted, 0));
        let area = rect_at(&mut view.guest, rect.get())?.filter(|area| !area.is_empty());
        let params = params_at(&mut view.guest, params)?;
        let Params { sized, exclude, blend } = params.absent(Absent::Omitted, Params { sized: true, exclude: 0, blend: 0 });
        let (Some(area), Some(form), true, true) = (area, form(format.0), target.0 != 0, sized) else {
            answer_at(&mut view.guest, dc.at(), &dc.encoded(0))?;
            return Ok(Step::Done(cleared(0)));
        };
        let exclude = rect_at(&mut view.guest, exclude)?;
        let blend = if blend == 0 { None } else { Some(u32::from_le_bytes(refuse_fault(view.guest.read::<4>(Va::new(blend)), UxthemeCase::UnreadablePaintParams)?)) };
        if exclude.is_some_and(Rect::is_empty) {
            answer_at(&mut view.guest, dc.at(), &dc.encoded(0))?;
            return Ok(Step::Done(cleared(0)));
        }
        let size = dib_size(form, area).ok_or(Halt::Refused(UxthemeCase::PaintAreaTooLarge.into()))?;
        let depth = if form.mono() { Depth::Indexed1 } else { Depth::Rgb32 };
        let wanted = Wanted { target: target.0, origin: Point { x: area.left, y: area.top }, size, depth };
        Ok(Step::Ask(Open(wanted, PhantomData), Beginning { dc, target: target.0, area, exclude, blend, form }))
    }

    fn resume(mut view: Paints<'_, S>, next: Beginning, surface: Option<S>) -> Result<Step<Open<S>, Beginning>, Halt> {
        let surface = surface.ok_or(Halt::Refused(UxthemeCase::UnknownPaintTarget.into()))?;
        let shown = surface.dc();
        let Beginning { dc, target, area, exclude, blend, form } = next;
        let made = handle(view.buffered.begun).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        view.buffered.begun = view.buffered.begun.saturating_add(1);
        view.buffered.paints.insert(made, Paint { target, area, exclude, blend, form, surface });
        answer_at(&mut view.guest, dc.at(), &dc.encoded(shown))?;
        Ok(Step::Done(cleared(made)))
    }
}

/// 終えるバッファについての gdi32 への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// ハンドル `paint` のバッファの四角 `area` を、写す先へ写すか混ぜる。
    Show {
        /// バッファのハンドル。
        paint: u32,
        /// 写す先の論理座標の四角。
        area: Rect<i32>,
    },
    /// ハンドル `paint` のバッファを記録から外して消す。
    Close(u32),
}

impl Ask for Finish {
    type Reply = ();
}

/// 終える途中。
#[derive(Clone, Debug, Save)]
pub struct Ending {
    /// バッファのハンドル。
    paint: u32,
    /// まだ写していない四角。閉じるよう頼んだ後は `None`。
    pieces: Option<Vec<Rect<i32>>>,
}

/// 残りの四角を一つ写すか、無ければバッファを消すよう頼む。
fn onward(paint: u32, mut remaining: Vec<Rect<i32>>) -> Step<Finish, Ending> {
    match remaining.pop() {
        Some(area) => Step::Ask(Finish::Show { paint, area }, Ending { paint, pieces: Some(remaining) }),
        None => Step::Ask(Finish::Close(paint), Ending { paint, pieces: None }),
    }
}

/// `EndBufferedPaint(paint, update)`。NULL なら最後のエラーを変えずに E_INVALIDARG。
pub struct End<S>(PhantomData<S>);

impl<S: Surface + 'static> Operation for End<S> {
    type Args = (PaintBuffer, Bool32);
    type State<'a> = Paints<'a, S>;
    type Ask = Finish;
    type Next = Ending;

    fn start(view: Paints<'_, S>, (paint, update): Self::Args) -> Result<Step<Finish, Ending>, Halt> {
        view.themes.called();
        if paint.0 == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let ended = view.buffered.paint(paint.0)?.ok_or(Halt::Refused(UxthemeCase::UnknownPaintBuffer.into()))?;
        let mut remaining = if update.0 == 0 { Vec::new() } else { pieces(ended.area, ended.exclude) };
        remaining.reverse();
        Ok(onward(paint.0, remaining))
    }

    fn resume(_: Paints<'_, S>, Ending { paint, pieces }: Ending, (): ()) -> Result<Step<Finish, Ending>, Halt> {
        Ok(match pieces {
            Some(remaining) => onward(paint, remaining),
            None => Step::Done(cleared(S_OK)),
        })
    }
}

/// `BufferedPaintInit()`。
///
/// # Errors
///
/// 無い。
pub fn init<S>(view: Paints<'_, S>, (): ()) -> Result<Answer, Halt> {
    view.themes.called();
    let before = view.buffered.inits.absent(Absent::Omitted, 0);
    view.buffered.inits = Some(entered(before));
    Ok(cleared(S_OK))
}

/// `BufferedPaintUnInit()`。BufferedPaintInit の数が残っていなければ E_FAIL。BufferedPaintInit も BeginBufferedPaint もまだ呼んでいない
/// プロセスでは、最後のエラーを変えない (guest/uxuninit.c・guest/uxunbegin.c)。他は 0 にする。
///
/// # Errors
///
/// 無い。
pub const fn un_init<S>(view: Paints<'_, S>, (): ()) -> Result<Answer, Halt> {
    view.themes.called();
    let Some(inits) = view.buffered.inits else {
        return Ok(Answer::new(E_FAIL));
    };
    let result = match left(inits) {
        Some(remaining) => {
            view.buffered.inits = Some(remaining);
            S_OK
        }
        None => E_FAIL,
    };
    Ok(cleared(result))
}

#[cfg(test)]
mod tests;
