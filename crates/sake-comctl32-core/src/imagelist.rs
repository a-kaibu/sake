//! 画像の並び (ImageList) の覚えと、覚えを尋ねて壊す関数。
//!
//! 日本語版と英語版の Windows 実機 (comctl32 5.82、guest/imagelist.golden) で測った決まり。

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::strip::{Grain, Share};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;
use sake_winapi::portable::ImageInfoAt;
use sake_winapi::word::Word;
use sake_winapi::args::ImageList;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::Comctl32Case;
use crate::layout::cell;

pub mod drawing;
pub mod extract;
pub mod icons;
pub mod ink;
pub mod loading;
pub mod making;
pub mod overlay;
pub mod reading;
pub mod system;
pub mod writing;
#[cfg(test)]
mod world;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// Win32 の TRUE。
const TRUE: u32 = 1;
/// Win32 の FALSE。
const FALSE: u32 = 0;

/// 画像の並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct List {
    /// 画像の幅と高さ。
    pub size: [u32; 2],
    /// `ImageList_Write` が書く ILC_* の印。書く形を測っていない作り方の並びは `None`。
    pub flags: Option<u32>,
    /// 画像の数。
    pub count: u32,
    /// 帯が持てる画像の数。
    pub capacity: u32,
    /// 帯を伸ばすときに増やす数。
    pub grow: u32,
    /// 色の帯の画素の形。
    pub grain: Grain,
    /// 背景の色。
    pub background: u32,
    /// 色の帯。
    pub image: Hgdi,
    /// マスクの帯。
    pub mask: Option<Hgdi>,
    /// まだ画像を足していない DIB セクションの並びか (初めて足すと最後のエラーが変わる)。
    pub untouched: bool,
    /// 重ねの番号ごとの画像。
    pub overlays: BTreeMap<u32, overlay::Overlay>,
    /// 色表を混ぜた色 (16 色と 256 色の帯。`None` は一度も混ぜていない、全て黒の色表)。
    pub blend: Option<Blend>,
}

/// 並びが覚える、混ぜた色表の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Blend {
    /// 混ぜた前の色 (色なしは `CLR_NONE`)。
    pub fore: u32,
    /// 混ぜた割合。
    pub share: Share,
}

/// 並びの関数の借りるもの。
pub struct Lists<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 並び (ハンドルごと)。
    pub lists: &'a mut BTreeMap<u32, List>,
    /// 壊した並びのハンドル。
    pub destroyed: &'a mut BTreeSet<u32>,
    /// 全ての並びが分け合う作業用のビットマップの大きさ。
    pub bench: &'a mut [i32; 2],
    /// ImageList_GetIcon でアイコンを作ったことがあるか。
    pub extracted: &'a mut bool,
    /// システムのイメージ一覧 (絵の一辺の画素の数ごとのハンドル)。
    pub system: &'a mut BTreeMap<u32, u32>,
}

impl Lists<'_> {
    /// ハンドル `handle` の並び。NULL なら `None`。
    ///
    /// # Errors
    ///
    /// NULL でも並びでもないハンドル (Windows で測っていない) は扱わない使い方。
    pub fn list(&self, handle: ImageList) -> Result<Option<&List>, Halt> {
        if handle.0 == 0 {
            return Ok(None);
        }
        self.lists.get(&handle.0).map(Some).ok_or(Halt::Refused(Comctl32Case::UnknownList.into()))
    }
}

/// `ImageList_GetBkColor(並び)`。背景の色 (NULL なら 0)。最後のエラーは変えない。
///
/// # Errors
///
/// [`Lists::list`] の拒むもの。
pub fn get_bk_color(state: Lists<'_>, (handle,): (ImageList,)) -> Result<Answer, Halt> {
    Ok(Answer::new(match state.list(handle)? {
        Some(list) => list.background,
        None => 0,
    }))
}

/// `ImageList_GetImageCount(並び)`。画像の数 (NULL と壊した並びなら 0)。最後のエラーは変えない。
///
/// # Errors
///
/// 壊した並びを除く、[`Lists::list`] の拒むもの。
pub fn get_image_count(state: Lists<'_>, (handle,): (ImageList,)) -> Result<Answer, Halt> {
    if state.destroyed.contains(&handle.0) && !state.lists.contains_key(&handle.0) {
        return Ok(Answer::new(0));
    }
    Ok(Answer::new(match state.list(handle)? {
        Some(list) => list.count,
        None => 0,
    }))
}

/// `ImageList_GetIconSize(並び, 幅, 高さ)`。NULL の並びなら何も書かずに FALSE。他は画像の幅と高さを書いて TRUE。最後のエラーは変えない。
///
/// # Errors
///
/// [`Lists::list`] の拒むもの、並びがあって出力先のどちらかが NULL (Windows で測っていない) なら扱わない使い方、書けなければ例外。
pub fn get_icon_size(mut state: Lists<'_>, (handle, width, height): (ImageList, Va, Va)) -> Result<Answer, Halt> {
    let Some(size) = state.list(handle)?.map(|list| list.size) else { return Ok(Answer::new(FALSE)) };
    if width.get() == 0 || height.get() == 0 {
        return Err(Halt::Refused(Comctl32Case::NullSizeOut.into()));
    }
    for (at, value) in [width, height].into_iter().zip(size) {
        state.guest.write(at, &value.to_le_bytes())?;
    }
    Ok(Answer::new(TRUE))
}

/// `ImageList_GetImageInfo(並び, 番号, IMAGEINFO)`。番号が画像の数の外なら何も書かずに FALSE。他は帯の二つのハンドル (マスクが無ければ
/// NULL) と [`cell`] の枠を書いて TRUE (使わない二つの欄は書かない)。最後のエラーは変えない。
///
/// # Errors
///
/// NULL の並び (Windows で測っていない) と [`Lists::list`] の拒むもの、書けなければ例外。
pub fn get_image_info(mut state: Lists<'_>, (handle, index, info): (ImageList, sake_winapi::args::Index, ImageInfoAt)) -> Result<Answer, Halt> {
    let list = state.list(handle)?.ok_or(Halt::Refused(Comctl32Case::UnknownList.into()))?;
    // 負の番号は符号の無い値で数の外になる (数は 16 ビット)。
    if index.0 >= list.count {
        return Ok(Answer::new(FALSE));
    }
    let mask = match list.mask {
        Some(mask) => mask.0,
        None => 0,
    };
    // ハンドルは番地の幅で、x64 の上の 32 ビットは 0。枠は二つのハンドルと使わない二つの欄の後。
    let (handles, rect_at) = match info.width() {
        Word::Narrow => ([list.image.0, mask].map(u32::to_le_bytes).concat(), 16),
        Word::Wide => ([u64::from(list.image.0), u64::from(mask)].map(u64::to_le_bytes).concat(), 24),
    };
    let rect = cell(index.0, list.size.into()).map(u32::to_le_bytes).concat();
    for (at, bytes) in [(info.at(), handles), (info.at().wrapping_add(rect_at), rect)] {
        state.guest.write(at, &bytes)?;
    }
    Ok(Answer::new(TRUE))
}

/// 帯のビットマップを消す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeleteBitmap(pub Hgdi);

impl Ask for DeleteBitmap {
    type Reply = ();
}

/// `ImageList_Destroy(並び)`。NULL なら FALSE。他は並びと帯のビットマップを消して TRUE。最後のエラーは変えない。
pub struct Destroy;

impl Operation for Destroy {
    type Args = (ImageList,);
    type State<'a> = Lists<'a>;
    type Ask = DeleteBitmap;
    type Next = Option<u32>;

    fn start(state: Lists<'_>, (handle,): (ImageList,)) -> Result<Step<DeleteBitmap, Self::Next>, Halt> {
        let Some((image, mask)) = state.list(handle)?.map(|list| (list.image, list.mask)) else { return Ok(Step::Done(Answer::new(FALSE))) };
        state.lists.remove(&handle.0);
        state.destroyed.insert(handle.0);
        if state.lists.is_empty() {
            *state.bench = [0, 0];
        }
        Ok(Step::Ask(DeleteBitmap(image), mask.map(|mask| mask.0)))
    }

    fn resume(_: Lists<'_>, rest: Option<u32>, (): ()) -> Result<Step<DeleteBitmap, Option<u32>>, Halt> {
        Ok(match rest {
            Some(mask) => Step::Ask(DeleteBitmap(Hgdi(mask)), None),
            None => Step::Done(Answer::new(TRUE)),
        })
    }
}
