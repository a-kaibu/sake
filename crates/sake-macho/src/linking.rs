//! 動的リンカが読むもの: 読み込むライブラリ、取り込む名前、番地の書き換え (chained fixups か、古い形の命令の列)。
//!
//! 形は公開ヘッダの `<mach-o/loader.h>` と `<mach-o/fixup-chains.h>`。ファイルを読むだけの計算で、書き換えるのは呼ぶ側。

use crate::bytes::{long, word};
use crate::commands::head;
use crate::space::commands;
use crate::{Head, Refusal, fat};

mod opcodes;

/// 読み込むライブラリ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Library<'a> {
    /// 名前 (`/usr/lib/libSystem.B.dylib` など)。
    pub name: &'a [u8],
    /// 無くてもよい (`LC_LOAD_WEAK_DYLIB`)。
    pub weak: bool,
}

/// 取り込む名前をどこから探すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// [`Linking::libraries`] のこの位置のライブラリ。
    Library(usize),
    /// このファイル自身。
    Itself,
    /// 実行ファイル。
    Executable,
    /// 読み込んだ順に全部。
    Flat,
    /// 弱い定義を、読み込んだ順に全部。
    Weak,
}

/// 取り込む名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Import<'a> {
    /// 探す場所。
    pub source: Source,
    /// 無くてもよい (番地は 0 になる)。
    pub weak: bool,
    /// 名前 (`_write` など)。
    pub name: &'a [u8],
}

/// 書き込む値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// ファイルの決めた番地。置いた所へずらした分を足す。
    Rebase(u64),
    /// [`Linking::imports`] の `import` 番目の番地に `addend` を足したもの (2^64 で回る)。
    Bind {
        /// [`Linking::imports`] の位置。
        import: usize,
        /// 足す数。
        addend: u64,
    },
}

/// 一か所の書き換え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixup {
    /// ファイルの決めた番地 (ずらす前)。8 バイトを書く。
    pub at: u64,
    /// 書く値。
    pub value: Value,
}

/// 動的リンカがする事。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Linking<'a> {
    /// 読み込むライブラリ。指定の順。
    pub libraries: Vec<Library<'a>>,
    /// 取り込む名前。
    pub imports: Vec<Import<'a>>,
    /// 書き換える所。
    pub fixups: Vec<Fixup>,
}

/// 読めない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unlinkable {
    /// 実行ファイルでない。
    File(Refusal),
    /// ロードコマンドが欄に足りないか、ファイルの先頭を持つセグメントが無い。
    Commands,
    /// 書き換えの表が壊れている。
    Chain,
    /// 知らない版の表か、番地の形。
    Format(u32),
    /// 動的リンカが入口の前後で関数を呼ぶか、スレッドごとの変数を作るセクションがある (値は種類)。
    Section(u8),
}

/// 一つのセグメントの、番地とファイルの中の位置。
#[derive(Clone, Copy)]
pub(crate) struct Segment {
    pub(crate) address: u64,
    pub(crate) offset: u64,
    pub(crate) bytes: u64,
    /// メモリの大きさ。
    size: u64,
}

/// セグメントの中の一つのセクション。
#[derive(Clone, Copy)]
pub(crate) struct Section {
    /// 名前 (16 バイトで、短ければ後ろは 0)。
    pub(crate) name: [u8; 16],
    pub(crate) address: u64,
    pub(crate) size: u64,
    /// 旗の下の 8 ビット。
    kind: u8,
}

/// ロードコマンドから集めたもの。
#[derive(Default)]
pub(crate) struct Found<'a> {
    libraries: Vec<Library<'a>>,
    pub(crate) segments: Vec<Segment>,
    pub(crate) sections: Vec<Section>,
    /// 表の、ファイルの中の位置と大きさ。
    chains: Option<(u32, u32)>,
    /// 古い形の表 (`LC_DYLD_INFO`) のコマンドの中身。
    opcodes: Option<&'a [u8]>,
}

/// `LC_LOAD_DYLIB`・`LC_LOAD_WEAK_DYLIB`・`LC_REEXPORT_DYLIB`・`LC_LAZY_LOAD_DYLIB`・`LC_LOAD_UPWARD_DYLIB`。
const LOADS: [u32; 5] = [0xC, WEAK_LOAD, 0x8000_001F, 0x20, 0x8000_0023];
const WEAK_LOAD: u32 = 0x8000_0018;
const SEGMENT: u32 = 0x19;
/// `section_64` の大きさと、その中の旗の位置。
const SECTION: usize = 80;
const SECTION_ADDRESS: usize = 32;
const SECTION_SIZE: usize = 40;
const SECTION_FLAGS: usize = 64;
/// 動的リンカの働きが要るセクションの種類: 始めと終わりに呼ぶ関数 (`S_MOD_INIT_FUNC_POINTERS`・
/// `S_MOD_TERM_FUNC_POINTERS`・`S_INIT_FUNC_OFFSETS`) と、スレッドごとの変数 (`S_THREAD_LOCAL_VARIABLES`・
/// `S_THREAD_LOCAL_INIT_FUNCTION_POINTERS`)。
const WORKING_SECTIONS: [u8; 5] = [0x9, 0xA, 0x16, 0x13, 0x15];
const CHAINED: u32 = 0x8000_0034;
const DYLD_INFO: [u32; 2] = [0x22, 0x8000_0022];

/// ページに書き換えの無い印。
const NO_CHAIN: u16 = 0xFFFF;
/// 番地を番地で書く形 (`DYLD_CHAINED_PTR_64`) と、ファイルの先頭からの距離で書く形 (`DYLD_CHAINED_PTR_64_OFFSET`)。
const ADDRESS: u16 = 2;
const DISTANCE: u16 = 6;

fn half(bytes: &[u8], at: usize) -> Option<u16> {
    bytes.get(at..)?.first_chunk().map(|chunk| u16::from_le_bytes(*chunk))
}

/// `at` から、0 の手前まで。
fn text(bytes: &[u8], at: usize) -> Option<&[u8]> {
    let rest = bytes.get(at..)?;
    rest.iter().position(|byte| *byte == 0).and_then(|end| rest.get(..end))
}

/// `start` から `size` バイト。
fn piece(bytes: &[u8], start: u64, size: u64) -> Option<&[u8]> {
    let start = usize::try_from(start).ok()?;
    bytes.get(start..start.checked_add(usize::try_from(size).ok()?)?)
}

/// ロードコマンドを読んで集める。
fn collect(mut rest: &[u8], count: u32) -> Option<Found<'_>> {
    let mut found = Found::default();
    for _ in 0..count {
        let (id, body, after) = head(rest)?;
        rest = after;
        if LOADS.contains(&id) {
            // 名前の位置はコマンドの先頭から数える
            let at = usize::try_from(word(body, 0)?).ok()?.checked_sub(8)?;
            found.libraries.push(Library { name: text(body, at)?, weak: id == WEAK_LOAD });
        } else if id == SEGMENT {
            found.segments.push(Segment { address: long(body, 16)?, offset: long(body, 32)?, bytes: long(body, 40)?, size: long(body, 24)? });
            found.sections.extend(sections(body)?);
        } else if id == CHAINED {
            found.chains = Some((word(body, 0)?, word(body, 4)?));
        } else if DYLD_INFO.contains(&id) {
            found.opcodes = Some(body);
        }
    }
    Some(found)
}

/// セグメントのコマンド `body` の、セクション。欄が足りなければ `None`。
fn sections(body: &[u8]) -> Option<Vec<Section>> {
    let count = usize::try_from(word(body, 56)?).ok()?;
    let table = body.get(64..)?;
    let section = |number: usize| {
        let fields = table.get(number.checked_mul(SECTION)?..)?;
        let [kind, ..] = word(fields, SECTION_FLAGS)?.to_le_bytes();
        Some(Section { name: *fields.first_chunk()?, address: long(fields, SECTION_ADDRESS)?, size: long(fields, SECTION_SIZE)?, kind })
    };
    (0..count).map(section).collect()
}

/// 取り込む名前の表の番号 `ordinal` (`bits` ビット) の指す場所。
fn source(ordinal: u32, bits: u32, libraries: usize) -> Option<Source> {
    let all = 1_u32.checked_shl(bits)?;
    // (上の三つは、負の番号)
    Some(match all.checked_sub(ordinal)? {
        1 => Source::Executable,
        2 => Source::Flat,
        3 => Source::Weak,
        _ if ordinal == 0 => Source::Itself,
        _ => Source::Library(usize::try_from(ordinal).ok()?.checked_sub(1).filter(|at| *at < libraries)?),
    })
}

/// 表の見出しの後の、取り込む名前とそれぞれの足す数。
fn imports(blob: &[u8], libraries: usize) -> Result<Vec<(Import<'_>, u64)>, Unlinkable> {
    let field = |at: usize| word(blob, at).ok_or(Unlinkable::Chain);
    let offset = |at: usize| field(at).and_then(|at| usize::try_from(at).map_err(|_| Unlinkable::Chain));
    let (table, names, count, format) = (offset(8)?, offset(12)?, field(16)?, field(20)?);
    let symbols = field(24)?;
    if symbols != 0 {
        return Err(Unlinkable::Format(symbols));
    }
    let width: usize = match format {
        1 => 4,
        2 => 8,
        3 => 16,
        _ => return Err(Unlinkable::Format(format)),
    };
    let entry = |number: u32| {
        let at = usize::try_from(number).ok()?.checked_mul(width)?.checked_add(table)?;
        let (ordinal, bits, weak, name, addend) = if format == 3 {
            let packed = long(blob, at)?;
            let [a, b, c, ..] = packed.to_le_bytes();
            let name = u32::try_from(packed >> 32).ok()?;
            (u32::from(u16::from_le_bytes([a, b])), 16, c & 1 != 0, name, long(blob, at.checked_add(8)?)?)
        } else {
            let packed = word(blob, at)?;
            let [a, b, ..] = packed.to_le_bytes();
            // (足す数は符号を持つ)
            let addend = if format == 2 { i64::from(word(blob, at.checked_add(4)?)?.cast_signed()).cast_unsigned() } else { 0 };
            (u32::from(a), 8, b & 1 != 0, packed >> 9, addend)
        };
        let name = text(blob, names.checked_add(usize::try_from(name).ok()?)?)?;
        Some((Import { source: source(ordinal, bits, libraries)?, weak, name }, addend))
    };
    (0..count).map(|number| entry(number).ok_or(Unlinkable::Chain)).collect()
}

/// 鎖の一つの要素を読み、書き換える値と、次の要素までのバイト数を返す。
fn link(raw: u64, format: u16, base: u64, imports: &[(Import<'_>, u64)]) -> Option<(Value, u64)> {
    // 次までの距離は 4 バイト単位で、51 ビット目から 12 ビット
    let next = ((raw >> 51) & 0xFFF).checked_mul(4)?;
    let value = if raw >> 63 == 0 {
        let target = raw & 0xF_FFFF_FFFF;
        let target = if format == DISTANCE { base.checked_add(target)? } else { target };
        // high8 は、番地の一番上のバイト
        Value::Rebase(target | ((raw >> 36) & 0xFF) << 56)
    } else {
        let import = usize::try_from(raw & 0xFF_FFFF).ok()?;
        let (_, addend) = imports.get(import)?;
        Value::Bind { import, addend: addend.wrapping_add((raw >> 24) & 0xFF) }
    };
    Some((value, next))
}

/// 一つのセグメントの鎖を全て辿る。`blob` の `at` はそのセグメントの欄。
fn chains(program: &[u8], blob: &[u8], at: usize, base: u64, segments: &[Segment], imports: &[(Import<'_>, u64)], fixups: &mut Vec<Fixup>) -> Result<(), Unlinkable> {
    let fields = blob.get(at..).ok_or(Unlinkable::Chain)?;
    let size = half(fields, 4).ok_or(Unlinkable::Chain)?;
    let format = half(fields, 6).ok_or(Unlinkable::Chain)?;
    if format != ADDRESS && format != DISTANCE {
        return Err(Unlinkable::Format(u32::from(format)));
    }
    let start = base.checked_add(long(fields, 8).ok_or(Unlinkable::Chain)?).ok_or(Unlinkable::Chain)?;
    let segment = segments.iter().find(|segment| segment.address == start).ok_or(Unlinkable::Chain)?;
    let bytes = piece(program, segment.offset, segment.bytes).ok_or(Unlinkable::Chain)?;
    for page in 0..half(fields, 20).ok_or(Unlinkable::Chain)? {
        let first = usize::from(page).checked_mul(2).and_then(|at| at.checked_add(22)).and_then(|at| half(fields, at)).ok_or(Unlinkable::Chain)?;
        if first == NO_CHAIN {
            continue;
        }
        let page = u64::from(page).checked_mul(u64::from(size)).ok_or(Unlinkable::Chain)?;
        let mut within = u64::from(first);
        loop {
            // (鎖はページを越えない)
            if within >= u64::from(size) {
                return Err(Unlinkable::Chain);
            }
            let offset = page.checked_add(within).ok_or(Unlinkable::Chain)?;
            let raw = usize::try_from(offset).ok().and_then(|at| long(bytes, at)).ok_or(Unlinkable::Chain)?;
            let (value, next) = link(raw, format, base, imports).ok_or(Unlinkable::Chain)?;
            fixups.push(Fixup { at: start.checked_add(offset).ok_or(Unlinkable::Chain)?, value });
            if next == 0 {
                break;
            }
            within = within.checked_add(next).ok_or(Unlinkable::Chain)?;
        }
    }
    Ok(())
}

/// `file` を動かすときに動的リンカがする事を読む。表の無いファイルは、ライブラリの他は空。
///
/// # 契約
/// - 拒む: 実行ファイルでなければ `File`、コマンドが欄に足りなければ `Commands`、表が壊れていれば `Chain`、知らない版や形なら `Format`、動的リンカの働きが要るセクションがあれば `Section` @test(sake-macho linking::tests::a_broken_table_is_refused)
/// - 後: 指定の順のライブラリと、表の書き換えの全て @test(sake-macho linking::tests::a_table_reads_back_as_built)
///
/// 篩型で絞らない: どのバイトの並びでも
pub fn linking(file: &[u8]) -> Result<Linking<'_>, Unlinkable> {
    let (program, found) = open(file)?;
    resolve(program, found)
}

/// 実行ファイルの部分と、そのロードコマンドから集めたもの。
pub(crate) fn open(file: &[u8]) -> Result<(&[u8], Found<'_>), Unlinkable> {
    let slice = fat::choose(file).map_err(Unlinkable::File)?;
    let header = Head::read(file, &slice).map_err(Unlinkable::File)?;
    let program = usize::try_from(slice.at).ok().and_then(|at| file.get(at..)).ok_or(Unlinkable::Commands)?;
    let program = usize::try_from(slice.size).ok().and_then(|size| program.get(..size)).ok_or(Unlinkable::Commands)?;
    let list = commands(file, &slice, header.size, header.bytes).ok_or(Unlinkable::Commands)?;
    let found = collect(list, header.count).ok_or(Unlinkable::Commands)?;
    Ok((program, found))
}

/// 集めたものから、書き換えの表を読む。
pub(crate) fn resolve<'a>(program: &'a [u8], found: Found<'a>) -> Result<Linking<'a>, Unlinkable> {
    if let Some(section) = found.sections.iter().find(|section| WORKING_SECTIONS.contains(&section.kind)) {
        return Err(Unlinkable::Section(section.kind));
    }
    let Some((offset, size)) = found.chains else {
        let (imports, fixups) = match found.opcodes {
            Some(command) => opcodes::read(program, command, &found.segments, found.libraries.len())?,
            None => (Vec::new(), Vec::new()),
        };
        return Ok(Linking { libraries: found.libraries, imports, fixups });
    };
    // ファイルの先頭を持つセグメントが、実行ファイルの番地
    let base = found.segments.iter().find(|segment| segment.offset == 0 && segment.bytes != 0).ok_or(Unlinkable::Commands)?.address;
    let blob = piece(program, u64::from(offset), u64::from(size)).ok_or(Unlinkable::Chain)?;
    let version = word(blob, 0).ok_or(Unlinkable::Chain)?;
    if version != 0 {
        return Err(Unlinkable::Format(version));
    }
    let imports = imports(blob, found.libraries.len())?;
    let starts = word(blob, 4).and_then(|at| usize::try_from(at).ok()).ok_or(Unlinkable::Chain)?;
    let segments = word(blob, starts).ok_or(Unlinkable::Chain)?;
    let mut fixups = Vec::new();
    for number in 0..segments {
        let at = usize::try_from(number).ok().and_then(|number| number.checked_mul(4)).and_then(|at| at.checked_add(starts)?.checked_add(4));
        let at = at.and_then(|at| word(blob, at)).and_then(|at| usize::try_from(at).ok()).ok_or(Unlinkable::Chain)?;
        // (0 のセグメントに書き換えは無い)
        if at != 0 {
            chains(program, blob, starts.checked_add(at).ok_or(Unlinkable::Chain)?, base, &found.segments, &imports, &mut fixups)?;
        }
    }
    let imports = imports.into_iter().map(|(import, _)| import).collect();
    Ok(Linking { libraries: found.libraries, imports, fixups })
}

#[cfg(test)]
pub(crate) mod tests;
