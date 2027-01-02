//! `DrawDibOpen`・`DrawDibDraw`・`DrawDibClose` の処理。
//!
//! Windows 実機 (guest/drawdib.golden): 元の矩形は画像の左上から測り、gdi32 の StretchDIBits と同じ写像で SRCCOPY する。
//! DC の伸縮のモードは COLORONCOLOR のまま残る (DDF_SAME_HDC なら前のまま)。上から下への並びの DIB は写さずに FALSE。最後のエラーは変えない。

use sake_core::end::Broken;
use sake_geom::Size;
use sake_ordered::BTreeSet;
use sake_winapi::args::{Coord, DrawDib, Extent, Flags, Hdc};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use super::{Place, placed};

sake_core::cases! {
    /// msvfw32 の、扱わない使い方。
    Msvfw32Case {
        OtherDrawFlags = "DrawDibDraw の 0 の他の旗",
        OtherDrawForm = "測っていない形の DrawDibDraw (32 ビットの等倍の他)",
        UnreadableHeader = "読めない BITMAPINFOHEADER",
        UnknownDrawDib = "DrawDibOpen が返していない HDRAWDIB",
    }
}

/// FALSE と TRUE。
pub(super) const FALSE: u32 = 0;
pub(super) const TRUE: u32 = 1;
/// DDF_SAME_HDC: DC は前の DrawDibDraw のまま (伸縮のモードを決め直さない)。
const DDF_SAME_HDC: u32 = 0x4;
/// BITMAPINFOHEADER の大きさ。
const HEADER: u32 = 40;
/// 最初の HDRAWDIB と、次との間 (ヒープの番地と同じく 8 の倍数)。
const FIRST: u32 = 0x00DD_0000;
const STEP: u32 = 0x10;

/// 旗 `flags` で写すか。
///
/// # 契約
/// - 拒む: DDF_SAME_HDC (4)・DDF_SAME_DRAW (8)・DDF_DONTDRAW (0x10)・DDF_JUSTDRAWIT (0x80)・DDF_NOTKEYFRAME (0x800) の一つでも 0 でもなければ `None` (測っていない)
/// - 後: DDF_DONTDRAW と DDF_NOTKEYFRAME は偽、他は真 @kani(msvfw32_draw_flags) @test(sake::guests drawdib::the_default_host_matches_windows)
const fn draws(flags: u32) -> Option<bool> {
    match flags {
        0 | 0x4 | 0x8 | 0x80 => Some(true),
        0x10 | 0x800 => Some(false),
        _ => None,
    }
}

/// 最後に作った番号 `made` (0 はまだ無い) の次の HDRAWDIB。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 最初は [`FIRST`]、後は前より [`STEP`] 大きい、0 でない値 @kani(msvfw32_next_handle)
const fn next_handle(made: u32) -> Option<u32> {
    if made == 0 { Some(FIRST) } else { made.checked_add(STEP) }
}

/// HDRAWDIB `handle` を閉じる答え。`open` は開いているか。
///
/// # 契約
/// - 拒む: NULL でも開いているものでもなければ `None`
/// - 後: NULL なら FALSE、開いていれば TRUE @kani(msvfw32_closing) @test(sake::guests drawdib::the_default_host_matches_windows)
const fn closing(handle: u32, open: bool) -> Option<u32> {
    match (handle, open) {
        (0, _) => Some(FALSE),
        (_, true) => Some(TRUE),
        (_, false) => None,
    }
}

/// DrawDib の関数の借りる状態。
pub struct Dibs<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 開いている HDRAWDIB。
    pub open: &'a mut BTreeSet<u32>,
    /// 最後に作った HDRAWDIB の番号 (同じ値を二度使わない)。
    pub made: &'a mut u32,
}

/// DrawDibOpen。
///
/// # 契約
/// - 拒む: 番号が尽きたとき
/// - 後: 0 でない新しい HDRAWDIB。プロセスの最初の一度は表示の設定を探して最後のエラーを ERROR_FILE_NOT_FOUND にし、後は変えない @test(prop_handles_open_and_close) @test(sake::guests drawdib::the_default_host_matches_windows)
///
/// # Errors
///
/// 番号が尽きれば [`Halt::Broken`]。
pub fn draw_dib_open(view: Dibs<'_>, (): ()) -> Result<Answer, Halt> {
    let first = *view.made == 0;
    let handle = next_handle(*view.made).ok_or(Halt::Broken(Broken::State("HDRAWDIB の番号")))?;
    *view.made = handle;
    view.open.insert(handle);
    Ok(if first { Answer::fail(WinError::FILE_NOT_FOUND, handle) } else { Answer::new(handle) })
}

/// DrawDibClose。
///
/// # 契約
/// - 拒む: NULL でも開いているものでもない HDRAWDIB
/// - 後: 閉じて TRUE。NULL なら FALSE。どちらも最後のエラーは変えない @test(prop_handles_open_and_close) @test(sake::guests drawdib::the_default_host_matches_windows)
///
/// # Errors
///
/// 知らない HDRAWDIB は拒む。
pub fn draw_dib_close(view: Dibs<'_>, (handle,): (DrawDib,)) -> Result<Answer, Halt> {
    let answer = closing(handle.0, view.open.contains(&handle.0)).ok_or(Halt::Refused(Msvfw32Case::UnknownDrawDib.into()))?;
    view.open.remove(&handle.0);
    Ok(Answer::new(answer))
}

/// gdi32 に頼む描き方。伸縮のモードを決めてから写す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint {
    /// 写し先の DC。
    pub dc: u32,
    /// 伸縮のモードを COLORONCOLOR にするか。
    pub set_mode: bool,
    /// 写すもの。写さなければ `None`。
    pub copy: Option<Blit>,
}

/// StretchDIBits で SRCCOPY する矩形と DIB。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blit {
    /// 写し先の左上。
    pub to: sake_geom::Point<i32>,
    /// 写し先の大きさ。
    pub size: Size<i32>,
    /// 元の左上 (下の行から数える)。
    pub from: sake_geom::Point<i32>,
    /// 元の大きさ。
    pub source: Size<i32>,
    /// 画素の番地。
    pub bits: u32,
    /// BITMAPINFOHEADER の番地。
    pub header: u32,
}

impl Ask for Paint {
    type Reply = ();
}

/// DrawDibDraw の引数の組。
type DrawArgs = (DrawDib, Hdc, Coord, Coord, Extent, Extent, Va, Va, Coord, Coord, Extent, Extent, Flags);

/// DrawDibDraw。
///
/// # 契約
/// - 拒む: NULL でも開いているものでもない HDRAWDIB、読めない見出し、[`draws`] と [`placed`] の拒むもの
/// - 後: DC の伸縮のモードを COLORONCOLOR にし (DDF_SAME_HDC なら変えない)、元の矩形 (画像の左上から) を写して TRUE。NULL の画素は見出しの続き。HDRAWDIB・DC・見出しが NULL か、上から下への並びなら FALSE。最後のエラーは変えない @test(prop_the_image_is_painted_as_asked) @test(sake::guests drawdib::the_default_host_matches_windows)
pub struct DrawDibDraw;

impl Operation for DrawDibDraw {
    type Args = DrawArgs;
    type State<'a> = Dibs<'a>;
    type Ask = Paint;
    type Next = Answer;

    fn start(mut view: Dibs<'_>, (handle, dc, x, y, width, height, header, bits, xs, ys, swidth, sheight, flags): DrawArgs) -> Result<Step<Paint, Answer>, Halt> {
        if handle.0 == 0 || dc.0 == 0 || header.get() == 0 {
            return Ok(Step::Done(Answer::new(FALSE)));
        }
        if !view.open.contains(&handle.0) {
            return Err(Halt::Refused(Msvfw32Case::UnknownDrawDib.into()));
        }
        let head = refuse_fault(view.guest.read::<12>(header), Msvfw32Case::UnreadableHeader)?;
        let other_form = || Halt::Refused(Msvfw32Case::OtherDrawForm.into());
        let &[size, width_of, height_of] = head.as_chunks::<4>().0 else { return Err(other_form()) };
        let image = Size { width: i32::from_le_bytes(width_of), height: i32::from_le_bytes(height_of) };
        if u32::from_le_bytes(size) != HEADER || image.width < 0 {
            return Err(other_form());
        }
        let draws = draws(flags.0).ok_or(Halt::Refused(Msvfw32Case::OtherDrawFlags.into()))?;
        let asked = Place { to: sake_geom::Point { x: x.0, y: y.0 }, size: Size { width: width.0, height: height.0 }, from: sake_geom::Point { x: xs.0, y: ys.0 }, source: Size { width: swidth.0, height: sheight.0 } };
        let place = placed(asked, image).ok_or_else(other_form)?;
        let set_mode = flags.0 & DDF_SAME_HDC == 0;
        let empty = place.size.width == 0 || place.size.height == 0 || place.source.width == 0 || place.source.height == 0;
        let answer = Answer::new(if image.height < 0 { FALSE } else { TRUE });
        let copy = (image.height >= 0 && draws && !empty).then(|| {
            let bits = if bits.get() == 0 { header.wrapping_add(HEADER) } else { bits };
            Blit { to: place.to, size: place.size, from: sake_geom::Point { x: place.from.x, y: place.below(image) }, source: place.source, bits: bits.get(), header: header.get() }
        });
        if !set_mode && copy.is_none() {
            return Ok(Step::Done(answer));
        }
        Ok(Step::Ask(Paint { dc: dc.0, set_mode, copy }, answer))
    }

    fn resume(_: Dibs<'_>, answer: Answer, (): ()) -> Result<Step<Paint, Answer>, Halt> {
        Ok(Step::Done(answer))
    }
}

#[cfg(kani)]
#[path = "handle_proofs.rs"]
mod proofs;
#[cfg(test)]
#[path = "call_tests.rs"]
mod tests;
