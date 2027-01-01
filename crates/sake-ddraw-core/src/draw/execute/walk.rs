//! 実行バッファの命令を順に実行する: 装置の状態・行列・光の状態を変え、頂点を作り、描く命令を呼び手に渡す。

use sake_num::Clamped as _;
use sake_winapi::args::{ComObject, Number, ValueType};
use sake_winapi::step::Halt;

use super::{process, refused};
use crate::borrow::Surfaces;
use crate::codes::{DD_OK, DDERR_NOTFOUND, E_FAIL, E_NOTIMPL};
use crate::transfer::texture::{Pair, load_texture};
use crate::device7::early::{set_light_state, set_render_state_early};
use crate::execute::slots::{Gathered, Slots};
use crate::execute::{Op, Status, decode};

/// D3DRENDERSTATE_FILLMODE。
const FILL_MODE: u32 = 8;
/// 転送元より段の少ないテクスチャへの TEXTURELOAD の答え。
const D3DERR_EXECUTE_TEXTURE_LEVELS: u32 = 0x8876_02d5;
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

/// 呼び手の番が来た所。
pub(super) enum Event {
    /// 描く命令。
    Draw(Drawn),
    /// EXIT (か飛び先のない分岐) に着いた。
    Exit,
    /// MATRIXLOAD か失敗した TEXTURELOAD で打ち切った。値は Execute の答え。
    Failed(u32),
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
    /// 次に読む命令の位置。
    at: usize,
    /// これまでに辿った命令の数。
    steps: usize,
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

impl<'a> Walk<'a> {
    /// 装置 `core` で `program` の始めから辿る。
    pub(super) fn new(core: u32, program: &'a Program, mode: Mode) -> Self {
        Self { core, program, mode, slots: Slots::new(program.count), at: 0, steps: 0, made: false, fill: None }
    }

    /// 実行の終わり: 待たせた塗り方を置く。
    fn finish(&self, state: &mut Surfaces<'_>) -> Result<Event, Halt> {
        if let Some(fill) = self.fill {
            set_render(state, self.core, (FILL_MODE, fill))?;
        }
        Ok(Event::Exit)
    }

    /// 描く命令か終わりまで、命令を順に実行する。
    pub(super) fn next(&mut self, state: &mut Surfaces<'_>) -> Result<Event, Halt> {
        while self.steps < STEPS {
            self.steps = self.steps.saturating_add(1);
            let start = self.at;
            let (op, next) = decode(&self.program.stream, start).map_err(|_refusal| refused())?;
            self.at = next;
            match op {
                Op::Exit => return self.finish(state),
                Op::Draw { kind, indices, partial } => {
                    if let Some(drawn) = self.drawn((kind, &indices, partial), start)? {
                        return Ok(Event::Draw(drawn));
                    }
                }
                Op::Load(dest, source) => {
                    self.load(state, dest, source)?;
                    return Ok(Event::Failed(E_FAIL));
                }
                Op::TextureLoads(records) => {
                    for record in records {
                        if let Some(answer) = self.texture_load(state, record)? {
                            return Ok(Event::Failed(answer));
                        }
                    }
                }
                Op::Branch(branch) => {
                    if !branch.taken(state.table.early_of(self.core)?.executed.status()) {
                        continue;
                    }
                    if branch.offset == 0 {
                        return self.finish(state);
                    }
                    self.at = start.checked_add(usize::clamped(branch.offset)).filter(|to| *to >= next).ok_or_else(refused)?;
                }
                other @ (Op::Multiply(..) | Op::Transforms(_) | Op::Lights(_) | Op::States(_) | Op::Process(_) | Op::Status(_)) => self.apply(state, other)?,
            }
        }
        Err(refused())
    }

    /// 描く命令の頂点を集める。頂点が無ければ描かない。
    fn drawn(&self, (kind, indices, partial): (u32, &[u16], bool), start: usize) -> Result<Option<Drawn>, Halt> {
        if indices.is_empty() {
            return Ok(None);
        }
        let gathered = self.slots.gathered(indices).map_err(|_refusal| refused())?;
        // D3DEXECUTE_UNCLIPPED でビューポートの外の頂点を描く答えは測っていない。
        if self.mode == (Mode::Execute { clipped: false }) && process::outside(&gathered) {
            return Err(refused());
        }
        Ok(Some(Drawn { kind, gathered, partial, offset: u32::clamped(start.saturating_add(4)), view: self.program.view }))
    }

    fn load(&self, state: &mut Surfaces<'_>, dest: u32, source: u32) -> Result<(), Halt> {
        let matrices = &mut state.table.early_mut(self.core)?.matrices;
        let value = matrices.get(source).map_err(|_refusal| refused())?;
        matrices.set(dest, value).map_err(|_refusal| refused())
    }

    /// TEXTURELOAD の記録一つ。写せなければ Execute の答え (guest/d3d1texload.golden)。
    fn texture_load(&self, state: &mut Surfaces<'_>, (to, from): (u32, u32)) -> Result<Option<u32>, Halt> {
        if self.mode == Mode::Pick {
            return Err(refused());
        }
        let [to, from] = [to, from].map(|handle| state.table.handles.core_of(handle));
        match load_texture(state, Pair { to, from })? {
            DD_OK => Ok(None),
            E_NOTIMPL => Ok(Some(E_NOTIMPL)),
            DDERR_NOTFOUND => Ok(Some(D3DERR_EXECUTE_TEXTURE_LEVELS)),
            _ => Err(refused()),
        }
    }

    fn multiply(&self, state: &mut Surfaces<'_>, dest: u32, left: u32, right: u32) -> Result<(), Halt> {
        let matrices = &mut state.table.early_mut(self.core)?.matrices;
        let left = matrices.get(left).map_err(|_refusal| refused())?;
        let right = matrices.get(right).map_err(|_refusal| refused())?;
        matrices.set(dest, sake_raster::fixed3d::mat_mul(&left, &right)).map_err(|_refusal| refused())
    }

    /// 装置の状態を変える命令。
    fn apply(&mut self, state: &mut Surfaces<'_>, op: Op) -> Result<(), Halt> {
        match op {
            Op::Multiply(dest, left, right) => self.multiply(state, dest, left, right),
            Op::Transforms(records) => self.bind(state, &records),
            Op::Lights(records) => records.into_iter().try_for_each(|record| set_light(state, self.core, record)),
            Op::States(records) => self.states(state, &records),
            Op::Process(records) => {
                self.made = true;
                records.into_iter().try_for_each(|record| process::process(state, self, record))
            }
            Op::Status(status) => self.set_status(state, status),
            Op::Draw { .. } | Op::Load(..) | Op::TextureLoads(_) | Op::Branch(_) | Op::Exit => Err(refused()),
        }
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
            executed.set_status(status);
        }
        if flags & 2 != 0 {
            executed.set(extent);
        }
        Ok(())
    }
}
