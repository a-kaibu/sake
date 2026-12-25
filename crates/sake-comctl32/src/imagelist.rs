//! 画像の並び (ImageList)。
//!
//! 日本語版と英語版の Windows 実機 (comctl32 5.82、guest/imagelist.golden) で測った決まり:
//! - `ImageList_Read` は IStream の Read を次の大きさで順に呼ぶ: 見出し 28、色の帯の BITMAPFILEHEADER 14・
//!   BITMAPINFOHEADER 40・色表 (8 ビット以下)・画素、ILC_MASK ならマスクの帯の同じ四つ、色の形が ILC_COLORDDB なら
//!   終わりに 22。画素は 4096 バイトに入る行の数ずつ読むが、ILC_COLOR32 の色の帯は一度に読む。
//! - Read が失敗 (負の HRESULT) を返せば NULL。S_FALSE は成功と同じで、短い分は中身で決まる。見出しの目印が `IL` か版が
//!   0x0101 でなければ 28 バイトで、帯の目印が `BM` でなければその 14 バイトで、NULL。
//! - ILC_COLORDDB の色の帯は 32 ビットの装置のビットマップ、ILC_COLOR32 は DIB セクション、マスクは白黒の装置の
//!   ビットマップ。帯は横に 4 枚ずつ並ぶ。
//! - 最後のエラーは、プロセスで初めて並びを作ったときだけ 0 にする。他は変えない。

pub(super) mod drawing;
pub(super) mod making;
#[cfg(kani)]
mod proofs;

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::{ImageList, Index};
use sake::win::callback::{Arg, Callback};
use crate::Next;
use sake::win::leaf;
use crate::cases::Comctl32Case;
use crate::{Comctl32, needs};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::gdi32::Hgdi;
use sake::win::gdi32::draw::{Grain, Share};
use sake::win::gdi32::surface::Depth;
use sake::win::gdi32::packed::{self, Coding, Header};
use sake::win::pixels::read_le;
use sake::win::state;

/// 画像の並びの関数。
pub static APIS: [Api; 6] = [
    api!(Comctl32, "ImageList_Destroy", image_list_destroy),
    api!(Comctl32, "ImageList_GetBkColor", image_list_get_bk_color),
    api!(Comctl32, "ImageList_GetIconSize", image_list_get_icon_size),
    api!(Comctl32, "ImageList_GetImageCount", image_list_get_image_count),
    api!(Comctl32, "ImageList_GetImageInfo", image_list_get_image_info),
    api!(Comctl32, "ImageList_Read", image_list_read, loads Metrics),
];

/// 関数の名前。
const READ: &str = "ImageList_Read";
/// 最初の並びのハンドル。
const FIRST_LIST: u32 = 0x00E0_0008;
/// 並びのハンドルの間。
const LIST_STEP: u32 = 8;
/// 帯に横に並ぶ画像の数。
const COLUMNS: u32 = 4;
/// 見出しの大きさ。
const HEAD_LEN: u32 = 28;
/// BITMAPFILEHEADER の大きさ。
const FILE_LEN: u32 = 14;
/// BITMAPINFOHEADER の大きさ。
const INFO_LEN: u32 = 40;
/// ILC_COLORDDB の並びの終わりに読む大きさ。
const TAIL_LEN: u32 = 22;
/// 画素を一度に読む大きさの上限。
const CHUNK: u32 = 4096;
/// 見出しの目印 (`IL`)。
const MAGIC: u32 = 0x4C49;
/// 見出しの版。
const VERSION: u32 = 0x0101;
/// 帯の目印 (`BM`)。
const BITMAP_MAGIC: u32 = 0x4D42;
/// IStream::Read の、IStream の表の中の位置 (4 番目)。
const READ_SLOT: u32 = 12;

/// 画像の並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct List {
    /// 画像の幅と高さ。
    #[save(1)]
    size: [u32; 2],
    /// 画像の数。
    #[save(2)]
    count: u32,
    /// 帯が持てる画像の数。
    #[save(3)]
    capacity: u32,
    /// 帯を伸ばすときに増やす数 (流れから読んだ並びは `None`)。
    #[save(4)]
    grow: Option<u32>,
    /// 色の帯の画素の形。
    #[save(5)]
    grain: Grain,
    /// 背景の色。
    #[save(6)]
    background: u32,
    /// 色の帯。
    #[save(7)]
    image: Hgdi,
    /// マスクの帯。
    #[save(8)]
    mask: Option<Hgdi>,
    /// まだ画像を足していない DIB セクションの並びか (初めて足すと最後のエラーが変わる)。
    #[save(9)]
    untouched: bool,
    /// 色表を混ぜた色 (16 色と 256 色の帯。`None` は一度も混ぜていない、全て黒の色表)。
    #[save(10)]
    blend: Option<Blend>,
}

/// 並びが覚える、混ぜた色表の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Blend {
    /// 混ぜた前の色 (色なしは CLR_NONE)。
    #[save(1)]
    fore: u32,
    /// 混ぜた割合。
    #[save(2)]
    share: Share,
}

/// 流れの見出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Head {
    /// 画像の数。
    #[save(1)]
    count: u32,
    /// 帯が持てる画像の数。
    #[save(2)]
    capacity: u32,
    /// 画像の幅と高さ。
    #[save(3)]
    size: [u32; 2],
    /// 背景の色。
    #[save(4)]
    background: u32,
    /// 並びの形。
    #[save(5)]
    kind: Kind,
}

/// 並びの形 (見出しの ILC_* の印)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Kind {
    /// ILC_COLORDDB と ILC_MASK (0x10FF): 装置のビットマップとマスク。
    #[save(1)]
    Device,
    /// ILC_COLOR32 と ILC_MASK (0x21): DIB セクションとマスク。
    #[save(2)]
    SectionMasked,
    /// ILC_COLOR32 (0x20): DIB セクションだけ。
    #[save(3)]
    Section,
}

/// 帯。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Strip {
    /// 色。
    #[save(1)]
    Color,
    /// マスク。
    #[save(2)]
    Mask,
}

/// 流れの中の、次に読む部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Part {
    /// 見出し。
    #[save(1)]
    Head,
    /// 帯の BITMAPFILEHEADER。
    #[save(2)]
    File(#[save(1)] Strip),
    /// 帯の BITMAPINFOHEADER。
    #[save(3)]
    Info(#[save(1)] Strip),
    /// 帯の色表。
    #[save(4)]
    Table(#[save(1)] Strip),
    /// 帯の画素。
    #[save(5)]
    Bits(#[save(1)] Strip),
    /// 終わりの 22 バイト。
    #[save(6)]
    Tail,
}

/// 帯の画素の読み取り。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Gather {
    /// 読んだ BITMAPINFOHEADER と色表と画素。帯の形は見出しから決まる ([`Gather::layout`])。
    #[save(1)]
    bytes: Vec<u8>,
    /// 残りの画素のバイト数。
    #[save(2)]
    left: u32,
    /// 画素を直に読み込む DIB セクションのメモリ。
    #[save(3)]
    direct: Option<Va>,
}

impl Gather {
    /// 帯の形。
    fn layout(&self) -> Result<packed::Layout, End> {
        match packed::header_of(&self.bytes) {
            Header::Layout(layout) => Ok(layout),
            Header::TopDown(_) | Header::Unmeasured(_) => Err(state("画像の並びの帯の見出し")),
        }
    }
}

/// ImageList_Read の途中の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// IStream。
    #[save(1)]
    stream: u32,
    /// 今読んでいる部分。
    #[save(2)]
    part: Part,
    /// 見出し (読んだ後)。
    #[save(3)]
    head: Option<Head>,
    /// 今の帯。
    #[save(4)]
    gather: Option<Gather>,
    /// 作った色の帯。
    #[save(5)]
    image: Option<Hgdi>,
    /// 作ったマスクの帯。
    #[save(6)]
    mask: Option<Hgdi>,
}

/// 見出しの読み方の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opening {
    /// 並びの見出し。
    Head(Head),
    /// 目印か版が違う (NULL)。
    Refused,
    /// Windows で測っていない形。
    Unmeasured,
}

/// 28 バイトの見出し `bytes` の読み方。
///
/// # 契約
/// - 後: 目印が `IL` で版が 0x0101 でなければ `Refused`、印が 0x10FF・0x21・0x20 の他か、大きさか持てる数が 0 なら `Unmeasured`、他は欄の値 @kani(imagelist_opening) @test(sake::guests imagelist::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (届かない欄は 0)
fn opening(bytes: &[u8]) -> Opening {
    let half = |at: usize| read_le(bytes, at, 2).unwrap_or(0);
    if half(0) != MAGIC || half(2) != VERSION {
        return Opening::Refused;
    }
    let kind = match half(18) {
        0x10FF => Kind::Device,
        0x0021 => Kind::SectionMasked,
        0x0020 => Kind::Section,
        _ => return Opening::Unmeasured,
    };
    let (capacity, size) = (half(6), [half(10), half(12)]);
    if capacity == 0 || size.contains(&0) {
        return Opening::Unmeasured;
    }
    Opening::Head(Head { count: half(4), capacity, size, background: read_le(bytes, 14, 4).unwrap_or(0), kind })
}

/// 部分 `part` を読み終えた後の部分。
///
/// # 契約
/// - 拒む: 最後の部分の後は `None`
/// - 後: 見出し、色の帯、(`Section` でなければ) マスクの帯、(`Device` なら) 終わりの 22 バイトの順。帯は BITMAPFILEHEADER・BITMAPINFOHEADER・(`indexed` なら) 色表・画素の順 @kani(imagelist_order) @test(sake::guests imagelist::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙を写すだけ
const fn after(part: Part, kind: Kind, indexed: bool) -> Option<Part> {
    match (part, kind) {
        (Part::Head, _) => Some(Part::File(Strip::Color)),
        (Part::File(strip), _) => Some(Part::Info(strip)),
        (Part::Info(strip), _) => Some(if indexed { Part::Table(strip) } else { Part::Bits(strip) }),
        (Part::Table(strip), _) => Some(Part::Bits(strip)),
        (Part::Bits(Strip::Color), Kind::Device | Kind::SectionMasked) => Some(Part::File(Strip::Mask)),
        (Part::Bits(Strip::Mask), Kind::Device) => Some(Part::Tail),
        (Part::Bits(Strip::Color), Kind::Section) | (Part::Bits(Strip::Mask), Kind::SectionMasked | Kind::Section) | (Part::Tail, _) => None,
    }
}

/// 一行 `row` バイトの画素の残り `left` バイトのうち、一度に読む大きさ。
///
/// # 契約
/// - 拒む: 一行が 0 か 4096 を超えれば (測っていない) `None`
/// - 後: 4096 に入る行の数だけのバイト数と残りの小さい方 @kani(imagelist_chunk) @test(sake::guests imagelist::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (割って掛けるだけ)
fn chunk(row: u32, left: u32) -> Option<u32> {
    let whole = CHUNK.checked_div(row)?.checked_mul(row)?;
    if whole == 0 { None } else { Some(if left < whole { left } else { whole }) }
}

/// 帯の中の `index` 番目の画像の枠 (左・上・右・下)。
///
/// # 契約
/// - 後: 横に 4 枚ずつ並ぶ帯の枠 (あふれは飽和) @kani(imagelist_cell) @test(sake::guests imagelist::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (掛けて足すだけ)
const fn cell(index: u32, [width, height]: [u32; 2]) -> [u32; 4] {
    let left = (index % COLUMNS).saturating_mul(width);
    let top = (index / COLUMNS).saturating_mul(height);
    [left, top, left.saturating_add(width), top.saturating_add(height)]
}

/// BITMAPINFOHEADER `bytes` の、見出し `head` の並びの帯 `strip` としての形。
///
/// # 契約
/// - 拒む: 大きさの欄が 40 でなければ `Ok(None)` (ImageList_Read は NULL)。見出しと違う大きさの帯、使う色の数の欄が 0 でない帯、色の帯が 8・24・32 ビット (DIB セクションは 32 ビット) の BI_RGB でないもの、マスクが 1 ビットの BI_RGB でないものは、測っていないので `StripShape`
/// - 後: 帯の形 @test(sake::guests imagelist::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (届かない欄は 0)
fn strip_shape(bytes: &[u8], head: &Head, strip: Strip) -> Result<Option<packed::Layout>, Comctl32Case> {
    if read_le(bytes, 0, 4) != Some(INFO_LEN) {
        return Ok(None);
    }
    let Header::Layout(layout) = packed::header_of(bytes) else { return Err(Comctl32Case::StripShape) };
    let measured = match (strip, head.kind) {
        (Strip::Color, Kind::Device) => matches!(layout.coding, Coding::Indexed(8) | Coding::Rgb24 | Coding::Rgb32),
        (Strip::Color, Kind::SectionMasked | Kind::Section) => layout.coding == Coding::Rgb32,
        (Strip::Mask, _) => layout.coding == Coding::Indexed(1),
    };
    let [width, height] = head.size;
    let rows = head.capacity.div_ceil(COLUMNS);
    let fits = layout.width == width.saturating_mul(COLUMNS) && layout.height == height.saturating_mul(rows);
    if measured && fits && read_le(bytes, 32, 4) == Some(0) { Ok(Some(layout)) } else { Err(Comctl32Case::StripShape) }
}

/// 今の部分を読む IStream::Read の呼び出し。
///
/// # 契約
/// - 拒む: 帯の無い帯の部分 (内部の不変条件の違反)、[`chunk`] の拒む行の幅なら `End`
/// - 後: IStream の表の Read を、置き場所 (スタックの上の 0 の並びか DIB セクションのメモリ)、読む大きさ、NULL で呼ぶ。IStream か表を読めなければ access violation の答え @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
fn ask(ctx: &mut Ctx<'_, '_, Comctl32>, reading: Reading) -> Result<Reply, End> {
    let gather = || reading.gather.as_ref().ok_or(state("画像の並びの帯"));
    let mut target = None;
    let bytes = match reading.part {
        Part::Head => HEAD_LEN,
        Part::File(_) => FILE_LEN,
        Part::Info(_) => INFO_LEN,
        Part::Table(_) => gather()?.layout()?.palette_bytes(),
        Part::Bits(_) => {
            let gather = gather()?;
            target = gather.direct;
            if target.is_some() {
                gather.left
            } else {
                let layout = gather.layout()?;
                let row = layout.bits_len.checked_div(layout.height).unwrap_or(0);
                chunk(row, gather.left).ok_or(unsupported(READ, Comctl32Case::StripShape))?
            }
        }
        Part::Tail => TAIL_LEN,
    };
    let [table] = match ctx.read_or_raise::<[u32; 1]>(Va::new(reading.stream))? {
        Ok(table) => table,
        Err(reply) => return Ok(reply),
    };
    let [read] = match ctx.read_or_raise::<[u32; 1]>(Va::new(table.wrapping_add(READ_SLOT)))? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let place = target.map_or_else(|| Arg::Block(vec![0; host_len(bytes)]), |at| Arg::Value(at.get()));
    let args = vec![Arg::Value(reading.stream), place, Arg::Value(bytes), Arg::Value(0)];
    Ok(Reply::Call(Callback { target: read, args, then: leaf::then::<Comctl32>(&Next::Read(Box::new(reading))) }))
}

/// 作りかけの帯を消して NULL を返す。
///
/// # 契約
/// - 拒む: ビットマップを消せなければ `End`
/// - 後: 作った帯が無く、答えは NULL。最後のエラーは変えない @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 色の帯を消した後で止まる
fn abandon(ctx: &mut Ctx<'_, '_, Comctl32>, reading: &Reading) -> Result<Reply, End> {
    for bitmap in [reading.image, reading.mask].into_iter().flatten() {
        needs::delete_bitmap(ctx, bitmap)?;
    }
    Ok(Reply::Return(0))
}

/// 読み終えた帯のビットマップを作る。
///
/// # 契約
/// - 拒む: 画素が足りなければ `End` (内部の不変条件の違反)、ビットマップを作れなければ `Limit`
/// - 後: 色の帯かマスクの帯のハンドルを `reading` に置く。DIB セクションの帯は画素を既に持つ @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx, reading
/// - 失敗: 変えうる ctx, reading — ビットマップを作る途中で止まる
fn finish_strip(ctx: &mut Ctx<'_, '_, Comctl32>, reading: &mut Reading, strip: Strip) -> Result<(), End> {
    let gather = reading.gather.take().ok_or(state("画像の並びの帯"))?;
    if gather.direct.is_some() {
        return Ok(());
    }
    let layout = gather.layout()?;
    let (width, height) = (layout.width, layout.height);
    let pixels = packed::decode(&layout, &gather.bytes).ok_or(state("画像の並びの帯の画素"))?;
    match strip {
        Strip::Color => reading.image = Some(needs::color_bitmap(ctx, width, height, pixels)?),
        Strip::Mask => {
            if pixels.colors.iter().any(|color| !matches!(color.colorref(), 0 | 0x00FF_FFFF)) {
                return Err(unsupported(READ, Comctl32Case::StripShape));
            }
            reading.mask = Some(needs::mask_bitmap(ctx, width, height, pixels)?);
        }
    }
    Ok(())
}

/// IStream::Read が `result` を返して `contents` に読んだ後の続き。
///
/// # 契約
/// - 拒む: 測っていない見出しと帯の形、ビットマップを作れなければ `End`
/// - 後: 失敗の HRESULT か、目印の違う見出しか帯なら NULL。まだ読む部分があれば次の Read を呼ぶ。読み終えれば並びを覚えてハンドルを返し、プロセスで初めてなら最後のエラーを 0 にする @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯のビットマップを作った後で止まる
///
/// 篩型で絞らない: ゲストの手続きの答えはどの値でも (符号で分けるだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, Reading, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(crate) fn read_returned(ctx: &mut Ctx<'_, '_, Comctl32>, mut reading: Reading, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    if result.cast_signed() < 0 {
        return abandon(ctx, &reading);
    }
    let bytes = contents.first().map_or(&[][..], Vec::as_slice);
    let mut indexed = false;
    match reading.part {
        Part::Head => match opening(bytes) {
            Opening::Head(head) => reading.head = Some(head),
            Opening::Refused => return abandon(ctx, &reading),
            Opening::Unmeasured => return Err(unsupported(READ, Comctl32Case::OtherListHead)),
        },
        Part::File(_) => {
            if read_le(bytes, 0, 2) != Some(BITMAP_MAGIC) {
                return abandon(ctx, &reading);
            }
        }
        Part::Info(strip) => {
            let head = reading.head.ok_or(state("画像の並びの見出し"))?;
            let Some(layout) = strip_shape(bytes, &head, strip).map_err(|case| unsupported(READ, case))? else {
                return abandon(ctx, &reading);
            };
            indexed = matches!(layout.coding, Coding::Indexed(_));
            let mut direct = None;
            if strip == Strip::Color && head.kind != Kind::Device {
                let (bitmap, bits) = needs::section_bitmap(ctx, READ, layout.width, layout.height)?;
                reading.image = Some(bitmap);
                direct = Some(bits);
            }
            reading.gather = Some(Gather { bytes: bytes.to_vec(), left: layout.bits_len, direct });
        }
        Part::Table(_) => reading.gather.as_mut().ok_or(state("画像の並びの帯"))?.bytes.extend_from_slice(bytes),
        Part::Bits(strip) => {
            let gather = reading.gather.as_mut().ok_or(state("画像の並びの帯"))?;
            gather.bytes.extend_from_slice(bytes);
            let got = if gather.direct.is_some() { gather.left } else { sake::guest::len32(bytes.len()).ok_or(state("画像の並びの帯の長さ"))? };
            gather.left = gather.left.saturating_sub(got);
            if gather.left > 0 {
                return ask(ctx, reading);
            }
            finish_strip(ctx, &mut reading, strip)?;
        }
        Part::Tail => {}
    }
    let head = reading.head.ok_or(state("画像の並びの見出し"))?;
    if let Some(part) = after(reading.part, head.kind, indexed) {
        reading.part = part;
        return ask(ctx, reading);
    }
    let image = reading.image.ok_or(state("画像の並びの色の帯"))?;
    let grain = match head.kind {
        Kind::Device => Grain::Screen,
        Kind::SectionMasked | Kind::Section => Grain::Section(Depth::Rgb32),
    };
    let list = List { size: head.size, count: head.count, capacity: head.capacity, grow: None, grain, background: head.background, image, mask: reading.mask, untouched: false, blend: None };
    let first = !std::mem::replace(&mut ctx.dll_mut().listed, true);
    let handle = ctx.dll_mut().insert_list(list).ok_or(End::Limit(kome::Resource::Objects))?;
    if first {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(handle))
}

/// 最も大きいハンドルが `last` のときの、次の並びのハンドル。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 並びが無ければ [`FIRST_LIST`]、他は `last` に [`LIST_STEP`] を足した、NULL でも今のどのハンドルでもない値 @kani(imagelist_handles)
///
/// 篩型で絞らない: ハンドルはどの値でも (あふれは断る)
fn next_list(last: Option<u32>) -> Option<u32> {
    last.map_or(Some(FIRST_LIST), |last| last.checked_add(LIST_STEP))
}

impl Comctl32 {
    /// 並びを覚えてハンドルを返す。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 新しいハンドルの並び @test(sake::guests imagelist::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号は足すだけ
    #[flux_rs::spec(fn(&mut Self, List) -> Option<u32>)]
    fn insert_list(&mut self, list: List) -> Option<u32> {
        let handle = next_list(self.lists.last_key_value().map(|(last, _)| *last))?;
        self.lists.insert(handle, list);
        Some(handle)
    }
}

/// ハンドル `handle` の並び。NULL なら `None`。
///
/// # 契約
/// - 拒む: NULL でも並びでもないハンドル (Windows で測っていない) は `UnknownList`
/// - 後: NULL なら `None`、他は並び @test(sake::guests imagelist::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
fn list_of(ctx: &Ctx<'_, '_, Comctl32>, api: &'static str, handle: u32) -> Result<Option<List>, End> {
    if handle == 0 {
        return Ok(None);
    }
    ctx.dll().lists.get(&handle).cloned().map(Some).ok_or(unsupported(api, Comctl32Case::UnknownList))
}

/// `ImageList_Read(IStream)`: 流れから並びを作る。
///
/// # 契約
/// - 拒む: NULL の IStream (Windows で測っていない) は `Unsupported`、他は [`read_returned`] の拒むもの
/// - 後: 流れを順に読んで作った並びのハンドル。作れなければ NULL @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn image_list_read(ctx: &mut Ctx<'_, '_, Comctl32>, (stream,): (Va,)) -> Result<Reply, End> {
    if stream.get() == 0 {
        return Err(unsupported(READ, Comctl32Case::NullStream));
    }
    ask(ctx, Reading { stream: stream.get(), part: Part::Head, head: None, gather: None, image: None, mask: None })
}

/// `ImageList_Destroy(並び)`。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの、帯のビットマップを消せなければ `End`
/// - 後: NULL なら FALSE。他は並びと帯のビットマップを消して TRUE。最後のエラーは変えない @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを外した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList,)) -> Result<Reply, End>)]
fn image_list_destroy(ctx: &mut Ctx<'_, '_, Comctl32>, (handle,): (ImageList,)) -> Result<Reply, End> {
    let Some(list) = list_of(ctx, "ImageList_Destroy", handle.0)? else { return Ok(Reply::Return(FALSE)) };
    ctx.dll_mut().lists.remove(&handle.0);
    if ctx.dll().lists.is_empty() {
        ctx.dll_mut().bench = (0, 0);
    }
    for bitmap in [Some(list.image), list.mask].into_iter().flatten() {
        needs::delete_bitmap(ctx, bitmap)?;
    }
    Ok(Reply::Return(TRUE))
}

/// `ImageList_GetBkColor(並び)`。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの
/// - 後: 背景の色 (NULL なら 0)。最後のエラーは変えない @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList,)) -> Result<Reply, End>)]
fn image_list_get_bk_color(ctx: &mut Ctx<'_, '_, Comctl32>, (handle,): (ImageList,)) -> Result<Reply, End> {
    Ok(Reply::Return(list_of(ctx, "ImageList_GetBkColor", handle.0)?.map_or(0, |list| list.background)))
}

/// `ImageList_GetImageCount(並び)`。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの
/// - 後: 画像の数 (NULL なら 0)。最後のエラーは変えない @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList,)) -> Result<Reply, End>)]
fn image_list_get_image_count(ctx: &mut Ctx<'_, '_, Comctl32>, (handle,): (ImageList,)) -> Result<Reply, End> {
    Ok(Reply::Return(list_of(ctx, "ImageList_GetImageCount", handle.0)?.map_or(0, |list| list.count)))
}

/// `ImageList_GetIconSize(並び, 幅, 高さ)`。
///
/// # 契約
/// - 拒む: [`list_of`] の拒むもの、並びがあって出力先のどちらかが NULL (Windows で測っていない) なら `End`
/// - 後: NULL の並びなら何も書かずに FALSE。他は画像の幅と高さを書いて TRUE。最後のエラーは変えない。書けなければ access violation の答え @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 幅を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Va, Va)) -> Result<Reply, End>)]
fn image_list_get_icon_size(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, width, height): (ImageList, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ImageList_GetIconSize";
    let Some(list) = list_of(ctx, API, handle.0)? else { return Ok(Reply::Return(FALSE)) };
    if width.get() == 0 || height.get() == 0 {
        return Err(unsupported(API, Comctl32Case::NullSizeOut));
    }
    for (at, value) in [width, height].into_iter().zip(list.size) {
        if let Err(reply) = ctx.write_or_raise(at, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// `ImageList_GetImageInfo(並び, 番号, IMAGEINFO)`。
///
/// # 契約
/// - 拒む: NULL の並び (Windows で測っていない) と [`list_of`] の拒むもの
/// - 後: 番号が画像の数の外なら何も書かずに FALSE。他は帯の二つのハンドル (マスクが無ければ NULL) と [`cell`] の枠を書いて TRUE (使わない二つの欄は書かない)。最後のエラーは変えない。書けなければ access violation の答え @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (ImageList, Index, Va)) -> Result<Reply, End>)]
fn image_list_get_image_info(ctx: &mut Ctx<'_, '_, Comctl32>, (handle, index, info): (ImageList, Index, Va)) -> Result<Reply, End> {
    /// IMAGEINFO の枠の位置。
    const RECT_AT: u32 = 16;
    const API: &str = "ImageList_GetImageInfo";
    let list = list_of(ctx, API, handle.0)?.ok_or(unsupported(API, Comctl32Case::UnknownList))?;
    // 負の番号は符号の無い値で数の外になる (数は 16 ビット)。
    if index.0 >= list.count {
        return Ok(Reply::Return(FALSE));
    }
    let handles = sake::guest::le_bytes(&[list.image.0, list.mask.map_or(0, |mask| mask.0)]);
    let rect = sake::guest::le_bytes(&cell(index.0, list.size));
    for (at, bytes) in [(info, handles), (info.wrapping_add(RECT_AT), rect)] {
        if let Err(reply) = ctx.write_or_raise(at, &bytes)? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}
