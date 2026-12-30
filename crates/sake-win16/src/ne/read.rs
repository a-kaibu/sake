//! NE のファイルを読む。

use super::{AutoData, Defect, Far, Feature, Image, Kind, MAX_SEGMENTS, NeError, Part, Segment, SegmentNumber, Stack, Version, entries, names, relocations, resources};
use crate::cursor::Cursor;

/// NE のヘッダのうち、使う欄。
struct Header {
    entry_table: u16,
    entry_len: u16,
    flags: u16,
    auto_data: u16,
    heap: u16,
    stack: u16,
    start: (u16, u16),
    stack_at: (u16, u16),
    segments: u16,
    modules: u16,
    nonresident_len: u16,
    segment_table: u16,
    resource_table: u16,
    resident_table: u16,
    module_table: u16,
    import_table: u16,
    nonresident_at: u32,
    shift: u16,
    system: u8,
    expected: Version,
}

/// ヘッダの欄を順に読む。
///
/// # 契約
/// - 拒む: 欄が足りなければ `None`
/// - 後: ヘッダの欄。区画の幅の 0 は 9 (512 バイト) と読む @test(a_written_file_reads_back)
#[flux_rs::spec(fn(&mut Cursor) -> Option<Header>)]
fn header(at: &mut Cursor<'_>) -> Option<Header> {
    // 印 (2) とリンカの版 (2)。
    at.bytes(4)?;
    let (entry_table, entry_len) = (at.word()?, at.word()?);
    // ファイルの検査の値。
    at.double()?;
    let (flags, auto_data, heap, stack) = (at.word()?, at.word()?, at.word()?, at.word()?);
    // 位置が先、セグメントが後に並ぶ。
    let (ip, cs, sp, ss) = (at.word()?, at.word()?, at.word()?, at.word()?);
    let (segments, modules, nonresident_len) = (at.word()?, at.word()?, at.word()?);
    let (segment_table, resource_table, resident_table) = (at.word()?, at.word()?, at.word()?);
    let (module_table, import_table, nonresident_at) = (at.word()?, at.word()?, at.double()?);
    // 動かせる入口の数。
    at.word()?;
    let shift = match at.word()? {
        0 => 9,
        shift => shift,
    };
    // 資源のセグメントの数 (OS/2)。
    at.word()?;
    let system = at.byte()?;
    // 追加の印、早く読む区画の位置と長さ、入れ替えの大きさ。
    at.bytes(7)?;
    let (minor, major) = (at.byte()?, at.byte()?);
    Some(Header {
        entry_table,
        entry_len,
        flags,
        auto_data,
        heap,
        stack,
        start: (cs, ip),
        stack_at: (ss, sp),
        segments,
        modules,
        nonresident_len,
        segment_table,
        resource_table,
        resident_table,
        module_table,
        import_table,
        nonresident_at,
        shift,
        system,
        expected: Version { major, minor },
    })
}

/// 0 が 64 KiB を表す長さ。
///
/// # 契約
/// - 後: 1 から 0x10000 までの長さ @kani(sizes_name_sixty_four_kilobytes_by_zero)
pub(super) fn full(len: u16) -> usize {
    if len == 0 { 0x1_0000 } else { usize::from(len) }
}

/// 区画の番号 `sector` のファイルの中の位置。
///
/// # 契約
/// - 拒む: 位置が 32 ビットを越えれば `None`
/// - 後: `sector` を 2 の `shift` 乗倍した位置 @kani(sectors_scale_without_wrapping)
pub(super) fn sector_at(sector: u16, shift: u16) -> Option<usize> {
    let scale = 1u32.checked_shl(u32::from(shift))?;
    let at = u32::from(sector).checked_mul(scale)?;
    usize::try_from(at).ok()
}

/// セグメントの表の一行。
struct Row {
    sector: u16,
    len: u16,
    flags: u16,
    alloc: u16,
}

/// セグメントの表。
///
/// # 契約
/// - 拒む: 表が足りなければ `None`
/// - 後: `count` 行 (番号の順) @test(a_written_file_reads_back)
fn segment_rows(file: &[u8], table: usize, count: u16) -> Option<Vec<Row>> {
    let mut at = Cursor::at(file, table)?;
    let mut rows = Vec::new();
    for _ in 0..count {
        rows.push(Row { sector: at.word()?, len: at.word()?, flags: at.word()?, alloc: at.word()? });
    }
    Some(rows)
}

/// 一つのセグメントを読む。
///
/// # 契約
/// - 拒む: 繰り返しの形なら `Unsupported`、内容か再配置の表がファイルの外なら `Truncated`、内容が割り当てより長いか再配置が壊れていれば `Malformed`
/// - 後: 割り当てる大きさの内容 (ファイルに無い後ろは 0) と再配置 @test(a_written_file_reads_back)
fn segment(file: &[u8], row: &Row, shift: u16, limits: &relocations::Limits<'_>) -> Result<Segment, NeError> {
    if row.flags & 0x0008 != 0 {
        return Err(NeError::Unsupported(Feature::Iterated));
    }
    let mut contents = vec![0u8; full(row.alloc)];
    let mut relocations = Vec::new();
    // 区画の番号 0 は、ファイルに内容が無い印である。
    if row.sector != 0 {
        let short = NeError::Truncated(Part::SegmentData);
        let Some(start) = sector_at(row.sector, shift) else { return Err(short) };
        let Some(mut at) = Cursor::at(file, start) else { return Err(short) };
        let Some(stored) = at.bytes(full(row.len)) else { return Err(short) };
        let Some(head) = contents.get_mut(..stored.len()) else { return Err(NeError::Malformed(Defect::SegmentSize)) };
        head.copy_from_slice(stored);
        if row.flags & 0x0100 != 0 {
            relocations = relocations::read(&mut at, &contents, limits)?;
        }
    }
    let restricted = row.flags & 0x0080 != 0;
    Ok(Segment {
        kind: if row.flags & 1 == 0 { Kind::Code { execute_only: restricted } } else { Kind::Data { read_only: restricted } },
        moveable: row.flags & 0x0010 != 0,
        preload: row.flags & 0x0040 != 0,
        discardable: row.flags & 0xF000 != 0,
        contents,
        relocations,
    })
}

/// 自動データのセグメントをヘッダの印と番号から決める。
///
/// # 契約
/// - 拒む: 番号が要るのに無い、無いセグメントを指す、またはコードを指せば `Malformed`
/// - 後: 印のとおりの持ち方で、番号はデータのセグメントを指す @test(auto_data_is_a_data_segment)
fn auto_data(header: &Header, segments: &[Segment]) -> Result<AutoData, NeError> {
    let bad = NeError::Malformed(Defect::AutoData);
    let (single, multiple) = (header.flags & 1 != 0, header.flags & 2 != 0);
    // 印だけがあって番号の無い DLL (データを持たない) がある。
    if !(single || multiple) || (header.auto_data == 0 && header.flags & 0x8000 != 0) {
        return Ok(AutoData::None);
    }
    if header.auto_data == 0 || (single && multiple) {
        return Err(bad);
    }
    let number = SegmentNumber::new(header.auto_data, header.segments)?;
    match segments.get(number.index()) {
        Some(Segment { kind: Kind::Data { .. }, .. }) => Ok(if single { AutoData::Single(number) } else { AutoData::Multiple(number) }),
        Some(Segment { kind: Kind::Code { .. }, .. }) | None => Err(bad),
    }
}

/// NE のファイルを解析する。
///
/// # 契約
/// - 拒む: 読めない、壊れた、または扱わない形の NE なら、その理由
/// - 後: 配置前のイメージ。番号と位置は全てイメージの中を指す @test(a_written_file_reads_back) @test(damaged_files_never_point_outside)
/// - 失敗: 何も変えない @test(other_files_are_refused_by_their_magic)
pub fn parse(file: &[u8]) -> Result<Image, NeError> {
    let base = ne_at(file)?;
    let Some(mut at) = Cursor::at(file, base) else { return Err(NeError::Truncated(Part::Header)) };
    let Some(header) = header(&mut at) else { return Err(NeError::Truncated(Part::Header)) };
    // 対象の OS の 0 は、Windows 3.0 より前のリンカが欄を書かなかったファイルである。
    if !matches!(header.system, 0 | 2 | 4) {
        return Err(NeError::Unsupported(Feature::System(header.system)));
    }
    if header.flags & 0x0800 != 0 {
        return Err(NeError::Unsupported(Feature::SelfLoading));
    }
    if header.flags & 0x2000 != 0 {
        return Err(NeError::Unsupported(Feature::LinkErrors));
    }
    if header.segments > MAX_SEGMENTS {
        return Err(NeError::Malformed(Defect::SegmentCount));
    }
    // 表の位置は、残らない名前の表を除いて NE のヘッダの頭から数える。
    let table = |offset: u16| base.saturating_add(usize::from(offset));

    let entries = entries::read(file, table(header.entry_table), header.entry_len, header.segments)?;
    let modules = names::modules(file, table(header.module_table), header.modules, table(header.import_table))?;
    let limits = relocations::Limits { segments: header.segments, entries: &entries, modules: header.modules, file, import_table: table(header.import_table) };
    let Some(rows) = segment_rows(file, table(header.segment_table), header.segments) else {
        return Err(NeError::Truncated(Part::SegmentTable));
    };
    let mut segments = Vec::new();
    for row in &rows {
        segments.push(segment(file, row, header.shift, &limits)?);
    }

    let (module, names) = names::exported(file, table(header.resident_table), header.nonresident_at, header.nonresident_len)?;
    // 資源の無いファイルでは、資源の表の位置が次の表 (残る名前の表) と同じである。
    let resources = if header.resource_table == header.resident_table || header.resource_table == 0 {
        Vec::new()
    } else {
        resources::read(file, table(header.resource_table))?
    };

    let start = match header.start {
        (0, _) => None,
        (segment, offset) => Some(Far { segment: SegmentNumber::new(segment, header.segments)?, offset }),
    };
    let stack = match header.stack_at {
        (0, _) => Stack::None,
        (segment, 0) if segment == header.auto_data => Stack::AfterData,
        (segment, offset) => Stack::At(Far { segment: SegmentNumber::new(segment, header.segments)?, offset }),
    };
    Ok(Image {
        library: header.flags & 0x8000 != 0,
        auto_data: auto_data(&header, &segments)?,
        segments,
        heap: header.heap,
        stack_size: header.stack,
        start,
        stack,
        expected: header.expected,
        module,
        names,
        entries,
        modules,
        resources,
    })
}

/// NE のヘッダのファイルの中の位置。
///
/// # 契約
/// - 拒む: DOS のヘッダが短ければ `Truncated(DosHeader)`、`MZ` か `NE` の印が無ければ `Malformed`、NE のヘッダが無ければ `Truncated(Header)`
/// - 後: `NE` の印の位置 @test(other_files_are_refused_by_their_magic)
fn ne_at(file: &[u8]) -> Result<usize, NeError> {
    let short = NeError::Truncated(Part::DosHeader);
    if !file.starts_with(b"MZ") {
        return Err(if file.len() < 2 { short } else { NeError::Malformed(Defect::DosMagic) });
    }
    // e_lfanew は 0x3C にある。
    let Some(mut dos) = Cursor::at(file, 0x3C) else { return Err(short) };
    let Some(offset) = dos.double() else { return Err(short) };
    let cut = NeError::Truncated(Part::Header);
    let Ok(base) = usize::try_from(offset) else { return Err(cut) };
    let Some(mut at) = Cursor::at(file, base) else { return Err(cut) };
    match at.bytes(2) {
        None => Err(cut),
        Some(b"NE") => Ok(base),
        Some(_) => Err(NeError::Malformed(Defect::NeMagic)),
    }
}
