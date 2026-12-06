//! 生成した命令の数 (生成命令数のゲート)。
//!
//! 決まった命令の列 (fixture) を、実行の統括と同じ道 ([`sake_wasm::tier::prepare`] と
//! [`sake_wasm::tier::module`]) で Guest SSA と最適化の段の Wasm にして、その中身を種類ごとに数える。
//! 数は表 (docs/perf-counts.tsv) の `codegen.<名前>` の行に、生成物そのもの (SSA と Wasm の一覧) は
//! docs/codegen/<名前>.txt に記録し、どちらも記録と一致しなければ落ちる。数が変わったときは、
//! 一覧の差分で何が増えた・減ったかを読める。
//!
//! Wasm は二通りに数える: 関数の全ての命令 (`wasm.*`) と、抜け道を通らない筋の命令 (`path.*`: 出口の
//! `if` を通らず、速い経路が当たり、周を繰り返さずに最後の出口で抜ける一回の実行で通る命令)。

use std::fmt::Write as _;

use sake_harness::Code;
use sake_meter::Off;
use sake_ssa::ir::{Block, Effect, Input, Node, Value};
use sake_wasm::head::{Head, Imports};
use wasmparser::{Operator, Parser, Payload, TypeRef};

use crate::table::Table;

#[cfg(test)]
mod tests;

/// 命令の列を置くアドレス。
pub const BASE: u32 = sake_harness::CODE;

/// 一つの命令の列。
#[derive(Clone, Copy, Debug)]
pub struct Fixture {
    /// 表の名前 (`codegen.<name>`) と一覧のファイルの名前。
    pub name: &'static str,
    /// 何を確かめるか。
    pub about: &'static str,
    /// 命令のバイト列 ([`BASE`] に置く)。
    pub code: &'static [u8],
    /// 持ち上げる命令の数 (全ての命令。最後は分岐)。
    pub insts: usize,
}

/// 命令の列の一覧。どれも分岐で終わり、全ての命令を持ち上げる。
pub const FIXTURES: &[Fixture] = &[
    Fixture { name: "cmp-jb", about: "cmp eax, ecx; jb: 符号なしの比較と条件分岐", code: &[0x39, 0xC8, 0x72, 0x10], insts: 2 },
    Fixture { name: "cmp-jl", about: "cmp eax, 5; jl: 符号つきの比較と条件分岐", code: &[0x83, 0xF8, 0x05, 0x7C, 0x10], insts: 2 },
    Fixture { name: "cmp-jbe", about: "cmp ecx, edx; jbe: CF と ZF を読む条件分岐", code: &[0x39, 0xD1, 0x76, 0x10], insts: 2 },
    Fixture { name: "test-jz", about: "test eax, eax; jz: 論理演算のフラグと条件分岐", code: &[0x85, 0xC0, 0x74, 0x10], insts: 2 },
    Fixture { name: "add-adc-jc", about: "add eax, ebx; adc edx, ecx; jc: CF を受け渡す演算と分岐", code: &[0x01, 0xD8, 0x11, 0xCA, 0x72, 0x10], insts: 3 },
    Fixture { name: "inc-jb", about: "inc eax; jb: CF を変えない演算 (入口の CF を読む)", code: &[0x40, 0x72, 0x10], insts: 2 },
    Fixture { name: "partial", about: "add al, [esi]; mov ah, al; movzx ecx, ax; inc cx; jmp: 部分幅の演算", code: &[0x02, 0x06, 0x88, 0xC4, 0x0F, 0xB7, 0xC8, 0x66, 0x41, 0xEB, 0x10], insts: 5 },
    Fixture { name: "load-store", about: "mov eax, [esi+8]; add eax, [esi+12]; mov [edi+4], eax; jmp: 読み書き", code: &[0x8B, 0x46, 0x08, 0x03, 0x46, 0x0C, 0x89, 0x47, 0x04, 0xEB, 0x10], insts: 4 },
    Fixture { name: "prologue", about: "push ebp; mov ebp, esp; sub esp, 16; call: 関数の入口", code: &[0x55, 0x89, 0xE5, 0x83, 0xEC, 0x10, 0xE8, 0, 0, 0, 0], insts: 4 },
    Fixture { name: "epilogue", about: "leave; ret: 関数の出口", code: &[0xC9, 0xC3], insts: 2 },
    Fixture { name: "count-loop", about: "dec ecx; jnz 先頭: 自分へ戻る短いループ", code: &[0x49, 0x75, 0xFD], insts: 2 },
    Fixture {
        name: "ram-loop",
        about: "mov eax, [esi]; add eax, 1; mov [esi], eax; add esi, 4; dec ecx; jnz 先頭: 読み書きするループ",
        code: &[0x8B, 0x06, 0x83, 0xC0, 0x01, 0x89, 0x06, 0x83, 0xC6, 0x04, 0x49, 0x75, 0xF3],
        insts: 6,
    },
    Fixture { name: "setcc-cmov", about: "cmp eax, ecx; setl dl; cmovb ebx, ecx; jmp: フラグから値を作る", code: &[0x39, 0xC8, 0x0F, 0x9C, 0xC2, 0x0F, 0x42, 0xD9, 0xEB, 0x10], insts: 4 },
    Fixture { name: "shift-jz", about: "shl eax, cl; sar edx, 3; jz: シフトのフラグ (回数 0 は変えない)", code: &[0xD3, 0xE0, 0xC1, 0xFA, 0x03, 0x74, 0x10], insts: 3 },
    Fixture { name: "imul-jo", about: "imul eax, ecx; jo: 積のあふれ", code: &[0x0F, 0xAF, 0xC1, 0x70, 0x10], insts: 2 },
    Fixture { name: "bsf-jz", about: "bsf eax, ecx; jz: ビットの探索 (0 なら行き先を変えない)", code: &[0x0F, 0xBC, 0xC1, 0x74, 0x10], insts: 2 },
    Fixture { name: "mov-jmp", about: "mov eax, ebx; jmp: フラグを変えない命令と、次のブロックへのつなぎ", code: &[0x89, 0xD8, 0xEB, 0x10], insts: 2 },
    Fixture { name: "jmp-reg", about: "jmp eax: 行き先がレジスタの分岐", code: &[0xFF, 0xE0], insts: 1 },
];

/// 名前 `name` の命令の列。
///
/// # 契約
/// - 前: なし
/// - 拒む: 無ければ `None`
/// - 後: 名前が `name` の命令の列 @test(every_fixture_lifts_whole_and_has_a_distinct_name)
#[must_use]
pub fn find(name: &str) -> Option<Fixture> {
    FIXTURES.iter().copied().find(|fixture| fixture.name == name)
}

/// 表のシナリオの名前。
///
/// # 契約
/// - 前: なし
/// - 後: `codegen.<名前>` @test(every_fixture_lifts_whole_and_has_a_distinct_name)
#[must_use]
pub fn scenario(fixture: Fixture) -> String {
    format!("codegen.{}", fixture.name)
}

/// Wasm の命令の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// 状態の記憶のレジスタ・EIP・EFLAGS の欄の読み書き。
    State,
    /// 状態の記憶のそれ以外の欄 (実行中のブロック・命令の数・速い経路の表と領域の基底・受け渡しの領域)。
    Abi,
    /// ゲストの記憶 (速い経路の表と、ゲストのメモリの領域) の読み書き。
    Guest,
    /// import (メモリの読み書きと演算の helper) の呼び出し。
    Helper,
    /// つなぎ (`env.chain` の末尾呼び出し)。
    Chain,
    /// 局所変数の読み書き。
    Local,
    /// 定数。
    Const,
    /// 制御 (block・loop・if・end・分岐・return)。
    Control,
    /// 演算 (比較・選択・捨てるを含む)。
    Alu,
    /// それ以外 (最適化の段が作らないはずの命令。試験が 0 であることを確かめる)。
    Other,
}

impl Kind {
    /// 全ての種類 (表の順)。
    pub const ALL: [Kind; 10] = [Kind::State, Kind::Abi, Kind::Guest, Kind::Helper, Kind::Chain, Kind::Local, Kind::Const, Kind::Control, Kind::Alu, Kind::Other];

    /// 表の名前。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 種類の表の名前 (全て違う) @test(every_kind_has_a_distinct_name)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Kind::State => "state",
            Kind::Abi => "abi",
            Kind::Guest => "guest",
            Kind::Helper => "helper",
            Kind::Chain => "chain",
            Kind::Local => "local",
            Kind::Const => "const",
            Kind::Control => "control",
            Kind::Alu => "alu",
            Kind::Other => "other",
        }
    }

    /// 表の位置。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: ALL の中の位置
    const fn slot(self) -> usize {
        match self {
            Kind::State => 0,
            Kind::Abi => 1,
            Kind::Guest => 2,
            Kind::Helper => 3,
            Kind::Chain => 4,
            Kind::Local => 5,
            Kind::Const => 6,
            Kind::Control => 7,
            Kind::Alu => 8,
            Kind::Other => 9,
        }
    }
}

/// 記憶 `memory`・位置 `offset` の読み書きの種類。
///
/// # 契約
/// - 前: なし
/// - 後: 記憶 0 のレジスタ・EIP・EFLAGS の欄なら State、記憶 0 の他の欄なら Abi、他の記憶なら Guest
fn memory_kind(memory: u32, offset: u64) -> Kind {
    // レジスタ・EIP・EFLAGS の欄は FS・GS の基底の手前まで。
    match (memory, offset < u64::from(sake_wasm::abi::FS_BASE)) {
        (0, true) => Kind::State,
        (0, false) => Kind::Abi,
        (_, _) => Kind::Guest,
    }
}

/// 命令の種類。`imports` は import した関数の数。
///
/// # 契約
/// - 前: なし
/// - 後: 命令 `op` の種類 (import の関数の呼び出しは Helper、末尾呼び出しは Chain) @test(the_census_sorts_each_operator_into_its_kind)
fn kind(op: &Operator<'_>, imports: u32) -> Kind {
    if let Some((memory, offset)) = memarg(op) {
        return memory_kind(memory, offset);
    }
    if let Operator::Call { function_index } = op {
        return if *function_index < imports { Kind::Helper } else { Kind::Other };
    }
    if matches!(op, Operator::ReturnCall { .. } | Operator::ReturnCallIndirect { .. }) {
        return Kind::Chain;
    }
    if matches!(op, Operator::LocalGet { .. } | Operator::LocalSet { .. } | Operator::LocalTee { .. }) {
        return Kind::Local;
    }
    if matches!(op, Operator::I32Const { .. } | Operator::I64Const { .. }) {
        return Kind::Const;
    }
    if matches!(
        op,
        Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. } | Operator::Else | Operator::End | Operator::Br { .. } | Operator::BrIf { .. } | Operator::BrTable { .. } | Operator::Return | Operator::Unreachable | Operator::Nop
    ) {
        return Kind::Control;
    }
    if alu(op) {
        return Kind::Alu;
    }
    Kind::Other
}

/// 演算の命令か (32・64 ビットの整数の演算・比較・変換、選択、捨てる)。
///
/// # 契約
/// - 前: なし
/// - 後: 最適化の段が作る整数の演算・比較・変換・選択・捨てるのどれかか
fn alu(op: &Operator<'_>) -> bool {
    matches!(
        op,
        Operator::I32Add
            | Operator::I32Sub
            | Operator::I32Mul
            | Operator::I32And
            | Operator::I32Or
            | Operator::I32Xor
            | Operator::I32Shl
            | Operator::I32ShrU
            | Operator::I32ShrS
            | Operator::I32Rotl
            | Operator::I32Rotr
            | Operator::I32Eq
            | Operator::I32Ne
            | Operator::I32Eqz
            | Operator::I32LtU
            | Operator::I32LtS
            | Operator::I32GtU
            | Operator::I32GtS
            | Operator::I32LeU
            | Operator::I32LeS
            | Operator::I32GeU
            | Operator::I32GeS
            | Operator::I32Clz
            | Operator::I32Ctz
            | Operator::I32Popcnt
            | Operator::I32DivU
            | Operator::I32DivS
            | Operator::I32RemU
            | Operator::I32RemS
            | Operator::I32Extend8S
            | Operator::I32Extend16S
            | Operator::I32WrapI64
            | Operator::I64Add
            | Operator::I64Sub
            | Operator::I64Mul
            | Operator::I64And
            | Operator::I64Or
            | Operator::I64Xor
            | Operator::I64Shl
            | Operator::I64ShrU
            | Operator::I64ShrS
            | Operator::I64Eq
            | Operator::I64Ne
            | Operator::I64Eqz
            | Operator::I64LtU
            | Operator::I64GtU
            | Operator::I64LeU
            | Operator::I64GeU
            | Operator::I64ExtendI32S
            | Operator::I64ExtendI32U
            | Operator::I64DivU
            | Operator::I64DivS
            | Operator::I64RemU
            | Operator::I64RemS
            | Operator::Select
            | Operator::Drop
    )
}

/// 読み書きの命令なら、その記憶と位置。
///
/// # 契約
/// - 前: なし
/// - 後: 最適化の段が作る読み書きの命令なら (記憶の番号, 即値の位置)、他は None
fn memarg(op: &Operator<'_>) -> Option<(u32, u64)> {
    let memarg = if let Operator::I32Load { memarg }
    | Operator::I32Load8U { memarg }
    | Operator::I32Load8S { memarg }
    | Operator::I32Load16U { memarg }
    | Operator::I32Load16S { memarg }
    | Operator::I64Load { memarg }
    | Operator::I32Store { memarg }
    | Operator::I32Store8 { memarg }
    | Operator::I32Store16 { memarg }
    | Operator::I64Store { memarg } = op
    {
        memarg
    } else {
        return None;
    };
    match memarg.target {
        wasmparser::MemArgTarget::Memory(memory) => Some((memory, memarg.offset)),
        wasmparser::MemArgTarget::Array(_) => None,
    }
}

/// Wasm の関数の中身の数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Census {
    /// 種類ごとの全ての命令の数 ([`Kind::ALL`] の順)。
    pub all: [u64; 10],
    /// 種類ごとの、抜け道を通らない筋の命令の数。
    pub path: [u64; 10],
    /// code section の関数の本体のバイト数。
    pub bytes: u64,
    /// 命令の一覧 (筋の命令には `>` を付け、入れ子の深さで字下げする)。
    pub listing: String,
}

/// 関数の命令の列 `ops` のうち、抜け道を通らない筋の命令の印。`if` は成り立たない (出口へ行かない)、
/// `br_if` は移らない、`br` は外のブロックの後へ移り (ループへ戻るなら、そこで終わる)、`return` と末尾
/// 呼び出しで終わる。
///
/// # 契約
/// - 前: なし
/// - 後: 筋の命令ごとに真の表 (`ops` と同じ長さ) @test(the_path_skips_exits_and_follows_branches_out)
#[must_use]
pub fn path(ops: &[Operator<'_>]) -> Vec<bool> {
    let ends = ends(ops);
    let mut on = vec![false; ops.len()];
    // 開いているブロック・ループの始まり。
    let mut open: Vec<usize> = Vec::new();
    let mut at = 0usize;
    while let Some(op) = ops.get(at) {
        if let Some(slot) = on.get_mut(at) {
            *slot = true;
        }
        if matches!(op, Operator::Block { .. } | Operator::Loop { .. }) {
            open.push(at);
        } else if matches!(op, Operator::If { .. }) {
            at = ends.get(at).copied().flatten().unwrap_or(ops.len());
        } else if matches!(op, Operator::End) {
            if open.pop().is_none() {
                break;
            }
        } else if let Operator::Br { relative_depth } = op {
            let depth = usize::try_from(*relative_depth).unwrap_or(usize::MAX);
            let Some(keep) = open.len().checked_sub(depth.saturating_add(1)) else { break };
            let Some(target) = open.get(keep).copied() else { break };
            if matches!(ops.get(target), Some(Operator::Loop { .. })) {
                break;
            }
            open.truncate(keep);
            at = ends.get(target).copied().flatten().unwrap_or(ops.len());
        } else if matches!(op, Operator::Return | Operator::ReturnCall { .. } | Operator::ReturnCallIndirect { .. } | Operator::Unreachable) {
            break;
        }
        at = at.saturating_add(1);
    }
    on
}

/// ブロック・ループ・`if` の始まりごとに、対応する `end` の位置。
///
/// # 契約
/// - 前: なし
/// - 後: 始まりの位置ごとに対応する `end` の位置 (他の位置と、閉じない始まりは None)
fn ends(ops: &[Operator<'_>]) -> Vec<Option<usize>> {
    let mut ends = vec![None; ops.len()];
    let mut open: Vec<usize> = Vec::new();
    for (at, op) in ops.iter().enumerate() {
        if matches!(op, Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. }) {
            open.push(at);
        } else if matches!(op, Operator::End)
            && let Some(start) = open.pop()
            && let Some(slot) = ends.get_mut(start)
        {
            *slot = Some(at);
        }
    }
    ends
}

/// 命令の文字列 (読み書きは名前と記憶と位置だけ)。
///
/// # 契約
/// - 前: なし
/// - 後: 読み書きなら `名前 m記憶+位置`、他は Debug の文字列
fn op_text(op: &Operator<'_>) -> String {
    let text = format!("{op:?}");
    match memarg(op) {
        Some((memory, offset)) => format!("{} m{memory}+{offset}", text.split(' ').next().unwrap_or_default()),
        None => text,
    }
}

/// module `module` の (一つの) 関数の中身を数える。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めない module か、関数がちょうど一つでなければ、その理由
/// - 後: 関数の命令の種類ごとの数 (全てと筋)、本体のバイト数、一覧 @test(the_census_sorts_each_operator_into_its_kind)
pub fn census(module: &[u8]) -> Result<Census, String> {
    let mut imports = 0u32;
    let mut bodies = Vec::new();
    for payload in Parser::new(0).parse_all(module) {
        let payload = payload.map_err(|error| format!("module を読めない: {error}"))?;
        // 型・関数・記憶・export などの section は数えない。
        if let Payload::ImportSection(reader) = payload {
            for import in reader.into_imports() {
                if matches!(import.map_err(|error| format!("import: {error}"))?.ty, TypeRef::Func(_)) {
                    imports = imports.saturating_add(1);
                }
            }
        } else if let Payload::CodeSectionEntry(body) = payload {
            bodies.push(body);
        }
    }
    let [body] = bodies.as_slice() else { return Err(format!("関数が {} 個ある (一つのはず)", bodies.len())) };
    let mut ops = Vec::new();
    let mut reader = body.get_operators_reader().map_err(|error| format!("本体: {error}"))?;
    while !reader.eof() {
        ops.push(reader.read().map_err(|error| format!("命令: {error}"))?);
    }
    let on = path(&ops);
    let mut census = Census { bytes: body.range().end.saturating_sub(body.range().start), ..Census::default() };
    let mut depth = 0usize;
    for (op, on) in ops.iter().zip(&on) {
        let slot = kind(op, imports).slot();
        if let Some(count) = census.all.get_mut(slot) {
            *count = count.saturating_add(1);
        }
        if *on && let Some(count) = census.path.get_mut(slot) {
            *count = count.saturating_add(1);
        }
        if matches!(op, Operator::End | Operator::Else) {
            depth = depth.saturating_sub(1);
        }
        let mark = if *on { '>' } else { ' ' };
        let _ = writeln!(census.listing, "{mark} {}{}", "  ".repeat(depth), op_text(op));
        if matches!(op, Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. } | Operator::Else) {
            depth = depth.saturating_add(1);
        }
    }
    Ok(census)
}

/// Guest SSA のブロックの中身の数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SsaCensus {
    /// 本筋で計算する演算 (作用と最後の statepoint から辿れる、定数と入口の状態でない値)。
    pub main: u64,
    /// そのうち、最後の statepoint の EFLAGS からだけ辿れる演算。
    pub flags: u64,
    /// 途中の出口でだけ計算する演算。
    pub exits: u64,
    /// メモリの作用。
    pub effects: u64,
    /// 一覧。
    pub listing: String,
}

/// `roots` から辿れる値の印。
///
/// # 契約
/// - 前: なし
/// - 後: `roots` から使う値を辿って届く値ごとに真の表 (値の数と同じ長さ)
fn reach(block: &Block, roots: impl Iterator<Item = Value>) -> Vec<bool> {
    let mut seen = vec![false; block.nodes.len()];
    for root in roots {
        if let Some(slot) = seen.get_mut(root.index()) {
            *slot = true;
        }
    }
    for at in (0..block.nodes.len()).rev() {
        if !seen.get(at).copied().unwrap_or(false) {
            continue;
        }
        let operands: [Option<Value>; 3] = match block.nodes.get(at).copied() {
            Some(Node::Bin(_, a, b)) => [Some(a), Some(b), None],
            Some(Node::Un(_, a)) => [Some(a), None, None],
            Some(Node::Select(c, a, b)) => [Some(c), Some(a), Some(b)],
            Some(Node::Const(_) | Node::Input(_) | Node::Load(_)) | None => [None; 3],
        };
        for operand in operands.into_iter().flatten() {
            if let Some(slot) = seen.get_mut(operand.index()) {
                *slot = true;
            }
        }
    }
    seen
}

/// 演算の値か (定数・入口の状態でない)。
///
/// # 契約
/// - 前: なし
/// - 後: 読み出し・二項演算・単項演算・選択なら真
const fn computed(node: Node) -> bool {
    match node {
        Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) => true,
        Node::Const(_) | Node::Input(_) => false,
    }
}

/// ブロック `block` の中身を数える。
///
/// # 契約
/// - 前: なし
/// - 後: 本筋の演算・そのうち最後の EFLAGS だけが使う演算・途中の出口だけの演算・作用の数と一覧 @test(the_ssa_census_tells_flag_work_from_the_rest)
#[must_use]
pub fn ssa_census(block: &Block) -> SsaCensus {
    let last = block.steps.last().map(|step| step.after);
    let effects = || block.effects.iter().flat_map(|effect| effect.operands());
    let main = reach(block, effects().chain(last.into_iter().flat_map(|state| state.values())));
    let others = reach(block, effects().chain(last.into_iter().flat_map(|state| state.regs.into_iter().chain([state.eip]))));
    let exits = reach(block, block.steps.iter().flat_map(|step| step.after.values()));
    let mut census = SsaCensus { effects: u64::try_from(block.effects.len()).unwrap_or(u64::MAX), ..SsaCensus::default() };
    for (at, node) in block.nodes.iter().enumerate() {
        let main = main.get(at).copied().unwrap_or(false);
        let flags_only = main && !others.get(at).copied().unwrap_or(false);
        let exit_only = !main && exits.get(at).copied().unwrap_or(false);
        if !(main || exit_only) {
            continue;
        }
        if computed(*node) {
            let count = if exit_only { &mut census.exits } else { &mut census.main };
            *count = count.saturating_add(1);
            if flags_only {
                census.flags = census.flags.saturating_add(1);
            }
        }
        let tag = match (exit_only, flags_only) {
            (true, _) => "exit ",
            (false, true) => "flags",
            (false, false) => "main ",
        };
        let _ = writeln!(census.listing, "{tag} v{at} = {}", node_text(*node));
    }
    for (k, effect) in block.effects.iter().enumerate() {
        let _ = match effect {
            Effect::Load { width, addr } => writeln!(census.listing, "effect {k}: load {width:?} [v{}]", addr.0),
            Effect::Store { width, addr, value } => writeln!(census.listing, "effect {k}: store {width:?} [v{}] = v{}", addr.0, value.0),
        };
    }
    for (index, step) in block.steps.iter().enumerate() {
        let state = step.after;
        let regs: Vec<String> = state.regs.iter().map(|value| format!("v{}", value.0)).collect();
        let _ = writeln!(census.listing, "step {index} (effects {}..{}): regs [{}] flags v{} eip v{}", step.first, step.end, regs.join(" "), state.flags.0, state.eip.0);
    }
    let _ = writeln!(census.listing, "stop {:?}, end {:#x}", block.stop, block.end);
    census
}

/// 値の式の文字列。
///
/// # 契約
/// - 前: なし
/// - 後: 値 `node` の式の文字列
fn node_text(node: Node) -> String {
    match node {
        Node::Const(k) => format!("{k:#x}"),
        Node::Input(input) => match input {
            Input::Reg(reg) => format!("in {reg:?}"),
            Input::Flags => "in flags".to_owned(),
            Input::FsBase => "in fs".to_owned(),
            Input::GsBase => "in gs".to_owned(),
        },
        Node::Load(effect) => format!("load#{effect}"),
        Node::Bin(op, a, b) => format!("{op:?} v{} v{}", a.0, b.0),
        Node::Un(op, a) => format!("{op:?} v{}", a.0),
        Node::Select(c, a, b) => format!("select v{} ? v{} : v{}", c.0, a.0, b.0),
    }
}

/// 命令の列の生成物。
#[derive(Clone, Debug)]
pub struct Generated {
    /// Guest SSA の数と一覧。
    pub ssa: SsaCensus,
    /// Wasm の数と一覧。
    pub wasm: Census,
}

/// 命令の列 `fixture` を最適化の段で訳して数える。
///
/// # 契約
/// - 前: なし
/// - 拒む: 持ち上げた命令の数が `insts` と違うか、分岐で終わらないか、module を作れないか読めなければ、その理由
/// - 後: 実行の統括と同じ道で作った Guest SSA と Wasm の数と一覧 @test(every_fixture_lifts_whole_and_has_a_distinct_name)
pub fn generate(fixture: Fixture) -> Result<Generated, String> {
    let mut bus = Code { base: BASE, bytes: fixture.code };
    let prepared = sake_wasm::tier::prepare(&mut bus, BASE, None, &mut Off);
    let block = prepared.block;
    if block.steps.len() != fixture.insts || block.stop != sake_ssa::ir::Stop::Branch {
        return Err(format!("{}: {} 命令を持ち上げて {:?} で止まった ({} 命令を分岐まで持ち上げるはず)", fixture.name, block.steps.len(), block.stop, fixture.insts));
    }
    let head = Head::new(Imports::Memory);
    let module = sake_wasm::tier::module(&head, &block).ok_or(format!("{}: module を作れない", fixture.name))?;
    Ok(Generated { ssa: ssa_census(&block), wasm: census(&module)? })
}

/// 命令の列 `fixture` の数を表 `table` に足す。
///
/// # 契約
/// - 前: なし
/// - 拒む: generate と同じ
/// - 後: `codegen.<名前>` の行 (ssa.main・ssa.flags・ssa.exits・ssa.effects、種類ごとの wasm.*・path.*、wasm.bytes) を足し、生成物を返す @test(measured_rows_cover_every_kind)
/// - 変える: table
pub fn measure(table: &mut Table, fixture: Fixture) -> Result<Generated, String> {
    let generated = generate(fixture)?;
    let scenario = scenario(fixture);
    let mut put = |name: String, value: u64| {
        table.insert((scenario.clone(), name), value);
    };
    put("ssa.main".to_owned(), generated.ssa.main);
    put("ssa.flags".to_owned(), generated.ssa.flags);
    put("ssa.exits".to_owned(), generated.ssa.exits);
    put("ssa.effects".to_owned(), generated.ssa.effects);
    for kind in Kind::ALL {
        put(format!("wasm.{}", kind.name()), generated.wasm.all.get(kind.slot()).copied().unwrap_or(0));
        put(format!("path.{}", kind.name()), generated.wasm.path.get(kind.slot()).copied().unwrap_or(0));
    }
    put("wasm.total".to_owned(), generated.wasm.all.iter().sum());
    put("path.total".to_owned(), generated.wasm.path.iter().sum());
    put("wasm.bytes".to_owned(), generated.wasm.bytes);
    Ok(generated)
}

/// 生成物の一覧 (docs/codegen/<名前>.txt の中身)。
///
/// # 契約
/// - 前: なし
/// - 後: 命令の列の説明とバイト、SSA の一覧、Wasm の一覧を並べた文字列 @test(listings_are_deterministic)
#[must_use]
pub fn listing(fixture: Fixture, generated: &Generated) -> String {
    let bytes: Vec<String> = fixture.code.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "# {} — {}\n# bytes: {}\n# sake-bench --update が書く (docs/perf.md「生成した命令の数」)\n\n## Guest SSA\n{}\n## Wasm (> は抜け道を通らない筋)\n{}",
        fixture.name,
        fixture.about,
        bytes.join(" "),
        generated.ssa.listing,
        generated.wasm.listing
    )
}

/// 記録した一覧 `recorded` と今の一覧 `now` の最初の違い。
///
/// # 契約
/// - 前: なし
/// - 後: 同じなら None、違えば最初に違う行の番号と前後の行 @test(listings_are_deterministic)
#[must_use]
pub fn first_difference(recorded: &str, now: &str) -> Option<String> {
    if recorded == now {
        return None;
    }
    let mut old = recorded.lines();
    let mut new = now.lines();
    let mut number = 0usize;
    loop {
        number = number.saturating_add(1);
        match (old.next(), new.next()) {
            (Some(a), Some(b)) if a == b => {}
            (a, b) => return Some(format!("{number} 行目: 記録 {:?} / 今 {:?}", a.unwrap_or("(終わり)"), b.unwrap_or("(終わり)"))),
        }
    }
}
