//! 実行バッファの命令を順に実行する: 装置の状態・行列・光の状態を変え、頂点を作り、描く命令を呼び手に渡す。

use sake_num::Clamped as _;
use sake_winapi::args::{ComObject, Number, ValueType};
use sake_winapi::step::Halt;

use super::{process, refused};
use crate::borrow::Surfaces;
use crate::codes::DD_OK;
use crate::device7::early::{set_light_state, set_render_state_early};
use crate::execute::slots::{Gathered, Slots};
use crate::execute::{Op, Status, decode};

/// D3DRENDERSTATE_FILLMODE。
const FILL_MODE: u32 = 8;
/// 辿る命令の数の上限。後ろへ飛ぶ分岐は受けないので、実行バッファの命令はこれより少ない。
const STEPS: usize = 0x1_0000;

/// 読んだ実行バッファ。
pub(super) struct Program {
    pub(super) stream: Vec<u8>,
    pub(super) source: Vec<u8>,
    pub(super) count: u16,
    /// 描くビューポート。
    pub(super) view: u32,
    /// ビューポートの範囲 (x, y, 幅, 高さ)。
    pub(super) area: [u32; 4],
}

/// 辿る目的。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// Execute。`clipped` は D3DEXECUTE_CLIPPED。
    Execute { clipped: bool },
    /// Pick。画面の座標の頂点を写す実行バッファだけを扱う。
    Pick,
}

/// 描く命令。
pub(super) struct Drawn {
    pub(super) kind: u32,
    pub(super) gathered: Gathered,
    pub(super) partial: bool,
    /// 命令の並びの始めからの、最初の記録の位置。
    pub(super) offset: u32,
    pub(super) view: u32,
}

/// 実行の途中の状態。
pub(super) struct Walk<'a> {
    pub(super) core: u32,
    pub(super) program: &'a Program,
    pub(super) mode: Mode,
    pub(super) slots: Slots,
    /// 頂点を作る命令があった。
    made: bool,
    /// 頂点を作る前に置いた塗り方。この実行の終わりに効く (guest/d3d1tri.golden の order)。
    fill: Option<u32>,
}

/// 装置 `core` の描画の状態 `index` を `value` にする。
fn set_render(state: &mut Surfaces<'_>, core: u32, (index, value): (u32, u32)) -> Result<(), Halt> {
    let borrowed = Surfaces { table: &mut *state.table, guest: state.guest.reborrow() };
    let answer = set_render_state_early(borrowed, (ComObject(core), ValueType(index), Number(value)))?;
    if answer.value == DD_OK { Ok(()) } else { Err(refused()) }
}

/// STATELIGHT。番号は 1 (材料) から 7。
fn set_light(state: &mut Surfaces<'_>, core: u32, (index, value): (u32, u32)) -> Result<(), Halt> {
    if !(1..=7).contains(&index) {
        return Err(refused());
    }
    let borrowed = Surfaces { table: &mut *state.table, guest: state.guest.reborrow() };
    let answer = set_light_state(borrowed, (ComObject(core), ValueType(index), Number(value)))?;
    if answer.value == DD_OK { Ok(()) } else { Err(refused()) }
}

impl Walk<'_> {
    /// 実行の終わり: 待たせた塗り方を置く。打ち切りでないので偽。
    fn finish(&self, state: &mut Surfaces<'_>) -> Result<bool, Halt> {
        if let Some(fill) = self.fill {
            set_render(state, self.core, (FILL_MODE, fill))?;
        }
        Ok(false)
    }

    fn states(&mut self, state: &mut Surfaces<'_>, records: &[(u32, u32)]) -> Result<(), Halt> {
        for (index, value) in records {
            if *index == FILL_MODE && !self.made {
                self.fill = Some(*value);
                continue;
            }
            if *index == FILL_MODE {
                self.fill = None;
            }
            set_render(state, self.core, (*index, *value))?;
        }
        Ok(())
    }

    /// STATETRANSFORM。行列の番号を覚え、中身は頂点を作るときに読む。
    fn bind(&self, state: &mut Surfaces<'_>, records: &[(u32, u32)]) -> Result<(), Halt> {
        let early = state.table.early_mut(self.core)?;
        for (kind, handle) in records {
            early.matrices.get(*handle).map_err(|_refusal| refused())?;
            let slot = usize::clamped(*kind).checked_sub(1).and_then(|at| early.bound.get_mut(at)).ok_or_else(refused)?;
            *slot = *handle;
        }
        Ok(())
    }

    fn set_status(&self, state: &mut Surfaces<'_>, Status { flags, status, extent }: Status) -> Result<(), Halt> {
        // 負の値と大きい値の範囲は測っていない。
        if flags & !3 != 0 || extent.iter().any(|edge| !(0..=2048).contains(edge)) {
            return Err(refused());
        }
        let executed = &mut state.table.early_mut(self.core)?.executed;
        if flags & 1 != 0 {
            executed.status = status;
        }
        if flags & 2 != 0 {
            executed.set(extent);
        }
        Ok(())
    }
}

/// `program` の命令を EXIT まで実行し、描く命令を `on_draw` に渡す。MATRIXLOAD で打ち切れば真。
pub(super) fn walk(state: &mut Surfaces<'_>, core: u32, (program, mode): (&Program, Mode), mut on_draw: impl FnMut(&mut Surfaces<'_>, Drawn) -> Result<(), Halt>) -> Result<bool, Halt> {
    let mut walk = Walk { core, program, mode, slots: Slots::new(program.count), made: false, fill: None };
    let mut at = 0usize;
    for _ in 0..STEPS {
        let (op, next) = decode(&program.stream, at).map_err(|_refusal| refused())?;
        let start = at;
        at = next;
        match op {
            Op::Exit => return walk.finish(state),
            Op::Draw { kind, indices, partial } => {
                if indices.is_empty() {
                    continue;
                }
                let gathered = walk.slots.gathered(&indices).map_err(|_refusal| refused())?;
                // D3DEXECUTE_UNCLIPPED でビューポートの外の頂点を描く答えは測っていない。
                if mode == (Mode::Execute { clipped: false }) && process::outside(&gathered) {
                    return Err(refused());
                }
                on_draw(state, Drawn { kind, gathered, partial, offset: u32::clamped(start.saturating_add(4)), view: program.view })?;
            }
            Op::Load(dest, source) => {
                let matrices = &mut state.table.early_mut(core)?.matrices;
                let value = matrices.get(source).map_err(|_refusal| refused())?;
                matrices.set(dest, value).map_err(|_refusal| refused())?;
                return Ok(true);
            }
            Op::Multiply(dest, left, right) => {
                let matrices = &mut state.table.early_mut(core)?.matrices;
                let left = matrices.get(left).map_err(|_refusal| refused())?;
                let right = matrices.get(right).map_err(|_refusal| refused())?;
                matrices.set(dest, sake_raster::fixed3d::mat_mul(&left, &right)).map_err(|_refusal| refused())?;
            }
            Op::Transforms(records) => walk.bind(state, &records)?,
            Op::Lights(records) => {
                for record in records {
                    set_light(state, core, record)?;
                }
            }
            Op::States(records) => walk.states(state, &records)?,
            Op::Process(records) => {
                walk.made = true;
                for record in records {
                    process::process(state, &mut walk, record)?;
                }
            }
            Op::Status(status) => walk.set_status(state, status)?,
            Op::Branch(branch) => {
                if branch.taken(state.table.early_of(core)?.executed.status) {
                    if branch.offset == 0 {
                        return walk.finish(state);
                    }
                    at = start.checked_add(usize::clamped(branch.offset)).filter(|to| *to >= next).ok_or_else(refused)?;
                }
            }
        }
    }
    Err(refused())
}
