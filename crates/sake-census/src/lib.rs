//! sake-census: 生成した命令を数える。
//!
//! 最適化の段の Wasm の関数を命令の種類ごとに (全てと、抜け道を通らない筋で) 数え、Guest SSA の
//! ブロックの演算を、本筋・フラグだけの仕事・途中の出口だけの仕事に分けて数える。生成命令数のゲート
//! (sake-bench の codegen) とプロファイラー (熱いブロックの生成命令数) が使う。

use std::fmt::Write as _;

use sake_ssa::demand::state_uses;
use sake_ssa::ir::{Block, Effect, Input, Node, Value};
use wasmparser::{Operator, Parser, Payload, TypeRef};

#[cfg(test)]
mod tests;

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
    /// 遅延したフラグを作る `env.flags` の呼び出し。
    Flags,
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
    /// 浮動小数点の演算・比較・定数・整数との変換と読み替え (SSE の計算)。
    Float,
    /// v128 の SIMD の命令 (SSE のパックの計算と、その条件・XMM の写しの組み立て)。
    Simd,
    /// それ以外 (最適化の段が作らないはずの命令。試験が 0 であることを確かめる)。
    Other,
}

impl Kind {
    /// 全ての種類 (表の順)。
    pub const ALL: [Kind; 13] = [Kind::State, Kind::Abi, Kind::Guest, Kind::Helper, Kind::Flags, Kind::Chain, Kind::Local, Kind::Const, Kind::Control, Kind::Alu, Kind::Float, Kind::Simd, Kind::Other];

    /// 表の名前。
    ///
    /// # 契約
    /// - 後: 種類の表の名前 (全て違う) @test(every_kind_has_a_distinct_name)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Kind::State => "state",
            Kind::Abi => "abi",
            Kind::Guest => "guest",
            Kind::Helper => "helper",
            Kind::Flags => "flags",
            Kind::Chain => "chain",
            Kind::Local => "local",
            Kind::Const => "const",
            Kind::Control => "control",
            Kind::Alu => "alu",
            Kind::Float => "float",
            Kind::Simd => "simd",
            Kind::Other => "other",
        }
    }

    /// 表の位置。
    ///
    /// # 契約
    /// - 後: ALL の中の位置
    pub const fn slot(self) -> usize {
        match self {
            Kind::State => 0,
            Kind::Abi => 1,
            Kind::Guest => 2,
            Kind::Helper => 3,
            Kind::Flags => 4,
            Kind::Chain => 5,
            Kind::Local => 6,
            Kind::Const => 7,
            Kind::Control => 8,
            Kind::Alu => 9,
            Kind::Float => 10,
            Kind::Simd => 11,
            Kind::Other => 12,
        }
    }
}

/// 記憶 `memory`・位置 `offset` の読み書きの種類。
///
/// # 契約
/// - 後: 記憶 0 のレジスタ・EIP・EFLAGS の欄なら State、記憶 0 の他の欄なら Abi、他の記憶なら Guest
fn memory_kind(memory: u32, offset: u64) -> Kind {
    // レジスタ・EIP・EFLAGS の欄は FS・GS の基底の手前まで。
    match (memory, offset < u64::from(sake_wasm::abi::FS_BASE)) {
        (0, true) => Kind::State,
        (0, false) => Kind::Abi,
        (_, _) => Kind::Guest,
    }
}

/// 命令の種類。`imports` は import した関数の名前 (関数の番号の順)。
///
/// # 契約
/// - 後: 命令 `op` の種類 (import の `flags` の呼び出しは Flags、他の import の呼び出しは Helper、末尾呼び出しは Chain) @test(the_census_sorts_each_operator_into_its_kind)
fn kind(op: &Operator<'_>, imports: &[&str]) -> Kind {
    if let Some((memory, offset)) = memarg(op) {
        return memory_kind(memory, offset);
    }
    if let Operator::Call { function_index } = op {
        return match usize::try_from(*function_index).ok().and_then(|at| imports.get(at)) {
            Some(&"flags") => Kind::Flags,
            Some(_) => Kind::Helper,
            None => Kind::Other,
        };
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
    if float(op) {
        return Kind::Float;
    }
    if simd(op) {
        return Kind::Simd;
    }
    Kind::Other
}

/// v128 の SIMD の命令か (最適化の段が SSE のパックの計算に作る定数・欄の組み立てと取り出し・f32x4 と f64x2 の
/// 演算と比較・ビットの論理・全ての欄の真偽)。記憶の読み書き (v128.load) は記憶の種類に数える。
///
/// # 契約
/// - 後: 上の v128 の命令のどれかか @test(the_census_sorts_each_operator_into_its_kind)
fn simd(op: &Operator<'_>) -> bool {
    matches!(
        op,
        Operator::V128Const { .. }
            | Operator::I32x4Splat
            | Operator::I32x4ReplaceLane { .. }
            | Operator::I64x2Splat
            | Operator::I64x2ReplaceLane { .. }
            | Operator::I64x2ExtractLane { .. }
            | Operator::F32x4Add
            | Operator::F32x4Sub
            | Operator::F32x4Mul
            | Operator::F32x4Div
            | Operator::F32x4Sqrt
            | Operator::F32x4PMin
            | Operator::F32x4PMax
            | Operator::F32x4Abs
            | Operator::F32x4Eq
            | Operator::F32x4Lt
            | Operator::F32x4Ge
            | Operator::F64x2Add
            | Operator::F64x2Sub
            | Operator::F64x2Mul
            | Operator::F64x2Div
            | Operator::F64x2Sqrt
            | Operator::F64x2PMin
            | Operator::F64x2PMax
            | Operator::F64x2Abs
            | Operator::F64x2Eq
            | Operator::F64x2Lt
            | Operator::F64x2Ge
            | Operator::V128And
            | Operator::V128Or
            | Operator::I32x4AllTrue
            | Operator::I64x2AllTrue
    )
}

/// 浮動小数点の命令か (最適化の段が SSE の計算に作る f32・f64 の定数・演算・比較と、整数との変換・読み替え)。
///
/// # 契約
/// - 後: f32・f64 の定数・四則・平方根・絶対値・比較・最も近い値と切り捨て・整数からの変換・整数への切り捨て・ビットの読み替えのどれかか @test(the_census_sorts_each_operator_into_its_kind)
fn float(op: &Operator<'_>) -> bool {
    matches!(
        op,
        Operator::F32Const { .. }
            | Operator::F64Const { .. }
            | Operator::F32Add
            | Operator::F32Sub
            | Operator::F32Mul
            | Operator::F32Div
            | Operator::F32Sqrt
            | Operator::F32Abs
            | Operator::F32Eq
            | Operator::F32Ne
            | Operator::F32Lt
            | Operator::F32Le
            | Operator::F32Gt
            | Operator::F32Ge
            | Operator::F32Nearest
            | Operator::F32Trunc
            | Operator::F64Add
            | Operator::F64Sub
            | Operator::F64Mul
            | Operator::F64Div
            | Operator::F64Sqrt
            | Operator::F64Abs
            | Operator::F64Eq
            | Operator::F64Ne
            | Operator::F64Lt
            | Operator::F64Le
            | Operator::F64Gt
            | Operator::F64Ge
            | Operator::F64Nearest
            | Operator::F64Trunc
            | Operator::F64Floor
            | Operator::F64Ceil
            | Operator::F64Neg
            | Operator::F32ConvertI32S
            | Operator::F64ConvertI32S
            | Operator::F64ConvertI64S
            | Operator::I64TruncF64S
            | Operator::F64PromoteF32
            | Operator::F32DemoteF64
            | Operator::I32TruncF32S
            | Operator::I32TruncF64S
            | Operator::F32ReinterpretI32
            | Operator::I32ReinterpretF32
            | Operator::F64ReinterpretI64
            | Operator::I64ReinterpretF64
    )
}

/// 演算の命令か (32・64 ビットの整数の演算・比較・変換、選択、捨てる)。
///
/// # 契約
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
            | Operator::I64LtS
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
    | Operator::I64Store { memarg }
    | Operator::F64Store { memarg }
    | Operator::V128Load { memarg } = op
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
    pub all: [u64; Kind::ALL.len()],
    /// 種類ごとの、抜け道を通らない筋の命令の数。
    pub path: [u64; Kind::ALL.len()],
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
/// - 拒む: 読めない module か、関数がちょうど一つでなければ、その理由
/// - 後: 関数の命令の種類ごとの数 (全てと筋)、本体のバイト数、一覧 @test(the_census_sorts_each_operator_into_its_kind)
pub fn census(module: &[u8]) -> Result<Census, String> {
    let mut imports: Vec<&str> = Vec::new();
    let mut bodies = Vec::new();
    for payload in Parser::new(0).parse_all(module) {
        let payload = payload.map_err(|error| format!("module を読めない: {error}"))?;
        // 型・関数・記憶・export などの section は数えない。
        if let Payload::ImportSection(reader) = payload {
            for import in reader.into_imports() {
                let import = import.map_err(|error| format!("import: {error}"))?;
                if matches!(import.ty, TypeRef::Func(_)) {
                    imports.push(import.name);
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
        let slot = kind(op, &imports).slot();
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
    /// 本筋で計算する演算 (作用と、最後の statepoint を書くのに要る値から辿れる、定数と入口の状態でない値)。
    pub main: u64,
    /// そのうち、最後の statepoint の EFLAGS を書くのにだけ要る演算。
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
            Some(Node::Wide(_, hi, lo, divisor)) => [Some(hi), Some(lo), Some(divisor)],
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
/// - 後: 読み出し・二項演算・単項演算・選択・64 ビットの割り算なら真
const fn computed(node: Node) -> bool {
    match node {
        Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) => true,
        Node::Const(_) | Node::Input(_) => false,
    }
}

/// ブロック `block` の中身を数える。
///
/// # 契約
/// - 後: 本筋の演算・そのうち最後の EFLAGS だけが使う演算・途中の出口だけの演算・作用の数と一覧 @test(the_ssa_census_tells_flag_work_from_the_rest)
#[must_use]
pub fn ssa_census(block: &Block) -> SsaCensus {
    let last = block.steps.last();
    let effects = || block.effects.iter().flat_map(|effect| effect.operands());
    let main = reach(block, effects().chain(last.into_iter().flat_map(|step| state_uses(block, step).map(|(value, _)| value))));
    let others = reach(block, effects().chain(last.into_iter().flat_map(|step| step.after.regs.into_iter().chain([step.after.eip]))));
    let exits = reach(block, block.steps.iter().flat_map(|step| state_uses(block, step).map(|(value, _)| value)));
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
            Effect::Trap { when, trap } => writeln!(census.listing, "effect {k}: trap {trap:?} if v{}", when.0),
            Effect::LoadWide { addr, span } => writeln!(census.listing, "effect {k}: load {} bytes [v{}]", span.bytes(), addr.0),
            Effect::LoadLane { of, lane } => writeln!(census.listing, "effect {k}: lane {lane} of effect {of}"),
            Effect::StoreWide { addr, chunk } => {
                let lanes: Vec<String> = chunk.lanes().iter().map(|lane| format!("v{}", lane.0)).collect();
                writeln!(census.listing, "effect {k}: store {} bytes [v{}] = {}", chunk.span().bytes(), addr.0, lanes.join(" "))
            }
            Effect::XmmLoad { xmm, lane } => writeln!(census.listing, "effect {k}: xmm{xmm}.{lane}"),
            Effect::XmmStore { xmm, lane, value } => writeln!(census.listing, "effect {k}: xmm{xmm}.{lane} = v{}", value.0),
            Effect::Float(float) => writeln!(census.listing, "effect {k}: {float:?}"),
            Effect::X87Wait => writeln!(census.listing, "effect {k}: x87 wait"),
            Effect::X87(step) => {
                let [low, high] = step.src;
                writeln!(census.listing, "effect {k}: x87 {:?} src v{} v{} at v{} flags v{}", step.op, low.0, high.0, step.addr.0, step.flags.0)
            }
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
        Node::Wide(op, hi, lo, divisor) => format!("{op:?} v{}:v{} v{}", hi.0, lo.0, divisor.0),
    }
}

