//! 先頭へ戻らない一つのブロックの module。

use sake_ssa::ir::Block;
use sake_ssa::isa::{Entry, Statepoint};
use wasm_encoder::{BlockType, Instruction};

use super::places::Room;
use super::{MemoryPath, Sketch, Target, head};
use crate::abi::Code;
use crate::body::Body;

/// 先頭へ戻らない一つのブロック `block` の module。抜け道ごとに、入口から変わった状態を記憶へ書く。
///
/// # 契約
/// - 拒む: [`super::joined`] と同じ
/// - 後: [`super::joined`] と同じ @test(x64_modules_run_the_same_as_the_reference)
pub(super) fn module<M: Target>(head: &head::Head, block: &Block<M>, path: MemoryPath) -> Option<Vec<u8>> {
    let last = *block.steps.last()?;
    let mut changes = None;
    let sketch = Sketch::new(block, Some(last.after().next()), false, Some(&mut changes))?;
    let reads_flags = sketch.reads(M::Input::FLAGS);
    let needs = |input: M::Input| sketch.reads(input);
    let room = Room::new::<M>(needs).with(sketch.values);
    let entries: Vec<M::Input> = M::Input::all().filter(|input| needs(*input)).collect();
    let count = sketch.count;
    let mut writer = sketch.draw(&room, Body::with_capacity(block.nodes.len().saturating_mul(16)), None, path)?;
    writer.begin(!block.effects.is_empty(), &entries);
    if reads_flags {
        writer.materialize_flags();
    }
    crate::plan::short_of(&mut writer, count, false);
    writer.op(Instruction::If(BlockType::Empty));
    writer.exit(None, 0, Code::Short);
    writer.op(Instruction::End);
    writer.steps()?;
    writer.depart(&last, count);
    writer.op(Instruction::End);
    room.wrap::<M>(head, &writer.code)
}
