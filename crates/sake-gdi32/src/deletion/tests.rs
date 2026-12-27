//! 選んだまま消したオブジェクトの、乱数の呼び出しの列の試験。
//!
//! モデルは実機の記録 (guest/gdirandom.golden) の全ての手を説明する規則で、DC ごとに選んでいるものの名前の列だけを持つ。

use proptest::prelude::*;
use crate::colorref::ColorRef;
use crate::pen::Pen;
use crate::surface::Rgb;
use crate::text::font::{FACE_LEN, Font};
use crate::{Bitmap, Brush, Device, Format, Gdi, Hgdi, Life, Object, Spare, Surface};
use sake_gdi32_core::objects::Deletion;

/// 種類の数: ビットマップ・ペン・ブラシ・フォント。
const KINDS: usize = 4;
/// ビットマップの種類の番号。
const BITMAPS: usize = 0;
/// フォントの種類の番号。
const FONTS: usize = 3;

/// ものの名前: 種類の番号と、作った順の番号 (0 は DC を作ったときに選ばれているもの)。
type Name = (usize, usize);

/// 一手。物は種類と、近いものから数えた番号で指す。
#[derive(Clone, Copy, Debug)]
enum Op {
    Make(usize),
    Select(usize, usize, usize),
    Delete(usize, usize),
    Save(usize),
    Restore(usize, i32),
    Renew(usize),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        2 => (0..KINDS).prop_map(Op::Make),
        6 => (0..2usize, 0..KINDS, 0..4usize).prop_map(|(dc, kind, back)| Op::Select(dc, kind, back)),
        3 => (0..KINDS, 0..3usize).prop_map(|(kind, back)| Op::Delete(kind, back)),
        2 => (0..2usize).prop_map(Op::Save),
        2 => (0..2usize, -2..3i32).prop_map(|(dc, level)| Op::Restore(dc, level)),
        1 => (0..2usize).prop_map(Op::Renew),
    ]
}

/// 規則のモデル。DC は、積んだ状態と今の状態 (末尾) の列。
#[derive(Default)]
struct Model {
    dcs: [Vec<[usize; KINDS]>; 2],
    /// 消したもの。
    deleted: Vec<Name>,
}

impl Model {
    fn uses(&self, dc: usize, (kind, at): Name) -> bool {
        self.dcs[dc].iter().any(|state| state[kind] == at)
    }

    /// 消して、どの DC も選んでいないもの。
    fn dead(&self, name: Name) -> bool {
        self.deleted.contains(&name) && !self.uses(0, name) && !self.uses(1, name)
    }

    fn select(&mut self, dc: usize, (kind, at): Name) -> Option<usize> {
        let doomed = self.deleted.contains(&(kind, at));
        if self.dead((kind, at)) || kind == FONTS && doomed || kind == BITMAPS && at != 0 && self.uses(dc ^ 1, (kind, at)) {
            return None;
        }
        let old = std::mem::replace(&mut self.dcs[dc].last_mut().expect("DC がある")[kind], at);
        Some(if kind == BITMAPS && old != at && self.deleted.contains(&(kind, old)) { 0 } else { old })
    }

    /// DeleteObject の答え。
    fn delete(&mut self, name: Name) -> bool {
        let there = !self.dead(name);
        if there && name.1 != 0 && !self.deleted.contains(&name) {
            self.deleted.push(name);
        }
        there
    }

    fn restore(&mut self, dc: usize, level: i32) -> bool {
        let saved = self.dcs[dc].len().saturating_sub(1);
        let to = match usize::try_from(level) {
            Ok(depth) => depth.checked_sub(1),
            Err(_) => usize::try_from(level.unsigned_abs()).ok().and_then(|back| saved.checked_sub(back)),
        };
        let Some(to) = to.filter(|to| *to < saved) else { return false };
        self.dcs[dc].truncate(to.saturating_add(1));
        true
    }
}

fn made(kind: usize) -> Object {
    let color = ColorRef::new(1);
    match kind {
        0 => Object::Bitmap(Bitmap::Device(Device { width: 1, height: 1, format: Format::Mono, pixels: vec![Rgb { red: 0, green: 0, blue: 0 }], spare: Spare::Zero }), None),
        1 => Object::Pen(Pen { style: 0, width: 1, color, ext: false, user: sake_raster::gdi::styled::UserRuns::NONE }),
        2 => Object::Brush(Brush::Solid(color)),
        _ => Object::Font(Box::new(Font::stock_font([0; 7], [0; FACE_LEN])), Life::Live),
    }
}

/// DC の今と積んだ状態が選んでいるもの。
fn chosen(gdi: &Gdi, dc: Hgdi) -> Vec<[Hgdi; KINDS]> {
    let Some(Object::Dc(dc)) = gdi.get(dc) else { panic!("DC がある") };
    dc.saved.iter().chain([&dc.state]).map(|state| [state.bitmap().expect("メモリ DC"), state.pen.handle(), state.brush, state.font.handle()]).collect()
}

fn memory_dc(gdi: &mut Gdi) -> Hgdi {
    let dc = gdi.new_dc(Surface::Bitmap(gdi.default_bitmap()), None);
    gdi.insert(Object::Dc(dc)).expect("DC")
}

/// SelectObject と DeleteObject の手順のうち、番地を使わない所。
fn select(gdi: &mut Gdi, dc: Hgdi, object: Hgdi) -> Option<Hgdi> {
    if gdi.is_deleted(object) {
        return None;
    }
    let old = gdi.pick(dc, object);
    assert_eq!(gdi.orphans(), []);
    old
}

fn delete(gdi: &mut Gdi, object: Hgdi) -> bool {
    match gdi.deletion(object) {
        Deletion::Missing => return false,
        Deletion::Untouched => {}
        Deletion::Keep => gdi.keep_deleted(object),
        Deletion::Doom => gdi.doom(object),
        Deletion::Remove => drop(gdi.remove(object)),
        Deletion::Destroy => {
            gdi.remove(object);
            return false;
        }
        Deletion::Refuse(case) => panic!("{case:?}"),
    }
    true
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 選ぶ・消す・積む・戻す・DC を作り直す、のどの列でも、答えと、選んでいるものと、残っているものがモデルと同じ。
    #[test]
    fn random_calls_follow_the_model(ops in prop::collection::vec(op(), 0..60)) {
        let mut gdi = Gdi::default();
        let mut dcs = [memory_dc(&mut gdi), memory_dc(&mut gdi)];
        let mut names: [Vec<Hgdi>; KINDS] = chosen(&gdi, dcs[0])[0].map(|stock| vec![stock]);
        let mut model = Model { dcs: [vec![[0; KINDS]], vec![[0; KINDS]]], deleted: Vec::new() };
        for op in ops {
            match op {
                Op::Make(kind) => names[kind].push(gdi.insert(made(kind)).expect("ハンドル")),
                Op::Select(dc, kind, back) => {
                    let at = names[kind].len().saturating_sub(1).saturating_sub(back);
                    let old = model.select(dc, (kind, at)).map(|old| names[kind][old]);
                    prop_assert_eq!(select(&mut gdi, dcs[dc], names[kind][at]), old);
                }
                Op::Delete(kind, back) => {
                    let at = names[kind].len().saturating_sub(1).saturating_sub(back);
                    prop_assert_eq!(delete(&mut gdi, names[kind][at]), model.delete((kind, at)));
                }
                Op::Save(dc) => {
                    let now = *model.dcs[dc].last().expect("DC がある");
                    model.dcs[dc].push(now);
                    prop_assert_eq!(gdi.save_dc(dcs[dc]), u32::try_from(model.dcs[dc].len().saturating_sub(1)).ok());
                }
                Op::Restore(dc, level) => {
                    prop_assert_eq!(gdi.restore_dc(dcs[dc], level), Some(model.restore(dc, level)));
                    prop_assert_eq!(gdi.orphans(), []);
                }
                Op::Renew(dc) => {
                    gdi.retire_dc(dcs[dc]);
                    // ペンとブラシは、DC を消すだけで消える。
                    prop_assert!(gdi.unselected().into_iter().all(|handle| gdi.bitmap(handle).is_some()));
                    prop_assert_eq!(gdi.orphans(), []);
                    dcs[dc] = memory_dc(&mut gdi);
                    model.dcs[dc] = vec![[0; KINDS]];
                }
            }
            for (dc, states) in dcs.into_iter().zip(&model.dcs) {
                let want: Vec<_> = states.iter().map(|state| std::array::from_fn(|kind| names[kind][state[kind]])).collect();
                prop_assert_eq!(chosen(&gdi, dc), want);
            }
            for (kind, handles) in names.iter().enumerate() {
                for (at, handle) in handles.iter().enumerate() {
                    prop_assert_eq!(gdi.is_deleted(*handle), model.dead((kind, at)), "{:?}", (kind, at));
                }
            }
        }
    }
}
