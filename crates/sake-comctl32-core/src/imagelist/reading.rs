//! ImageList_Read: ストリームから一覧を読む。
//!
//! 読む順と大きさは [`crate::stream`] の決まり (guest/imagelist.golden)。IStream の Read はゲストの呼び返しで、帯のビットマップと
//! 並びのハンドルは外への頼みで作る。

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::packed::{self, Coding, Header, Pixels};
use sake_gdi32_core::strip::Grain;
use sake_gdi32_core::surface::Depth;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _, host_len, len32};
use sake_raster::pixels::read_le;
use sake_raster::geom::Span;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::List;
use crate::cases::Comctl32Case;
use crate::layout::expanse;
use crate::stream::{Bits, FILE_LEN, HEAD_LEN, Head, INFO_LEN, Kind, Opening, Part, Progress, Strip, TAIL_LEN, Unread, after, chunk, opening};

#[cfg(test)]
mod tests;

/// 帯の目印 (`BM`)。
const BITMAP_MAGIC: u32 = 0x4D42;
/// IStream::Read の、IStream の表の中の位置 (4 番目)。
const READ_SLOT: u32 = 12;

/// 流れから並びを読む関数の借りるもの。
pub struct Reader<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// このプロセスが並びを作ったことがあるか。
    pub listed: &'a mut bool,
}

/// 帯の画素の読み取り。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Gather {
    /// 読んだ BITMAPINFOHEADER と色表と画素。帯の形は見出しから決まる。
    pub bytes: Vec<u8>,
    /// 残りの画素のバイト数。
    pub left: u32,
    /// 画素を直に読み込む DIB セクションのメモリ。
    pub direct: Option<u32>,
}

impl Gather {
    /// 帯の形。
    fn layout(&self) -> Result<packed::Layout, Halt> {
        match packed::header_of(&self.bytes) {
            Header::Layout(layout) => Ok(layout),
            Header::TopDown(_) | Header::Unmeasured(_) => Err(broken("画像の並びの帯の見出し")),
        }
    }
}

/// ImageList_Read の途中の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// IStream。
    pub stream: u32,
    /// 今読んでいる部分。
    pub part: Part,
    /// 見出し (読んだ後)。
    pub head: Option<Head>,
    /// 今の帯。
    pub gather: Option<Gather>,
    /// 作った色の帯。
    pub image: Option<Hgdi>,
    /// 作ったマスクの帯。
    pub mask: Option<Hgdi>,
}

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// IStream::Read が戻った。
    Read(Box<Reading>),
    /// 色の帯の DIB セクションを作った。
    Sectioned(Box<Reading>),
    /// 帯の装置のビットマップを作った。
    Made(Box<Reading>, Strip),
    /// 作りかけの帯を消した。残りを消して NULL を返す。
    Abandoned(Option<u32>),
    /// 並びを覚えた。
    Inserted,
    /// 最後のエラーを 0 にした。値は並びのハンドル。
    Cleared(u32),
}

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// IStream::Read を呼ぶ。
    Read(Invoke),
    /// ビットマップを消す。
    Delete(Hgdi),
    /// 幅と高さの 32 ビットの DIB セクションを作る。
    Section {
        /// 幅。
        width: u32,
        /// 高さ。
        height: u32,
    },
    /// 装置のビットマップを作る (`strip` がマスクなら白黒)。
    Bitmap {
        /// 色かマスクか。
        strip: Strip,
        /// 幅。
        width: u32,
        /// 高さ。
        height: u32,
        /// 画素。
        pixels: Pixels,
    },
    /// 並びを覚える。
    Insert(List),
    /// 最後のエラーを 0 にする。
    ClearError,
}

/// 頼みの答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// Read の戻り値と、読み戻した中身。
    Returned(Returned),
    /// [`Request::Section`]。ビットマップと画素のメモリの先頭。
    Section(Hgdi, u32),
    /// [`Request::Bitmap`]。
    Bitmap(Hgdi),
    /// [`Request::Insert`]。ハンドル。
    Handle(u32),
    /// 答えの無い頼みが済んだ。
    Done,
}

impl Ask for Request {
    type Reply = Told;
}

type Procedure = Result<Step<Request, Next>, Halt>;

const fn broken(what: &'static str) -> Halt {
    Halt::Broken(sake_core::end::Broken::State(what))
}

fn refused(case: Comctl32Case) -> Halt {
    Halt::Refused(case.into())
}

const fn done(value: u32) -> Procedure {
    Ok(Step::Done(Answer::new(value)))
}

/// BITMAPINFOHEADER `bytes` の、見出し `head` の並びの帯 `strip` としての形。
///
/// # 契約
/// - 拒む: 大きさの欄が 40 でなければ `Ok(None)` (ImageList_Read は NULL)。見出しと違う大きさの帯、使う色の数の欄が 0 でない帯、色の帯が 8・24・32 ビット (DIB セクションは 32 ビット) の BI_RGB でないもの、マスクが 1 ビットの BI_RGB でないものは、測っていないので `StripShape`
/// - 後: 帯の形 @test(sake::guests imagelist::the_default_host_matches_windows)
pub fn strip_shape(bytes: &[u8], head: &Head, strip: Strip) -> Result<Option<packed::Layout>, Comctl32Case> {
    if read_le(bytes, Span { start: 0, len: 4 }) != Some(INFO_LEN) {
        return Ok(None);
    }
    let Header::Layout(layout) = packed::header_of(bytes) else { return Err(Comctl32Case::StripShape) };
    let measured = match (strip, head.kind) {
        (Strip::Color, Kind::Device) => matches!(layout.coding, Coding::Indexed(8) | Coding::Rgb24 | Coding::Rgb32),
        (Strip::Color, Kind::SectionMasked | Kind::Section) => layout.coding == Coding::Rgb32,
        (Strip::Mask, _) => layout.coding == Coding::Indexed(1),
    };
    let [width, height] = head.size;
    let fits = (layout.width, layout.height) == expanse(Size { width, height }, head.capacity);
    if measured && fits && read_le(bytes, Span { start: 32, len: 4 }) == Some(0) { Ok(Some(layout)) } else { Err(Comctl32Case::StripShape) }
}

/// 今の部分を読む IStream::Read の呼び出し。
///
/// # 契約
/// - 拒む: 帯の無い帯の部分 (内部の不変条件の違反)、[`chunk`] の拒む行の幅
/// - 失敗: 読めない IStream か表
/// - 後: IStream の表の Read を、置き場所 (スタックの上の 0 の並びか DIB セクションのメモリ)、読む大きさ、NULL で呼ぶ @test(sake::guests imagelist::the_default_host_matches_windows)
fn ask(guest: &mut Guest<'_>, reading: Box<Reading>) -> Procedure {
    let gather = || reading.gather.as_ref().ok_or(broken("画像の並びの帯"));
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
                let row = Bits { len: layout.bits_len, rows: layout.height }.row();
                chunk(Unread { row, left: gather.left }).ok_or_else(|| refused(Comctl32Case::StripShape))?
            }
        }
        Part::Tail => TAIL_LEN,
    };
    let [table] = guest.words::<1>(Va::new(reading.stream))?;
    let [read] = guest.words::<1>(Va::new(table.wrapping_add(READ_SLOT)))?;
    let place = target.map(Argument::Value).absent_with(Absent::Declined, || Argument::Block(vec![0; host_len(bytes)]));
    let args = vec![Argument::Value(reading.stream), place, Argument::Value(bytes), Argument::Value(0)];
    Ok(Step::Ask(Request::Read(Invoke { target: read, args }), Next::Read(reading)))
}

/// 作りかけの帯を消して NULL を返す。最後のエラーは変えない。
fn abandon(reading: &Reading) -> Procedure {
    let mut bitmaps = [reading.image, reading.mask].into_iter().flatten();
    match bitmaps.next() {
        Some(first) => Ok(Step::Ask(Request::Delete(first), Next::Abandoned(bitmaps.next().map(|rest| rest.0)))),
        None => done(0),
    }
}

/// `ImageList_Read(IStream)`: 流れから並びを作る。
pub struct ImageListRead;

impl Operation for ImageListRead {
    type Args = (Va,);
    type State<'a> = Reader<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Reader<'_>, (stream,): (Va,)) -> Procedure {
        if stream.get() == 0 {
            return Err(refused(Comctl32Case::NullStream));
        }
        ask(&mut state.guest, Box::new(Reading { stream: stream.get(), part: Part::Head, head: None, gather: None, image: None, mask: None }))
    }

    fn resume(mut state: Reader<'_>, next: Next, reply: Told) -> Procedure {
        match (next, reply) {
            (Next::Read(reading), Told::Returned(returned)) => received(&mut state, reading, &returned),
            (Next::Sectioned(mut reading), Told::Section(bitmap, bits)) => {
                reading.image = Some(bitmap);
                if let Some(gather) = reading.gather.as_mut() {
                    gather.direct = Some(bits);
                }
                advance(&mut state, reading, false)
            }
            (Next::Made(mut reading, strip), Told::Bitmap(bitmap)) => {
                match strip {
                    Strip::Color => reading.image = Some(bitmap),
                    Strip::Mask => reading.mask = Some(bitmap),
                }
                advance(&mut state, reading, false)
            }
            (Next::Abandoned(Some(rest)), Told::Done) => Ok(Step::Ask(Request::Delete(Hgdi(rest)), Next::Abandoned(None))),
            (Next::Abandoned(None), Told::Done) => done(0),
            (Next::Inserted, Told::Handle(handle)) => {
                if std::mem::replace(state.listed, true) {
                    done(handle)
                } else {
                    Ok(Step::Ask(Request::ClearError, Next::Cleared(handle)))
                }
            }
            (Next::Cleared(handle), Told::Done) => done(handle),
            _ => Err(broken("画像の並びの読み取りの頼みと答えが合わない")),
        }
    }
}

/// IStream::Read が戻った後の続き。
///
/// # 契約
/// - 拒む: 測っていない見出しと帯の形
/// - 後: 失敗の HRESULT か、目印の違う見出しか帯なら NULL。まだ読む部分があれば次の Read を呼ぶ @test(sake::guests imagelist::the_default_host_matches_windows)
fn received(state: &mut Reader<'_>, mut reading: Box<Reading>, returned: &Returned) -> Procedure {
    if returned.value.cast_signed() < 0 {
        return abandon(&reading);
    }
    let bytes = returned.blocks.first().map(Vec::as_slice).absent_default(Absent::PastEnd);
    let mut indexed = false;
    match reading.part {
        Part::Head => match opening(bytes) {
            Opening::Head(head) => reading.head = Some(head),
            Opening::Refused => return abandon(&reading),
            Opening::Unmeasured => return Err(refused(Comctl32Case::OtherListHead)),
        },
        Part::File(_) => {
            if read_le(bytes, Span { start: 0, len: 2 }) != Some(BITMAP_MAGIC) {
                return abandon(&reading);
            }
        }
        Part::Info(strip) => {
            let head = reading.head.ok_or(broken("画像の並びの見出し"))?;
            let Some(layout) = strip_shape(bytes, &head, strip).map_err(refused)? else {
                return abandon(&reading);
            };
            indexed = matches!(layout.coding, Coding::Indexed(_));
            reading.gather = Some(Gather { bytes: bytes.to_vec(), left: layout.bits_len, direct: None });
            if strip == Strip::Color && head.kind != Kind::Device {
                return Ok(Step::Ask(Request::Section { width: layout.width, height: layout.height }, Next::Sectioned(reading)));
            }
        }
        Part::Table(_) => reading.gather.as_mut().ok_or(broken("画像の並びの帯"))?.bytes.extend_from_slice(bytes),
        Part::Bits(strip) => {
            let gather = reading.gather.as_mut().ok_or(broken("画像の並びの帯"))?;
            gather.bytes.extend_from_slice(bytes);
            let got = if gather.direct.is_some() { gather.left } else { len32(bytes.len()).ok_or(broken("画像の並びの帯の長さ"))? };
            gather.left = Progress { left: gather.left, got }.remaining();
            if gather.left > 0 {
                return ask(&mut state.guest, reading);
            }
            return finish_strip(state, reading, strip);
        }
        Part::Tail => {}
    }
    advance(state, reading, indexed)
}

/// 読み終えた帯のビットマップを作る。DIB セクションの帯は画素を既に持つ。
///
/// # 契約
/// - 拒む: 画素が足りない (内部の不変条件の違反)、白黒でないマスク
/// - 後: 帯のビットマップを頼むか、次の部分へ @test(sake::guests imagelist::the_default_host_matches_windows)
fn finish_strip(state: &mut Reader<'_>, mut reading: Box<Reading>, strip: Strip) -> Procedure {
    let gather = reading.gather.take().ok_or(broken("画像の並びの帯"))?;
    if gather.direct.is_some() {
        return advance(state, reading, false);
    }
    let layout = gather.layout()?;
    let (width, height) = (layout.width, layout.height);
    let pixels = packed::decode(&layout, &gather.bytes).ok_or(broken("画像の並びの帯の画素"))?;
    if strip == Strip::Mask && pixels.colors.iter().any(|color| !matches!(color.colorref(), 0 | 0x00FF_FFFF)) {
        return Err(refused(Comctl32Case::StripShape));
    }
    Ok(Step::Ask(Request::Bitmap { strip, width, height, pixels }, Next::Made(reading, strip)))
}

/// 次の部分を読む。読み終えれば並びを覚える。
///
/// # 契約
/// - 拒む: 見出しか色の帯の無い並び (内部の不変条件の違反)
/// - 後: 次の Read か、並びを覚える頼み @test(sake::guests imagelist::the_default_host_matches_windows)
fn advance(state: &mut Reader<'_>, mut reading: Box<Reading>, indexed: bool) -> Procedure {
    let head = reading.head.ok_or(broken("画像の並びの見出し"))?;
    if let Some(part) = after(reading.part, head.kind, indexed) {
        reading.part = part;
        return ask(&mut state.guest, reading);
    }
    let image = reading.image.ok_or(broken("画像の並びの色の帯"))?;
    let grain = match head.kind {
        Kind::Device => Grain::Screen,
        Kind::SectionMasked | Kind::Section => Grain::Section(Depth::Rgb32),
    };
    let list = List { size: head.size, count: head.count, capacity: head.capacity, grow: None, grain, background: head.background, image, mask: reading.mask, untouched: false, blend: None };
    Ok(Step::Ask(Request::Insert(list), Next::Inserted))
}
