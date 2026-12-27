//! 呼び出しの列を、原点と伸幅だけを持つ小さなモデルに同じ順に当てて比べる。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_num::{Absent, OrAbsent as _};
use sake_geom::{Point, Size};
use sake_ordered::BTreeMap;
use sake_raster::gdi::map::Mapping;
use sake_winapi::args::{Coord, Factor, Hdc, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::super::{Attributes, Dcs};
use super::origin::*;
use super::transform::{XFORM_LEN, combine_transform, dp_to_lp, get_world_transform, lp_to_dp, matrix_bytes, modify_world_transform, set_world_transform};
use super::*;
use crate::cases::Gdi32Case;
use crate::placement::Placement;

/// DC 1 だけがある表。
struct One(Placement);

impl Dcs for One {
    fn attributes(&self, _: Hdc) -> Option<&Attributes> {
        None
    }

    fn attributes_mut(&mut self, _: Hdc) -> Option<&mut Attributes> {
        None
    }

    fn placement(&self, dc: Hdc) -> Option<&Placement> {
        (dc.0 == 1).then_some(&self.0)
    }

    fn remap(&mut self, dc: Hdc, change: &mut dyn FnMut(&mut Mapping)) -> Option<()> {
        (dc.0 == 1).then(|| {
            self.0.remap(change);
        })
    }
}

/// 出力と入力の番地。
const AT: Va = Va::new(0x1000);

/// 表と、ゲストのメモリを持つ世界。
struct World {
    dcs: One,
    env: BTreeMap<u32, u8>,
}

impl World {
    fn new() -> World {
        World { dcs: One(Placement::INITIAL), env: (AT.get()..).take(XFORM_LEN).map(|at| (at, 0)).collect() }
    }

    /// `call` を呼ぶ。
    fn call(&mut self, call: impl FnOnce(Maps<'_>) -> Result<Answer, Halt>) -> Result<Answer, Halt> {
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        call(Maps { dcs: &mut self.dcs, guest: Guest::new(&mut self.env, process), screen: Size { width: 1024, height: 768 }, width: Word::Narrow })
    }

    /// `at` からの `N` バイト。
    fn bytes<const N: usize>(&self) -> [u8; N] {
        let mut out = [0; N];
        for (at, byte) in (AT.get()..).zip(out.iter_mut()) {
            *byte = self.env.get(&at).copied().absent(Absent::NotFound, 0);
        }
        out
    }

    fn place(&mut self, bytes: &[u8]) {
        for (at, byte) in (AT.get()..).zip(bytes) {
            self.env.insert(at, *byte);
        }
    }

    fn point(&self) -> [i32; 2] {
        let [a, b, c, d, e, f, g, h] = self.bytes::<8>();
        [i32::from_le_bytes([a, b, c, d]), i32::from_le_bytes([e, f, g, h])]
    }
}

type Mover = fn(Maps<'_>, (Hdc, Coord, Coord, Va)) -> Result<Answer, Halt>;
type Scaler = fn(Maps<'_>, (Hdc, Factor, Factor, Factor, Factor, Va)) -> Result<Answer, Halt>;
type Reader = fn(Maps<'_>, (Hdc, Va)) -> Result<Answer, Halt>;

/// 原点を置く関数と動かす関数、読む関数。添え字 0 がビューポート、1 がウィンドウ。
const ORIGINS: [(Mover, Mover, Reader); 2] =
    [(set_viewport_org_ex, offset_viewport_org_ex, get_viewport_org_ex), (set_window_org_ex, offset_window_org_ex, get_window_org_ex)];

proptest! {
    /// 原点を置く・動かす関数は前の原点を書き、読む関数は今の原点を書く。
    #[test]
    fn origins_follow_the_model(calls in prop::collection::vec((0..2_usize, any::<bool>(), -1000_i32..1000, -1000_i32..1000), 0..30)) {
        let mut world = World::new();
        let mut model = [[0, 0]; 2];
        for (side, adds, x, y) in calls {
            let (set, offset, get) = ORIGINS[side];
            let moving = if adds { offset } else { set };
            prop_assert_eq!(world.call(|maps| moving(maps, (Hdc(1), Coord(x), Coord(y), AT))), Ok(Answer::new(TRUE)));
            prop_assert_eq!(world.point(), model[side]);
            model[side] = if adds { [model[side][0].saturating_add(x), model[side][1].saturating_add(y)] } else { [x, y] };
            prop_assert_eq!(world.call(|maps| get(maps, (Hdc(1), AT))), Ok(Answer::new(TRUE)));
            prop_assert_eq!(world.point(), model[side]);
        }
    }

    /// MM_TEXT では伸幅を変えられず 1 のまま、MM_ANISOTROPIC では置いた伸幅を前の値として返し、掛けると割り切れる値になる。
    #[test]
    fn extents_change_only_in_free_modes(free in any::<bool>(), width in 1_i32..500, height in 1_i32..500, num in 1_i32..8) {
        let mut world = World::new();
        let mode = if free { 8 } else { 1 };
        prop_assert_eq!(world.call(|maps| set_map_mode(maps, (Hdc(1), Number(mode)))), Ok(Answer::new(1)));
        prop_assert_eq!(world.call(|maps| get_map_mode(maps, (Hdc(1),))), Ok(Answer::new(mode)));
        let sides: [(Mover, Scaler, Reader); 2] =
            [(set_window_ext_ex, scale_window_ext_ex, get_window_ext_ex), (set_viewport_ext_ex, scale_viewport_ext_ex, get_viewport_ext_ex)];
        for (set, scale, get) in sides {
            prop_assert_eq!(world.call(|maps| set(maps, (Hdc(1), Coord(width), Coord(height), AT))), Ok(Answer::new(TRUE)));
            prop_assert_eq!(world.point(), [1, 1]);
            let by = (Hdc(1), Factor(num), Factor(1), Factor(num), Factor(1), AT);
            prop_assert_eq!(world.call(|maps| scale(maps, by)), Ok(Answer::new(TRUE)));
            prop_assert_eq!(world.point(), if free { [width, height] } else { [1, 1] });
            prop_assert_eq!(world.call(|maps| get(maps, (Hdc(1), AT))), Ok(Answer::new(TRUE)));
            prop_assert_eq!(world.point(), if free { [width.saturating_mul(num), height.saturating_mul(num)] } else { [1, 1] });
        }
    }

    /// 原点を動かすだけの写像では、LPtoDP は原点の差を足し、DPtoLP は元へ戻す。
    #[test]
    fn points_go_out_and_back(origin in (-500_i32..500, -500_i32..500), point in (-5000_i32..5000, -5000_i32..5000)) {
        let mut world = World::new();
        world.call(|maps| set_viewport_org_ex(maps, (Hdc(1), Coord(origin.0), Coord(origin.1), Va::new(0)))).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        world.place(&point_bytes(Point { x: point.0, y: point.1 }));
        prop_assert_eq!(world.call(|maps| lp_to_dp(maps, (Hdc(1), AT, Number(1)))), Ok(Answer::new(TRUE)));
        prop_assert_eq!(world.point(), [point.0.saturating_add(origin.0), point.1.saturating_add(origin.1)]);
        prop_assert_eq!(world.call(|maps| dp_to_lp(maps, (Hdc(1), AT, Number(1)))), Ok(Answer::new(TRUE)));
        prop_assert_eq!(world.point(), [point.0, point.1]);
    }

    /// 単位の行列との合成は変わらず、GM_ADVANCED の DC に置いた世界の変換は同じバイトで読める。
    #[test]
    fn world_transforms_round_trip(scale in 1_u16..100, move_by in (-100_i16..100, -100_i16..100)) {
        let matrix = [f32::from(scale), 0.0, 0.0, f32::from(scale), f32::from(move_by.0), f32::from(move_by.1)];
        let mut world = World::new();
        world.place(&matrix_bytes(matrix));
        prop_assert_eq!(world.call(|maps| set_world_transform(maps, (Hdc(1), AT))), Ok(Answer::new(FALSE)));
        prop_assert_eq!(world.call(|maps| set_graphics_mode(maps, (Hdc(1), Number(2)))), Ok(Answer::new(1)));
        prop_assert_eq!(world.call(|maps| get_graphics_mode(maps, (Hdc(1),))), Ok(Answer::new(2)));
        prop_assert_eq!(world.call(|maps| set_world_transform(maps, (Hdc(1), AT))), Ok(Answer::new(TRUE)));
        prop_assert_eq!(world.call(|maps| get_world_transform(maps, (Hdc(1), AT))), Ok(Answer::new(TRUE)));
        prop_assert_eq!(world.bytes::<24>(), matrix_bytes(matrix));
        prop_assert_eq!(world.call(|maps| modify_world_transform(maps, (Hdc(1), Va::new(0), Number(1)))), Ok(Answer::new(TRUE)));
        prop_assert_eq!(world.call(|maps| combine_transform(maps, (AT, AT, AT))), Ok(Answer::new(TRUE)));
    }

    /// NULL の DC の最後のエラーは測った通り。DC でも NULL でもないハンドルは扱わない。
    #[test]
    fn null_and_unknown_handles(x in any::<i32>(), dc in 2_u32..) {
        let mut world = World::new();
        let null = (Hdc(0), Coord(x), Coord(x), AT);
        prop_assert_eq!(world.call(|maps| set_window_ext_ex(maps, null)), Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)));
        prop_assert_eq!(world.call(|maps| set_map_mode(maps, (Hdc(0), Number(1)))), Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        prop_assert_eq!(world.call(|maps| get_window_org_ex(maps, (Hdc(0), AT))), Ok(Answer::new(FALSE)));
        prop_assert_eq!(world.call(|maps| get_window_ext_ex(maps, (Hdc(0), AT))), Ok(Answer::new(FALSE)));
        let refused = Err(Halt::Refused(Gdi32Case::NotDc.into()));
        prop_assert_eq!(world.call(|maps| set_window_ext_ex(maps, (Hdc(dc), Coord(x), Coord(x), AT))), refused);
        prop_assert_eq!(world.call(|maps| get_map_mode(maps, (Hdc(dc),))), refused);
        prop_assert_eq!(world.bytes::<XFORM_LEN>(), [0; XFORM_LEN]);
    }
}
