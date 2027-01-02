//! 画像の並びを作り、画像を足し、消し、背景の色と大きさを替える関数。
//!
//! 日本語版の Windows 実機 (comctl32 5.82、guest/imageops.golden・guest/imageextra.golden) で測った決まり:
//! - 帯の画素の形は ILC_* の色の印で決まる: 印なしと 4 は VGA の 16 色、8 は中間調のパレットの 256 色、0x10 は 5・5・5、
//!   0x18 は 24 ビット、0x20 は 32 ビットの DIB セクション、0xFE は画面と同じ装置のビットマップ。
//! - 足した画像の、マスクが白い画素は 0 (背景の色があればその色) になる。マスクの NULL は全て黒と同じ。
//! - 背景の実の色を決めると、帯の左上の画素に色を置いて戻すので、その画素の上の 8 ビットが 0 になる。

use sake_ordered::BTreeMap;
use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::strip::{Grain, Place, Stamp};
use sake_gdi32_core::surface::{Depth, Rgb};
use sake_geom::Size;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Color, DataLength, Extent, Flags, Hbitmap, ImageList};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::Comctl32Case;
use crate::imagelist::ink::{Bitmap, Cmd, Request, Script, Shape, Strips, Target, Told};
use crate::imagelist::{List, Lists};
use crate::layout::{Adding, Capacity, Cut, Images, capacities, expanse, frame, room};
use crate::pixels::{CLR_NONE, Key, colour_bits, under};

mod editing;
mod next;
mod overlay;
#[cfg(test)]
mod tests;

pub use editing::{Remove, Replace, SetBkColor, SetIconSize};
pub use overlay::{SetImageCount, SetOverlayImage};
pub use next::{Next, Noted, Stored};
pub(crate) use next::resume;

/// 画像を足せなかった答え。
pub const NOT_ADDED: u32 = u32::MAX;
/// 作った帯の、持てる数の他の枠の数 (混ぜた画像を作る所)。
pub const SPARE: u32 = 1;
/// マスクのある並びの印。
const ILC_MASK: u32 = 1;
/// ImageList_Create が受ける印: 下の 8 ビットと 0x100・ILC_PALETTE (0x800)・ILC_MIRROR (0x2000)。版 5.82 では 0x100・0x800・
/// 0x2000 は並びも描いた画素も変えない (Windows 実機 guest/imageflags.golden)。
pub const ACCEPTED: u32 = 0x29FF;

/// 印 `flags` の並びの、帯の画素の形とマスクの有無。作れない印は `None` (ImageList_Create は NULL で、最後のエラーは変えない)。
///
/// # 契約
/// - 拒む: [`ACCEPTED`] の外の印と、色の形でない印は `None` @test(sake::guests imageflags::the_default_host_matches_windows)
/// - 後: 色の印の表の形と、ILC_MASK があれば真 @kani(imagelist_flags) @test(sake::guests imageops::the_default_host_matches_windows)
#[must_use]
pub const fn shape_of(flags: u32) -> Option<(Grain, bool)> {
    if flags & !ACCEPTED != 0 {
        return None;
    }
    let grain = match colour_bits(flags) {
        0 | 4 => Grain::Section(Depth::Indexed4),
        8 => Grain::Section(Depth::Indexed8),
        0x10 => Grain::Section(Depth::Rgb555),
        0x18 => Grain::Section(Depth::Rgb24),
        0x20 => Grain::Section(Depth::Rgb32),
        0xFE => Grain::Screen,
        _ => return None,
    };
    Some((grain, flags & ILC_MASK != 0))
}

/// 作った並びが覚える印 `flags`。色の形を指さない印は 4 ビット (ILC_COLOR4) になる (Windows 実機 guest/imagewrite.golden)。
///
/// # 契約
/// - 後: 色の形が 0 なら 4 を足し、他はそのまま @test(sake::guests imagewrite::the_default_host_matches_windows)
#[must_use]
pub const fn stored_flags(flags: u32) -> u32 {
    if colour_bits(flags) == 0 { flags | 4 } else { flags }
}

/// 形 `grain` で画像 `cells` 枚の枠のある色の帯と、`masked` ならマスクの帯を作る手順。
pub fn strips(script: &mut Script, grain: Grain, masked: bool, size: [u32; 2], cells: u32) -> Strips {
    let (width, height) = expanse(size.into(), cells);
    let size = Size { width, height };
    let image = script.make(grain, size);
    let mask = masked.then(|| script.make(Grain::Mono, size));
    Strips { image, mask }
}

/// 並び `list` の画像の幅。
///
/// # Errors
///
/// 幅か高さが 0 以下の並び (ImageList_SetIconSize で作れる。足すと Windows で測っていない)。
pub fn solid_width(list: &List) -> Result<u32, Halt> {
    if list.size.iter().any(|side| side.cast_signed() <= 0) { Err(Halt::Refused(Comctl32Case::FlatList.into())) } else { Ok(list.size[0]) }
}

/// 帯の枠の画像の、マスクの白い画素を `color` にする手順。
pub fn tint(script: &mut Script, list: &List, strips: Strips, index: u32, color: Rgb) {
    let Some(mask) = strips.mask else { return };
    let (at, size) = frame(index, list.size);
    script.push(Cmd::Tint { bitmap: strips.image, mask, place: Place { to: at, size, from: at }, color });
}

/// 写す手順。
pub fn stamp(script: &mut Script, onto: Bitmap, source: Bitmap, place: Place, stamp: Stamp) {
    script.push(Cmd::Stamp { onto: Target::Bitmap(onto), source: Target::Bitmap(source), place, stamp });
}

/// 並び `list` の帯に `more` 枚を足す場所を作る手順。替えた帯があれば、それを返す。
pub fn make_room(script: &mut Script, list: &mut List, more: u32) -> Option<Strips> {
    let capacity = room(Adding { capacity: list.capacity, count: list.count, more, grow: list.grow });
    if capacity == list.capacity {
        return None;
    }
    Some(regrow(script, list, capacity))
}

/// 帯を持てる数 `capacity` のものに写し替える手順。
fn regrow(script: &mut Script, list: &mut List, capacity: u32) -> Strips {
    let old = Strips::of(list);
    let new = strips(script, list.grain, list.mask.is_some(), list.size, capacity.saturating_add(SPARE));
    for (onto, source) in new.bitmaps().into_iter().zip(old.bitmaps()) {
        script.push(Cmd::CopyAll { onto, source });
        script.push(Cmd::Delete(source));
    }
    list.capacity = capacity;
    new
}

/// 画像を足す先の並び。NULL の並びかビットマップなら `None`。
fn target(state: &Lists<'_>, handle: ImageList, image: Hbitmap) -> Result<Option<List>, Halt> {
    let Some(list) = state.list(handle)? else { return Ok(None) };
    Ok((image.0 != 0).then(|| List::clone(list)))
}

/// 並びへ足すビットマップ。
#[derive(Clone, Copy)]
struct Source {
    image: Bitmap,
    width: u32,
    mask: Option<Bitmap>,
}

/// 並びへ、ビットマップを横に切った画像を足す手順。画像が一つも取れなければ `None`。
fn append(script: &mut Script, mut list: List, source: Source) -> Result<Option<Stored>, Halt> {
    let cut = Cut { width: source.width, each: solid_width(&list)? };
    let more = cut.pictures();
    if more == 0 {
        return Ok(None);
    }
    let first = list.count;
    let made = script.made();
    let stretched = make_room(script, &mut list, more);
    let slot = stretched.map(|_| made);
    let held = stretched.absent(Absent::Unset, Strips::of(&list));
    for step in 0..more {
        let (to, size) = frame(Images(first).after(step), list.size);
        let (from, _) = frame(0, list.size);
        let place = Place { to, size, from: (cut.left(step), from.1) };
        stamp(script, held.image, source.image, place, Stamp::Copy);
        if let (Some(strip), Some(mask)) = (held.mask, source.mask) {
            stamp(script, strip, mask, place, Stamp::Copy);
            stamp(script, held.image, strip, Place { to, size, from: to }, Stamp::Without);
            if list.background != CLR_NONE {
                tint(script, &list, held, Images(first).after(step), under(list.background));
            }
        }
    }
    list.count = Images(first).after(more);
    let touched = std::mem::replace(&mut list.untouched, false);
    Ok(Some(Stored { list: Box::new(list), slot: slot.map(|slot| u32::try_from(slot).map_err(|_| broken("帯の番号"))).transpose()?, value: first, noted: touched.then_some(Noted::Handle) }))
}

/// 起こらないはずの状態。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 足す手順を頼みにする。
fn stored(script: Script, api: &'static str, handle: ImageList, stored: Option<Stored>) -> Step<Request, Next> {
    match stored {
        Some(stored) => Step::Ask(script.run(api), Next::Store(handle.0, stored)),
        None => Step::Done(Answer::new(NOT_ADDED)),
    }
}

/// 作って変える関数の始め方。続きはどれも同じ。
pub trait Begin {
    /// 引数。
    type Args: PortableArgs;

    /// 始め。
    ///
    /// # Errors
    ///
    /// 関数の拒むもの。
    fn begin(state: Lists<'_>, args: Self::Args) -> Result<Step<Request, Next>, Halt>;
}

/// 始め方 `B` の、作って変える関数。
pub struct Making<B>(PhantomData<B>);

impl<B: Begin> Operation for Making<B> {
    type Args = B::Args;
    type State<'a> = Lists<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(state: Lists<'_>, args: B::Args) -> Result<Step<Request, Next>, Halt> {
        B::begin(state, args)
    }

    fn resume(state: Lists<'_>, rest: Next, told: Told) -> Result<Step<Request, Next>, Halt> {
        next::resume(state, rest, told)
    }
}

/// `ImageList_Create(幅, 高さ, 印, 始めの数, 増やす数)`。
///
/// 幅か高さが 0 以下か、色の形でない印なら NULL。他は画像の無い、背景の色の無い並びのハンドル。最後のエラーは変えない。
pub struct Create;

impl Begin for Create {
    type Args = (Extent, Extent, Flags, DataLength, DataLength);

    fn begin(_: Lists<'_>, (width, height, flags, initial, grow): Self::Args) -> Result<Step<Request, Next>, Halt> {
        if width.0 <= 0 || height.0 <= 0 {
            return Ok(Step::Done(Answer::new(0)));
        }
        let Some((grain, masked)) = shape_of(flags.0) else { return Ok(Step::Done(Answer::new(0))) };
        let size = [width.0, height.0].map(i32::cast_unsigned);
        let Capacity { initial: capacity, grow } = capacities(Capacity { initial: initial.0, grow: grow.0 });
        let mut script = Script::default();
        strips(&mut script, grain, masked, size, capacity.saturating_add(SPARE));
        let list = List { flags: Some(stored_flags(flags.0)), size, count: 0, capacity, grow, grain, background: CLR_NONE, image: Hgdi(0), mask: masked.then_some(Hgdi(0)), untouched: grain != Grain::Screen, overlays: BTreeMap::new(), blend: None };
        Ok(Step::Ask(script.run("ImageList_Create"), Next::Created(Box::new(list))))
    }
}

/// `ImageList_Add(並び, 色, マスク)`: ビットマップを横に切って画像を足す。
///
/// 並びか色が NULL か、色の幅が画像より狭ければ -1。他は幅に入る数の画像を足して始めの番号を返す。DIB セクションの並びに初めて足すと
/// 最後のエラーを ERROR_INVALID_HANDLE にする。
pub struct Add;

impl Begin for Add {
    type Args = (ImageList, Hbitmap, Hbitmap);

    fn begin(state: Lists<'_>, (handle, image, mask): Self::Args) -> Result<Step<Request, Next>, Halt> {
        if target(&state, handle, image)?.is_none() {
            return Ok(Step::Done(Answer::new(NOT_ADDED)));
        }
        let probe = Request::Probe { api: "ImageList_Add", bitmap: Hgdi(image.0) };
        Ok(Step::Ask(probe, Next::Add { handle: handle.0, image: image.0, mask: mask.0 }))
    }
}

/// `ImageList_AddMasked(並び, 色, 透かす色)`: 透かす色の画素からマスクを作り、元のビットマップのその画素を黒にしてから足す。
///
/// 並びか色が NULL なら -1 で何も変えない。
pub struct AddMasked;

impl Begin for AddMasked {
    type Args = (ImageList, Hbitmap, Color);

    fn begin(state: Lists<'_>, (handle, image, color): Self::Args) -> Result<Step<Request, Next>, Halt> {
        if target(&state, handle, image)?.is_none() {
            return Ok(Step::Done(Answer::new(NOT_ADDED)));
        }
        if Key::of(color.0).is_none() {
            return Err(Halt::Refused(Comctl32Case::MaskColor.into()));
        }
        let probe = Request::Probe { api: "ImageList_AddMasked", bitmap: Hgdi(image.0) };
        Ok(Step::Ask(probe, Next::Masked { handle: handle.0, image: image.0, color: color.0 }))
    }
}

/// 形の分かったビットマップを並びへ足す。
pub(crate) fn add(state: &Lists<'_>, handle: ImageList, image: Hgdi, mask: u32, shape: Shape) -> Result<Step<Request, Next>, Halt> {
    let list = state.list(handle)?.ok_or(broken("足す並び"))?.clone();
    let mut script = Script::default();
    let source = Source { image: Bitmap::Held(image), width: shape.size.0, mask: (mask != 0).then_some(Bitmap::Held(Hgdi(mask))) };
    let appended = append(&mut script, list, source)?;
    Ok(stored(script, "ImageList_Add", handle, appended))
}

/// 透かす色のマスクを作ってから並びへ足す。
pub(crate) fn add_masked(state: &Lists<'_>, handle: ImageList, image: Hgdi, color: u32, shape: Shape) -> Result<Step<Request, Next>, Halt> {
    if !matches!(shape.depth, Depth::Rgb24 | Depth::Rgb32) {
        return Err(Halt::Refused(Comctl32Case::MaskSourceDepth.into()));
    }
    let key = Key::of(color).ok_or(broken("透かす色"))?;
    let list = state.list(handle)?.ok_or(broken("足す並び"))?.clone();
    let mut script = Script::default();
    let mask = script.make(Grain::Mono, Size { width: shape.size.0, height: shape.size.1 });
    script.push(Cmd::Key { image: Bitmap::Held(image), mask, key, size: shape.size });
    let source = Source { image: Bitmap::Held(image), width: shape.size.0, mask: Some(mask) };
    let appended = append(&mut script, list, source)?;
    script.push(Cmd::Delete(mask));
    Ok(match appended {
        Some(appended) => Step::Ask(script.run("ImageList_AddMasked"), Next::Store(handle.0, appended)),
        None => Step::Ask(script.run("ImageList_AddMasked"), Next::Refused),
    })
}
