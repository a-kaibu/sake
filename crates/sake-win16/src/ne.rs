//! NE 形式 (16 ビットの Windows の実行ファイルと DLL) の解析: ファイルのバイト列から、配置前のイメージを作る。
//!
//! 形は Microsoft の「Executable-File Header Format」に従う。解析はファイルの中の番号と位置を全て確かめ、
//! 読めた [`Image`] の中では、セグメントの番号は必ずあるセグメントを、再配置の場所は必ずそのセグメントの中を指す。
//! 壊れたファイル ([`NeError::Truncated`]・[`NeError::Malformed`]) と、正しいがこのローダの対応範囲に無いファイル
//! ([`NeError::Unsupported`]) を区別する。

use crate::cursor::Cursor;

mod entries;
mod names;
mod relocations;
mod resources;

pub use self::entries::{Entries, Entry, Place};
pub use self::names::{Name, Names};
pub use self::relocations::{Coprocessor, Relocation, Source, Target};
pub use self::resources::{Id, Resource};

/// セグメントの数の上限。番号は 1 バイトで書かれ、0 は「無し」、0xFE は定数、0xFF は動かせる入口の印である。
pub const MAX_SEGMENTS: u16 = 0xFD;

/// ファイルが途中で終わっていた場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// DOS ヘッダ。
    DosHeader,
    /// NE のヘッダ。
    Header,
    /// セグメントの表。
    SegmentTable,
    /// セグメントの内容。
    SegmentData,
    /// セグメントの再配置の表。
    Relocations,
    /// 入口の表。
    EntryTable,
    /// 参照するモジュールの表と、その名前。
    Modules,
    /// 残る名前の表 (resident) と残らない名前の表 (nonresident)。
    Names,
    /// 資源の表。
    Resources,
}

/// ファイルの壊れ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Defect {
    /// 先頭が `MZ` でない。
    DosMagic,
    /// `NE` が無い。
    NeMagic,
    /// セグメントの数が [`MAX_SEGMENTS`] を越える。
    SegmentCount,
    /// ファイルの中の内容が、割り当てる大きさより長い。
    SegmentSize,
    /// 無いセグメントを指す。
    SegmentNumber,
    /// 自動データのセグメントがデータでない、または要るのに番号が無い。
    AutoData,
    /// 再配置の場所がセグメントの外にある、または別の再配置の場所と重なる。
    RelocationSite,
    /// 再配置の書き方の番号が仕様に無い。
    RelocationSource,
    /// 再配置の相手が無い (モジュール・入口・浮動小数点の種類の番号)。
    RelocationTarget,
    /// モジュールの名前が無い、または import の名前が空。
    Name,
    /// 資源の位置がファイルの外にある。
    Resource,
}

/// 正しいファイルだが、このローダが扱わないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// Windows 以外の OS のファイル。値はヘッダの対象の OS (1 は OS/2)。
    System(u8),
    /// 自分のセグメントを自分で読み込むファイル (先頭のセグメントに読み込みのコードを持つ)。
    SelfLoading,
    /// リンカが誤りを見つけたまま作ったファイル (Windows は読み込まない)。
    LinkErrors,
    /// 繰り返しの形で縮めたセグメント。
    Iterated,
}

/// 解析の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeError {
    /// ファイルが途中で終わっている。
    Truncated(Part),
    /// ファイルが壊れている。
    Malformed(Defect),
    /// 対応範囲に無い。
    Unsupported(Feature),
}

/// イメージの中にあることを確かめたセグメントの番号 (1 から)。解析だけが作る。
///
/// ```compile_fail,E0423
/// let made = sake_win16::ne::SegmentNumber(1);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SegmentNumber(u8);

impl SegmentNumber {
    /// `number` が `count` 個のセグメントの一つか。
    ///
    /// # 契約
    /// - 拒む: 0 か、`count` か [`MAX_SEGMENTS`] より大きければ `Malformed(SegmentNumber)`
    /// - 後: 1 から `count` までの番号 @kani(segment_numbers_are_inside_the_table)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号はどの値でも (範囲の外は Err で返す)
    #[flux_rs::spec(fn(u16, u16) -> Result<SegmentNumber, NeError>)]
    pub(crate) fn new(number: u16, count: u16) -> Result<SegmentNumber, NeError> {
        let bad = NeError::Malformed(Defect::SegmentNumber);
        if number == 0 || number > count || number > MAX_SEGMENTS {
            return Err(bad);
        }
        match u8::try_from(number) {
            Ok(number) => Ok(SegmentNumber(number)),
            Err(_) => Err(bad),
        }
    }

    /// ファイルに書かれた番号 (1 から)。
    ///
    /// # 契約
    /// - 後: 1 からの番号 @kani(segment_numbers_are_inside_the_table)
    ///
    /// 篩型で絞らない: 番号は作るときに確かめた値のまま
    #[flux_rs::spec(fn(Self) -> u8)]
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    /// セグメントの並びの中の位置 (0 から)。
    ///
    /// # 契約
    /// - 後: 番号より一つ小さい位置 @kani(segment_numbers_are_inside_the_table)
    ///
    /// 篩型で絞らない: 番号は作るときに確かめた値のまま
    #[flux_rs::spec(fn(Self) -> usize)]
    #[must_use]
    pub fn index(self) -> usize {
        usize::from(self.0).saturating_sub(1)
    }
}

/// セグメントの中の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Far {
    /// セグメント。
    pub segment: SegmentNumber,
    /// セグメントの中の位置。
    pub offset: u16,
}

/// セグメントの中身の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// コード。`execute_only` なら読めない。
    Code {
        /// 実行だけできるか。
        execute_only: bool,
    },
    /// データ。`read_only` なら書けない。
    Data {
        /// 読むことだけできるか。
        read_only: bool,
    },
}

/// 一つのセグメント。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// 種類。
    pub kind: Kind,
    /// 動かしてよいか (`MOVEABLE`)。
    pub moveable: bool,
    /// 使う前に読み込むか (`PRELOAD`)。
    pub preload: bool,
    /// 捨てて読み直してよいか (捨てる順の値が 0 でない)。
    pub discardable: bool,
    /// 割り当てる大きさだけの内容。ファイルに無い後ろは 0 で、再配置の鎖はファイルのまま残っている。
    pub contents: Vec<u8>,
    /// 再配置 (ファイルの順)。
    pub relocations: Vec<Relocation>,
}

/// 自動データのセグメント (DGROUP) の持ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoData {
    /// 無い (`NOAUTODATA`)。
    None,
    /// 全ての実体が一つを分け合う (`SINGLEDATA`、DLL)。
    Single(SegmentNumber),
    /// 実体ごとに一つ持つ (`MULTIPLEDATA`、アプリ)。
    Multiple(SegmentNumber),
}

/// 最初のスタックの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stack {
    /// ヘッダに無い (SS:SP が 0:0)。DLL は呼んだタスクのスタックを使う。
    None,
    /// 自動データのセグメントの、静的なデータの後ろに置くスタックの終わり (SP が 0)。
    AfterData,
    /// ヘッダに書かれた位置。
    At(Far),
}

/// 期待する Windows の版。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    /// 大きい版 (3.10 の 3)。
    pub major: u8,
    /// 小さい版 (3.10 の 10)。
    pub minor: u8,
}

/// 配置前のイメージ。内容を持つので複製しない。
#[derive(Debug, PartialEq, Eq)]
pub struct Image {
    /// DLL か。
    pub library: bool,
    /// セグメント (番号の順)。
    pub segments: Vec<Segment>,
    /// 自動データのセグメント。
    pub auto_data: AutoData,
    /// 局所ヒープの初めの大きさ。
    pub heap: u16,
    /// スタックの大きさ。
    pub stack_size: u16,
    /// 最初に実行する場所。無い (CS:IP が 0:0) DLL もある。
    pub start: Option<Far>,
    /// 最初のスタック。
    pub stack: Stack,
    /// 期待する Windows の版。
    pub expected: Version,
    /// モジュールの名前。
    pub module: Name,
    /// 名前の付いた入口 (残る名前、残らない名前の順)。
    pub names: Names,
    /// 序数ごとの入口。
    pub entries: Entries,
    /// 参照するモジュールの名前 (再配置の [`Target::Ordinal`]・[`Target::Named`] の番号が指す)。
    pub modules: Vec<Name>,
    /// 資源 (表の順)。
    pub resources: Vec<Resource>,
}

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
/// - 変える: at
///
/// 篩型で絞らない: 欄はファイルのバイトのまま (どの値でもありうる)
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
///
/// 篩型で絞らない: 範囲は Kani が全ての値で確かめる (Flux は From::from の値を追えない)
#[flux_rs::spec(fn(u16) -> usize)]
fn full(len: u16) -> usize {
    if len == 0 { 0x1_0000 } else { usize::from(len) }
}

/// 区画の番号 `sector` のファイルの中の位置。
///
/// # 契約
/// - 拒む: 位置が 32 ビットを越えれば `None`
/// - 後: `sector` を 2 の `shift` 乗倍した位置 @kani(sectors_scale_without_wrapping)
///
/// 篩型で絞らない: 番号と幅はどの値でも (越えれば None で返す)
#[flux_rs::spec(fn(u16, u16) -> Option<usize>)]
fn sector_at(sector: u16, shift: u16) -> Option<usize> {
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
///
/// 篩型で絞らない: 位置と数はどの値でも (届かなければ None で返す)
#[flux_rs::spec(fn(&[u8], usize, u16) -> Option<Vec<Row>>)]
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
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (届かなければ Err で返す)
#[flux_rs::spec(fn(&[u8], &Row, u16, &relocations::Limits) -> Result<Segment, NeError>)]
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
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 印と番号はどの値でも (合わなければ Err で返す)
#[flux_rs::spec(fn(&Header, &[Segment]) -> Result<AutoData, NeError>)]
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み分けるだけ — 届かなければ Err で返す)
#[flux_rs::spec(fn(&[u8]) -> Result<Image, NeError>)]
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
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (届かなければ Err で返す)
#[flux_rs::spec(fn(&[u8]) -> Result<usize, NeError>)]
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

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
