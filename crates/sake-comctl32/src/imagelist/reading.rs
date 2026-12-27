//! ImageList_Read: ストリームから一覧を読む段。

use super::*;

/// 帯の画素の読み取り。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Gather {
    /// 読んだ BITMAPINFOHEADER と色表と画素。帯の形は見出しから決まる ([`Gather::layout`])。
    #[save(1)]
    pub(super) bytes: Vec<u8>,
    /// 残りの画素のバイト数。
    #[save(2)]
    pub(super) left: u32,
    /// 画素を直に読み込む DIB セクションのメモリ。
    #[save(3)]
    pub(super) direct: Option<Va>,
}

/// ImageList_Read の途中の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// IStream。
    #[save(1)]
    pub(super) stream: u32,
    /// 今読んでいる部分。
    #[save(2)]
    pub(super) part: Part,
    /// 見出し (読んだ後)。
    #[save(3)]
    pub(super) head: Option<Head>,
    /// 今の帯。
    #[save(4)]
    pub(super) gather: Option<Gather>,
    /// 作った色の帯。
    #[save(5)]
    pub(super) image: Option<Hgdi>,
    /// 作ったマスクの帯。
    #[save(6)]
    pub(super) mask: Option<Hgdi>,
}

/// BITMAPINFOHEADER `bytes` の、見出し `head` の並びの帯 `strip` としての形。
///
/// # 契約
/// - 拒む: 大きさの欄が 40 でなければ `Ok(None)` (ImageList_Read は NULL)。見出しと違う大きさの帯、使う色の数の欄が 0 でない帯、色の帯が 8・24・32 ビット (DIB セクションは 32 ビット) の BI_RGB でないもの、マスクが 1 ビットの BI_RGB でないものは、測っていないので `StripShape`
/// - 後: 帯の形 @test(sake::guests imagelist::the_default_host_matches_windows)
pub(super) fn strip_shape(bytes: &[u8], head: &Head, strip: Strip) -> Result<Option<packed::Layout>, Comctl32Case> {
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
    let rows = head.capacity.div_ceil(COLUMNS);
    let fits = layout.width == width.saturating_mul(COLUMNS) && layout.height == height.saturating_mul(rows);
    if measured && fits && read_le(bytes, Span { start: 32, len: 4 }) == Some(0) { Ok(Some(layout)) } else { Err(Comctl32Case::StripShape) }
}

/// 今の部分を読む IStream::Read の呼び出し。
///
/// # 契約
/// - 拒む: 帯の無い帯の部分 (内部の不変条件の違反)、[`chunk`] の拒む行の幅なら `End`
/// - 後: IStream の表の Read を、置き場所 (スタックの上の 0 の並びか DIB セクションのメモリ)、読む大きさ、NULL で呼ぶ。IStream か表を読めなければ access violation の答え @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn ask(ctx: &mut Ctx<'_, '_, Comctl32>, reading: Reading) -> Result<Reply, End> {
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
                let row = layout.bits_len.checked_div(layout.height).absent(Absent::DividedByZero, 0);
                chunk(Unread { row, left: gather.left }).ok_or(unsupported(READ, Comctl32Case::StripShape))?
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
    let place = target.map(|at| Arg::Value(at.get())).absent_with(Absent::Declined, || Arg::Block(vec![0; host_len(bytes)]));
    let args = vec![Arg::Value(reading.stream), place, Arg::Value(bytes), Arg::Value(0)];
    Ok(Reply::Call(Callback { target: read, args, then: leaf::then::<Comctl32>(&Next::Read(Box::new(reading))) }))
}

/// 作りかけの帯を消して NULL を返す。
///
/// # 契約
/// - 拒む: ビットマップを消せなければ `End`
/// - 後: 作った帯が無く、答えは NULL。最後のエラーは変えない @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 色の帯を消した後で止まる
pub(super) fn abandon(ctx: &mut Ctx<'_, '_, Comctl32>, reading: &Reading) -> Result<Reply, End> {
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
pub(super) fn finish_strip(ctx: &mut Ctx<'_, '_, Comctl32>, reading: &mut Reading, strip: Strip) -> Result<(), End> {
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
/// - 失敗: 変えうる ctx — 帯のビットマップを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, Reading, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(crate) fn read_returned(ctx: &mut Ctx<'_, '_, Comctl32>, mut reading: Reading, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    if result.cast_signed() < 0 {
        return abandon(ctx, &reading);
    }
    let bytes = contents.first().map(Vec::as_slice).absent_default(Absent::PastEnd);
    let mut indexed = false;
    match reading.part {
        Part::Head => match opening(bytes) {
            Opening::Head(head) => reading.head = Some(head),
            Opening::Refused => return abandon(ctx, &reading),
            Opening::Unmeasured => return Err(unsupported(READ, Comctl32Case::OtherListHead)),
        },
        Part::File(_) => {
            if read_le(bytes, Span { start: 0, len: 2 }) != Some(BITMAP_MAGIC) {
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

/// `ImageList_Read(IStream)`: 流れから並びを作る。
///
/// # 契約
/// - 拒む: NULL の IStream (Windows で測っていない) は `Unsupported`、他は [`read_returned`] の拒むもの
/// - 後: 流れを順に読んで作った並びのハンドル。作れなければ NULL @test(sake::guests imagelist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
pub(super) fn image_list_read(ctx: &mut Ctx<'_, '_, Comctl32>, (stream,): (Va,)) -> Result<Reply, End> {
    if stream.get() == 0 {
        return Err(unsupported(READ, Comctl32Case::NullStream));
    }
    ask(ctx, Reading { stream: stream.get(), part: Part::Head, head: None, gather: None, image: None, mask: None })
}
