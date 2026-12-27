//! 16 ビットの実行ファイルの読み取りと、メモリへの並べ方、最初のタスク。
//!
//! 領域を取って番地を決めるのは使う側で、順は [`Program::arrange`]、セグメントごとのセレクター、[`Placing::link`]、[`Placing::task`]。

use sake_cpu::Reg;
use sake_cpu::segmented::{SegCpu, SegReg, Segments};
use sake_num::{Absent, OrAbsent as _};
use sake_win16::api;
use sake_win16::far::FarPointer;
use sake_win16::fixup::Address;
use sake_win16::link::{LinkError, Symbol, link};
use sake_win16::longs::entry_offset;
use sake_win16::ne::{self, AutoData, Image, Kind, Name, Stack};
use sake_win16::selector::{Selector, Selectors, Usage};

use crate::resources::{self, Resource};
use crate::segment::loaded;
use crate::system::{AfterFlat, Entry, Level, Row, Task};

/// 自動データのセグメントの長さ。
const SEGMENT: usize = 0x1_0000;
/// PSP の、引数の長さの位置。
const TAIL: usize = 0x80;
/// PSP の、環境のセレクターの位置。
pub const PSP_ENVIRONMENT: u16 = 0x2C;

/// 読んだ 16 ビットの実行ファイル。
#[derive(Debug)]
pub struct Program {
    /// NE の頭の 64 バイト。
    header: Vec<u8>,
    image: Image,
    resources: Vec<Resource>,
}

/// 並べられない実行ファイル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unplaced {
    /// 入口か自動データが無い。
    NoEntry,
    /// 自動データが 64 KiB に収まらない。
    TooLarge,
}

/// 結び付けられない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unlinked {
    /// 入口のセグメントに並ばない数の関数を import する。
    TooManyImports,
    /// イメージの再配置が食い違っている。
    Broken,
}

/// メモリへ並べる中身。
#[derive(Debug)]
pub struct Placing {
    /// NE の頭の 64 バイト。
    pub header: Vec<u8>,
    /// 資源。
    pub resources: Vec<Resource>,
    /// 自動データを 64 KiB に延ばしたイメージ。
    image: Image,
    /// 最初の場所。
    start: ne::Far,
    /// 自動データのセグメントの位置。
    data: usize,
    /// 自動データの後ろの、スタックの上と下と、局所ヒープの頭。
    after: After,
}

/// 自動データの後ろの並び: スタック、局所ヒープの順。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct After {
    /// スタックの上。
    top: u16,
    /// スタックの下。
    bottom: u16,
    /// 局所ヒープの頭。
    heap: u16,
}

impl After {
    /// 長さ `data` の自動データの後ろの、`stack` の並び。
    fn new(data: usize, (stack, size): (Stack, u16)) -> Option<After> {
        let bottom = data.checked_next_multiple_of(2)?;
        let top = match stack {
            Stack::AfterData | Stack::None => bottom.checked_add(usize::from(size))?.checked_next_multiple_of(2)?,
            Stack::At(at) => usize::from(at.offset),
        };
        match (u16::try_from(top), u16::try_from(bottom)) {
            (Ok(top), Ok(bottom)) => Some(After { top, bottom, heap: top.max(bottom) }),
            _ => None,
        }
    }
}

impl Program {
    /// 実行ファイル `exe` を読む。
    ///
    /// # 契約
    /// - 拒む: 16 ビットの実行ファイルでなければ `None` @test(other_files_are_refused)
    /// - 後: 読んだイメージと資源の中身 @test(sake::win16 a_task_starts_with_its_registers)
    #[must_use]
    pub fn read(exe: &[u8]) -> Option<Program> {
        let image = ne::parse(exe).ok()?;
        let resources = resources::extract(&image, exe);
        let at = usize::try_from(u32::from_le_bytes(*exe.get(0x3C..)?.first_chunk()?)).ok()?;
        let header = exe.get(at..)?.first_chunk::<0x40>()?.to_vec();
        Some(Program { header, image, resources })
    }

    /// メモリへの並べ方を決める。
    ///
    /// # 契約
    /// - 拒む: 入口か自動データが無いか、自動データが 64 KiB に収まらなければ [`Unplaced`]
    /// - 後: 自動データの後ろに、スタック、局所ヒープの順に置く @test(sake::win16 a_task_starts_with_its_registers)
    pub fn arrange(self) -> Result<Placing, Unplaced> {
        let Program { header, mut image, resources } = self;
        let start = image.start.ok_or(Unplaced::NoEntry)?;
        let (AutoData::Multiple(data) | AutoData::Single(data)) = image.auto_data else { return Err(Unplaced::NoEntry) };
        let data = data.index();
        let stack = (image.stack, image.stack_size);
        let segment = image.segments.get_mut(data).ok_or(Unplaced::NoEntry)?;
        let after = After::new(segment.contents.len(), stack).ok_or(Unplaced::TooLarge)?;
        segment.contents.resize(SEGMENT, 0);
        Ok(Placing { header, resources, image, start, data, after })
    }
}

/// 表 `offers` にある関数か。
type Offers = fn(module: &str, name: &str) -> bool;

/// import した名前の番地。実装している定数はその値、関数は入口のセグメント `gate` の新しい入口。
///
/// # 契約
/// - 拒む: 入口が 64 KiB に並ばない数なら [`Unlinked::TooManyImports`]
/// - 後: 番号の表で名前を決め、`offers` に無い関数は名前を残して [`Entry::Missing`] にする @test(sake::win16 what_is_not_listed_is_named)
#[flux_rs::spec(fn(&mut Vec<Entry>, Selector, Offers, &Name, Symbol) -> Result<Address, Unlinked>)]
fn import(entries: &mut Vec<Entry>, gate: Selector, offers: Offers, module: &Name, symbol: Symbol<'_>) -> Result<Address, Unlinked> {
    let text = String::from_utf8_lossy(module.bytes()).to_ascii_uppercase();
    let listed = match symbol {
        Symbol::Ordinal(ordinal) => api::numbered(text.as_bytes(), ordinal),
        Symbol::Named(name) => api::named(text.as_bytes(), name.bytes()),
    };
    if let Some(listed) = listed
        && let Some(value) = constant(&text, listed.name)
    {
        return Ok(Address { selector: 0, offset: value });
    }
    let entry = match (listed, symbol) {
        (Some(listed), _) if offers(listed.module, listed.name) => Entry::Api(Row::new(listed)),
        (Some(listed), _) => Entry::Missing { module: text, symbol: listed.name.to_string() },
        (None, Symbol::Ordinal(ordinal)) => Entry::Missing { module: text, symbol: format!("#{ordinal}") },
        (None, Symbol::Named(name)) => Entry::Missing { module: text, symbol: String::from_utf8_lossy(name.bytes()).into_owned() },
    };
    let offset = entry_offset(entries.len()).ok_or(Unlinked::TooManyImports)?;
    entries.push(entry);
    Ok(Address { selector: gate.get(), offset })
}

/// 関数でなく値を見せる KERNEL の名前の値。
///
/// # 契約
/// - 拒む: 値を見せる名前でなければ `None`
/// - 後: 値 @test(sake::win16 the_global_heap_hands_out_selectors)
#[must_use]
pub fn constant(module: &str, name: &str) -> Option<u16> {
    match (module, name) {
        ("KERNEL", "__AHSHIFT") => Some(3),
        ("KERNEL", "__AHINCR") => Some(8),
        // 保護モード、80486、エンハンスドモード、ページング、浮動小数点の CPU。
        ("KERNEL", "__WINFLAGS") => Some(0x0001 | 0x0008 | 0x0020 | 0x0400 | 0x0800),
        _ => None,
    }
}

impl Placing {
    /// セグメントの、置く中身と使い道 (番号の順)。空のセグメントは 1 バイト。
    pub fn segments(&self) -> impl Iterator<Item = (Vec<u8>, Usage)> {
        self.image.segments.iter().map(|segment| {
            let usage = if let Kind::Code { .. } = segment.kind { Usage::Code } else { Usage::Data };
            let mut contents = segment.contents.clone();
            contents.resize(contents.len().max(1), 0);
            (contents, usage)
        })
    }

    /// セグメントのセレクター `numbers` と入口のセグメント `gate` で結び付ける。答えは入口の並び。結び付けた中身は [`Placing::segments`]。
    ///
    /// # 契約
    /// - 拒む: [`Unlinked`]
    /// - 後: import は `offers` にある関数の入口か、値か、名前を挙げて止める入口を指す @test(sake::win16 what_is_not_listed_is_named)
    #[flux_rs::spec(fn(&mut Self, Selector, &[Selector], Offers) -> Result<Vec<Entry>, Unlinked>)]
    pub fn link(&mut self, gate: Selector, numbers: &[Selector], offers: Offers) -> Result<Vec<Entry>, Unlinked> {
        let mut entries = Vec::new();
        match link(&mut self.image, numbers, |module, symbol| import(&mut entries, gate, offers, module, symbol)) {
            Ok(()) => Ok(entries),
            Err(LinkError::Import(refused)) => Err(refused),
            Err(LinkError::Selectors | LinkError::Missing | LinkError::Site) => Err(Unlinked::Broken),
        }
    }

    /// モジュールの名前。
    #[must_use]
    pub fn name(&self) -> &[u8] {
        self.image.module.bytes()
    }

    /// 自動データのセレクター。
    #[must_use]
    pub fn data(&self, numbers: &[Selector]) -> Option<Selector> {
        numbers.get(self.data).copied()
    }

    /// 最初のタスク。32 ビットの初めの仕事が戻るのを、32 ビットの ESP `esp` で待つ。
    ///
    /// # 契約
    /// - 拒む: 最初の場所か自動データのセレクターを、レジスタに読み込めなければ `None`
    /// - 後: 最初の場所から走る。BX にスタックの、CX にヒープの大きさ、DI に実体、ES に PSP @test(sake::win16 a_task_starts_with_its_registers)
    #[must_use]
    pub fn task(&self, selectors: &Selectors, numbers: &[Selector], psp: Selector, esp: u32) -> Option<Task> {
        let load = |reg, selector: u16| loaded(reg, selector, selectors.find(selector)).ok();
        let code = numbers.get(self.start.segment.index())?.get();
        let own = self.data(numbers)?.get();
        let segments = Segments { es: load(SegReg::Es, psp.get())?, cs: load(SegReg::Cs, code)?, ss: load(SegReg::Ss, own)?, ds: load(SegReg::Ds, own)?, fs: load(SegReg::Fs, 0)?, gs: load(SegReg::Gs, 0)? };
        let mut cpu = SegCpu { cpu: sake_cpu::Cpu::new(u32::from(self.start.offset)), segments, holds_interrupts: false };
        for (reg, value) in [(Reg::Ebx, self.image.stack_size), (Reg::Ecx, self.image.heap), (Reg::Edi, own), (Reg::Esp, self.after.top)] {
            cpu.cpu.set_reg(reg, u32::from(value));
        }
        let first = Level::Flat { back: AfterFlat::Plain, keep: Vec::new(), scratch: Vec::new(), esp };
        Some(Task { cpu, levels: vec![first], data: own, psp: psp.get(), heap: sake_win16::heap::Local::new(self.after.heap..0xFFFE), stack: (self.after.top, self.after.bottom) })
    }
}

/// コマンド行 `command` の、実行ファイルの名前の後ろ (PSP に入る 126 バイトまで)。名前の後ろの空白を含む。
///
/// # 契約
/// - 後: 引用符で囲んだ名前は閉じる引用符まで、囲まない名前は空白の前まで飛ばす @test(the_command_tail_follows_the_name)
#[must_use]
pub fn arguments(command: &[u8]) -> Vec<u8> {
    let (body, end, skipped) = command.strip_prefix(b"\"").map(|quoted| (quoted, b'"', 1)).absent(Absent::NotFound, (command, b' ', 0));
    let rest = body.iter().position(|byte| *byte == end).and_then(|at| body.get(at.saturating_add(skipped)..)).absent(Absent::NotFound, &[]);
    rest.iter().take(0x7E).copied().collect()
}

/// プログラムの前置き (PSP): 頭に INT 20h、0x2C に環境のセレクター、0x80 に引数 `tail` の長さ、0x81 から引数。
///
/// # 契約
/// - 拒む: 引数が 126 バイトを越えれば `None`
/// - 後: 256 バイトの前置き @test(the_prefix_holds_the_tail)
#[must_use]
pub fn prefix(tail: &[u8], environment: Selector) -> Option<Vec<u8>> {
    let mut psp = vec![0u8; 0x100];
    psp.first_chunk_mut::<2>()?.copy_from_slice(&[0xCD, 0x20]);
    psp.get_mut(usize::from(PSP_ENVIRONMENT)..)?.first_chunk_mut::<2>()?.copy_from_slice(&environment.get().to_le_bytes());
    let line = [&[u8::try_from(tail.len()).ok()?][..], tail, &[0x0D]].concat();
    psp.get_mut(TAIL..)?.get_mut(..line.len())?.copy_from_slice(&line);
    Some(psp)
}

/// PSP のセレクター `psp` の、環境のセレクターの欄。
#[must_use]
pub const fn environment_at(psp: u16) -> FarPointer {
    FarPointer { selector: psp, offset: PSP_ENVIRONMENT }
}

/// 環境のセグメント: 変数の並び `variables` の後ろに、個数 1 と実行ファイルのパス `path`。
#[must_use]
pub fn environment(variables: &[u8], path: &[u8]) -> Vec<u8> {
    [variables, &[1, 0], path, &[0]].concat()
}

#[cfg(test)]
mod tests;
