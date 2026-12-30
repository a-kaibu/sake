//! 16 ビットの Windows の小さな実行ファイル (NE) を、試験の中で組む。
//!
//! 出力の口を持たないので、結果は終了コードで返す。確かめた値が違えば、その確かめの番号 (1 から) で終わり、全て合えば 0 で終わる。

mod number;
use number::{number, sectors, padded, counted};
mod code;

/// 区画の幅 (16 バイト)。
const SHIFT: u16 = 4;
/// NE の頭の長さ。
const HEADER: usize = 0x40;
/// 自動データの頭の、KERNEL が使う 16 バイト。
const RESERVED: usize = 0x10;
/// 再配置の種類: セレクターと位置。
const FAR: u8 = 3;
/// 再配置の種類: 位置だけ。
const OFFSET: u8 = 5;
/// スタックの大きさ。
pub const STACK: u16 = 0x1000;
/// 局所ヒープの大きさ。
pub const HEAP: u16 = 0x400;

/// 16 ビットのレジスタ (命令の番号の順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    /// AX
    Ax,
    /// CX
    Cx,
    /// DX
    Dx,
    /// BX
    Bx,
}

impl Word {
    /// ModRM の reg か r/m の欄の番号。
    const fn number(self) -> u8 {
        match self {
            Word::Ax => 0,
            Word::Cx => 1,
            Word::Dx => 2,
            Word::Bx => 3,
        }
    }

    /// レジスタと、番地 \[disp16\] を指す ModRM。
    const fn direct(self) -> u8 {
        (self.number() << 3) | 6
    }
}

/// 飛び先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label(usize);

/// 資源。
#[derive(Clone, Debug)]
struct Resource {
    kind: u16,
    /// 番号か名前。
    name: Result<u16, &'static str>,
    bytes: Vec<u8>,
}

/// 組み立て途中のプログラム。
#[derive(Debug)]
pub struct Program {
    code: Vec<u8>,
    data: Vec<u8>,
    /// import を指す所: コードの位置、再配置の種類、モジュールの番号、名前。
    imports: Vec<(usize, u8, usize, &'static str)>,
    modules: Vec<&'static str>,
    /// 決まった飛び先。
    labels: Vec<Option<usize>>,
    /// 後で埋める 16 ビット: 位置、飛び先、続きの位置からの差か。
    jumps: Vec<(usize, Label, bool)>,
    resources: Vec<Resource>,
    checks: u8,
    /// 位置か番号が欄の幅に収まらなくなった。
    outgrown: bool,
}

impl Default for Program {
    fn default() -> Program {
        Program::new()
    }
}

impl Program {
    /// 命令の無いプログラム。最初の命令が入口になる。
    #[must_use]
    pub fn new() -> Program {
        Program {
            code: Vec::new(),
            data: vec![0; RESERVED],
            imports: Vec::new(),
            modules: Vec::new(),
            labels: Vec::new(),
            jumps: Vec::new(),
            resources: Vec::new(),
            checks: 0,
            outgrown: false,
        }
    }

    /// タスクを起こす呼び出し (KERNEL.InitTask) から始まるプログラム。
    #[must_use]
    pub fn task() -> Program {
        let mut program = Program::new();
        program.call("KERNEL", "INITTASK");
        program
    }

    fn import(&mut self, kind: u8, module: &'static str, name: &'static str) {
        let index = self.modules.iter().position(|known| *known == module).unwrap_or(self.modules.len());
        if index == self.modules.len() {
            self.modules.push(module);
        }
        self.imports.push((self.code.len(), kind, index, name));
    }

    /// 命令のバイトをそのまま足す。
    pub fn raw(&mut self, bytes: &[u8]) {
        self.code.extend_from_slice(bytes);
    }

    fn with_word(&mut self, head: &[u8], value: u16) {
        self.raw(head);
        self.raw(&value.to_le_bytes());
    }

    /// 自動データに `bytes` を足し、位置を返す。
    pub fn data(&mut self, bytes: &[u8]) -> u16 {
        self.data.resize(self.data.len().next_multiple_of(2), 0);
        let at = number(self.data.len());
        self.outgrown |= at.is_none();
        self.data.extend_from_slice(bytes);
        at.unwrap_or(0)
    }

    /// 0 の `len` バイトを足し、位置を返す。
    pub fn room(&mut self, len: usize) -> u16 {
        self.data(&vec![0; len])
    }

    /// [`Program::room`] を並べて取る。
    pub fn rooms<const N: usize>(&mut self, lens: [usize; N]) -> [u16; N] {
        lens.map(|len| self.room(len))
    }

    /// 資源を足す。名前は番号か文字。
    pub fn resource(&mut self, kind: u16, name: Result<u16, &'static str>, bytes: &[u8]) {
        self.resources.push(Resource { kind, name, bytes: bytes.to_vec() });
    }

    /// import した定数を AX へ入れる。
    pub fn constant(&mut self, module: &'static str, name: &'static str) {
        self.raw(&[0xB8]);
        self.import(OFFSET, module, name);
        self.raw(&[0xFF, 0xFF]);
    }

    /// 資源の表。中身は区画 `first` から並べて `file` に足す。
    fn resource_table(&self, first: usize, file: &mut Vec<Vec<u8>>) -> Option<Vec<u8>> {
        let mut table = SHIFT.to_le_bytes().to_vec();
        let mut names: Vec<u8> = Vec::new();
        // 名前の並びの位置は、表の頭から: 幅、種類ごとの 8 + 12 バイト、終わりの 0。
        let head = self.resources.len().checked_mul(20)?.checked_add(4)?;
        let mut at = first;
        for resource in &self.resources {
            let units = sectors(resource.bytes.len());
            let name = match resource.name {
                Ok(id) => id | 0x8000,
                Err(name) => {
                    let place = number(head.checked_add(names.len())?)?;
                    counted(&mut names, name)?;
                    place
                }
            };
            for word in [resource.kind | 0x8000, 1, 0, 0, number(at)?, number(units)?, 0, name, 0, 0] {
                table.extend(word.to_le_bytes());
            }
            file.push(padded(resource.bytes.clone()));
            at = at.checked_add(units)?;
        }
        table.extend([0, 0]);
        table.extend(names);
        table.push(0);
        Some(table)
    }

    /// 組み上がったファイル。決めていない飛び先か、欄の幅に収まらない長さがあれば `None`。
    #[must_use]
    pub fn build(mut self) -> Option<Vec<u8>> {
        if self.outgrown {
            return None;
        }
        for (at, label, relative) in &self.jumps {
            let to = number(self.labels.get(label.0).copied().flatten()?)?;
            let after = if *relative { number(at.checked_add(2)?)? } else { 0 };
            self.code.get_mut(*at..)?.first_chunk_mut::<2>()?.copy_from_slice(&to.wrapping_sub(after).to_le_bytes());
        }
        // import の名前の並び (頭は空の名前)。
        let mut names = vec![0_u8];
        let mut modules = Vec::new();
        for module in &self.modules {
            modules.extend(counted(&mut names, module)?.to_le_bytes());
        }
        let mut relocations = number(self.imports.len())?.to_le_bytes().to_vec();
        for (at, kind, module, function) in &self.imports {
            relocations.extend([*kind, 2]);
            for word in [number(*at)?, number(module.checked_add(1)?)?, counted(&mut names, function)?] {
                relocations.extend(word.to_le_bytes());
            }
        }
        let (code_len, data_len) = (number(self.code.len())?, number(self.data.len())?);
        let code = padded([&self.code[..], &relocations].concat());

        // 頭の表は区画 100h までに置き、中身はその後に並べる。
        let start = 0x100_usize;
        let data_at = start.checked_add(sectors(code.len()))?;
        let after = data_at.checked_add(sectors(self.data.len()))?;
        let mut contents = vec![code, padded(self.data.clone())];
        let resources = self.resource_table(after, &mut contents)?;
        let segments: Vec<u8> = [number(start)?, code_len, 0x0100, code_len, number(data_at)?, data_len, 0x0001, data_len].iter().flat_map(|word| word.to_le_bytes()).collect();
        let resident = b"\x04TEST\0\0\0".to_vec();
        let entries = vec![0_u8, 0];
        let modules_count = number(self.modules.len())?;
        // 表の位置は、前の表の終わり。
        let mut at = HEADER;
        let mut offsets = [0_u16; 6];
        for (offset, len) in offsets.iter_mut().zip([segments.len(), resources.len(), resident.len(), modules.len(), names.len(), entries.len()]) {
            *offset = number(at)?;
            at = at.checked_add(len)?;
        }
        let [segments_at, resources_at, resident_at, modules_at, names_at, entries_at] = offsets;
        let words = [
            // 入口の表の位置と長さ、検査の値、旗 (自動データはタスクごと、保護モード)、自動データ、局所ヒープ、スタック
            entries_at, number(entries.len())?, 0, 0, 0x0302, 2, HEAP, STACK,
            // 最初の場所 (コードの頭)、スタックの場所 (自動データの後ろ)、セグメントの数、モジュールの数、常駐しない名前の長さ
            0, 1, 0, 2, 2, modules_count, 0,
            segments_at, resources_at, resident_at, modules_at, names_at,
            // 常駐しない名前の位置、動かせる入口の数、区画の幅、資源のセグメントの数、Windows 用、高速読み込みの区画、Windows 3.10
            0, 0, 0, SHIFT, 0, 2, 0, 0, 0, 0x030A,
        ];
        let header: Vec<u8> = b"NE\x05\x0A".iter().copied().chain(words.iter().flat_map(|word| word.to_le_bytes())).collect();

        let mut file = b"MZ".to_vec();
        file.resize(0x3C, 0);
        file.extend(0x40_u32.to_le_bytes());
        file.extend([header, segments, resources, resident, modules, names, entries].concat());
        let tables = start.checked_mul(16)?;
        if file.len() > tables {
            return None;
        }
        file.resize(tables, 0);
        file.extend(contents.concat());
        Some(file)
    }
}

