//! DC の保存、復元とビットマップの予約。

use sake_num::Clamped;
use sake::win::args::Hdc;
use sake_gdi32_core::dc::Dcs;
use sake_gdi32_core::placement::Placement;
use sake_raster::gdi::map::Mapping;
use super::{Attributes, Dc, DcState, Gdi, Hgdi, Life, Object, Surface};

impl Dc {
    /// 現在の状態と、SaveDC で保存した全状態を一度ずつ返す。
    pub(super) fn states(&self) -> impl Iterator<Item = &DcState> {
        std::iter::once(&self.state).chain(&self.saved)
    }
}

/// # 契約
/// - 拒む: 0 と範囲外の深さは None
/// - 後: 正なら 1 始まり、負なら末尾から数えた保存位置 @test(saved_states_restore_bitmap_owner)
pub(super) fn restore_index(depth: usize, level: i32) -> Option<usize> {
    let n = usize::try_from(level.unsigned_abs()).ok()?;
    if n == 0 || n > depth {
        return None;
    }
    if level > 0 { n.checked_sub(1) } else { depth.checked_sub(n) }
}

impl Gdi {
    /// いずれかの DC の現在または保存中の指定欄に handle があれば真。
    pub(super) fn selected(&self, handle: Hgdi, field: fn(&DcState) -> Hgdi) -> bool {
        self.objects.values().any(|object| matches!(object, Object::Dc(dc) if dc.states().any(|s| field(s) == handle)))
    }

    /// DC の現在の状態をその DC の積み場へ写し、深さ (1 始まり) を返す。
    ///
    /// 積み場は DC のオブジェクトの中にある。写しには積み場自身を入れないので、深さに関係なく
    /// 1 段の大きさで済む。
    ///
    /// # 契約
    /// - 拒む: DC でなければ `None` で何も変えない
    /// - 後: DC なら状態を積んで深さを返す @test(sake::guests gditext::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Hgdi) -> Option<u32>)]
    pub fn save_dc(&mut self, handle: Hgdi) -> Option<u32> {
        let dc = self.dc_object_mut(handle)?;
        dc.saved.push(dc.state.clone());
        Some(u32::clamped(dc.saved.len()))
    }

    /// DC を保存していた状態に戻し、ビットマップの持ち主も DC の描く先と一致させる。
    ///
    /// 保存中もビットマップはこの DC のもの。戻した後に参照のなくなったものだけを放す。
    /// 標準のビットマップには持ち主を付けない。戻した深さとその上は積み場から捨てる。
    ///
    /// # 契約
    /// - 拒む: DC でなければ `None`、戻す先が無ければ `Some(false)` で何も変えない
    /// - 後: 戻せれば状態を戻して `Some(true)`。模様を並べる原点は、保存する前に失っていても、戻したブラシの原点になる。フォントは [`ChosenFont::choose`] で戻す @test(sake::guests brushorg::the_default_host_matches_windows) @test(sake::guests gditext::the_default_host_matches_windows) @test(saved_states_restore_bitmap_owner)
    #[flux_rs::spec(fn(&mut Self, Hgdi, i32) -> Option<bool>)]
    pub fn restore_dc(&mut self, handle: Hgdi, level: i32) -> Option<bool> {
        let Some(Object::Dc(dc)) = self.objects.get(&handle) else { return None };
        let Some(index) = restore_index(dc.saved.len(), level) else { return Some(false) };
        let snapshot = dc.saved.get(index)?;
        if snapshot.bitmap().is_some_and(|b| !self.is_stock(b) && self.owner(b) != Some(handle))
            || !matches!(self.get(snapshot.brush), Some(Object::Brush(_))) || !matches!(self.get(snapshot.pen.handle()), Some(Object::Pen(..)))
            || self.palette(snapshot.palette).is_none()
            || !matches!(self.get(snapshot.font.handle()), Some(Object::Font(..)))
        {
            return Some(false);
        }
        let dc = self.dc_object_mut(handle)?;
        let old = dc.state.bitmap();
        let restored = dc.saved.get_mut(index)?;
        let font = dc.state.font.chosen(restored.font.handle());
        std::mem::swap(&mut dc.state, restored);
        dc.state.font = font;
        dc.state.attributes.restore_brush();
        let dropped = dc.saved.drain(index..).skip(1).filter_map(|state| state.bitmap()).collect::<Vec<_>>();
        for bitmap in old.into_iter().chain(dropped) {
            self.release_unused(handle, bitmap);
        }
        Some(true)
    }

    /// ビットマップが存在し、別の DC に予約されていなければ真。
    pub(super) fn available_bitmap(&self, bitmap: Hgdi, dc: Hgdi) -> bool {
        matches!(self.get(bitmap), Some(Object::Bitmap(_, owner)) if owner.is_none_or(|h| h == dc))
    }

    /// 現在も保存中も使っていないビットマップを放す。
    fn release_unused(&mut self, dc: Hgdi, bitmap: Hgdi) {
        if let Some(Object::Dc(obj)) = self.get(dc)
            && !obj.states().any(|s| s.bitmap() == Some(bitmap))
        {
            self.set_owner(bitmap, None);
        }
    }

    /// # 契約
    /// - 拒む: メモリ DC でないか、選べないビットマップなら何も変えず None
    /// - 後: ビットマップを替え、前のものを返す @test(saved_states_restore_bitmap_owner)。違うビットマップなら模様を並べる原点を (0, 0) に戻す @test(sake::guests brushorg::the_default_host_matches_windows)
    pub(super) fn select_bitmap(&mut self, dc: Hgdi, bitmap: Hgdi) -> Option<Hgdi> {
        if !self.available_bitmap(bitmap, dc) {
            return None;
        }
        let state = self.dc_state_mut(dc)?;
        let old = state.bitmap()?;
        state.surface = Surface::Bitmap(bitmap);
        if old != bitmap {
            state.attributes.reselect_brush();
        }
        self.set_owner(bitmap, Some(dc));
        self.release_unused(dc, old);
        Some(old)
    }

    /// ペン・ブラシ・フォント・ビットマップを DC に選び、SelectObject の返すハンドルを返す。
    ///
    /// # 契約
    /// - 拒む: メモリ DC でない DC へのビットマップ、[`Gdi::select_bitmap`] の拒むビットマップ、他の種類のもの、消したフォント、DC でないハンドルなら何も変えず None
    /// - 後: 選んで、前に選んでいたものを返す。選んだまま消したビットマップを外したときは、作ったときのビットマップを返す @test(sake::guests gdirandom::the_default_host_matches_windows) @test(random_calls_follow_the_model)
    pub(super) fn pick(&mut self, dc: Hgdi, object: Hgdi) -> Option<Hgdi> {
        let choose: fn(&mut DcState, Hgdi) -> Hgdi = match self.get(object)? {
            Object::Bitmap(..) => {
                let old = self.select_bitmap(dc, object)?;
                return Some(if old != object && self.is_doomed(old) { self.default_bitmap() } else { old });
            }
            Object::Brush(_) => |state, brush| std::mem::replace(&mut state.brush, brush),
            Object::Pen(_) => |state, pen| {
                let chosen = state.pen.chosen(pen);
                std::mem::replace(&mut state.pen, chosen).handle()
            },
            Object::Font(_, Life::Live) => |state, font| {
                let chosen = state.font.chosen(font);
                std::mem::replace(&mut state.font, chosen).handle()
            },
            Object::Font(_, Life::Deleted) | Object::Dc(_) | Object::Palette(..) | Object::ColorSpace(..) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_) => return None,
        };
        self.dc_state_mut(dc).map(|state| choose(state, object))
    }

    /// ビットマップを選んでいる DC を書き換える。
    ///
    /// # 契約
    /// - 後: 標準でないビットマップなら、選んでいる DC を `owner` にする。ビットマップでなければ何もしない @test(the_gdi_scenario_matches_windows)
    pub(super) fn set_owner(&mut self, handle: Hgdi, owner: Option<Hgdi>) {
        if !self.is_stock(handle) && let Some(Object::Bitmap(_, slot)) = self.objects.get_mut(&handle) {
            *slot = owner;
        }
    }

    /// ビットマップを選んでいる DC。
    ///
    /// # 契約
    /// - 拒む: ビットマップでないか、選ばれていなければ `None`
    /// - 後: ビットマップを選んでいる DC @test(the_gdi_scenario_matches_windows)
    #[must_use]
    pub fn owner(&self, handle: Hgdi) -> Option<Hgdi> {
        match self.objects.get(&handle) {
            Some(Object::Bitmap(_, owner)) => *owner,
            Some(Object::Brush(_) | Object::Dc(_) | Object::Palette(..) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Region(_) | Object::MetaDc(_) | Object::Metafile(_)) | None => None,
        }
    }
}

impl Dcs for Gdi {
    fn attributes(&self, dc: Hdc) -> Option<&Attributes> {
        self.dc_ref(Hgdi(dc.0)).map(|state| &state.attributes)
    }

    fn attributes_mut(&mut self, dc: Hdc) -> Option<&mut Attributes> {
        self.dc_state_mut(Hgdi(dc.0)).map(|state| &mut state.attributes)
    }

    fn placement(&self, dc: Hdc) -> Option<&Placement> {
        self.dc_ref(Hgdi(dc.0)).map(DcState::place)
    }

    fn remap(&mut self, dc: Hdc, change: &mut dyn FnMut(&mut Mapping)) -> Option<()> {
        self.dc_state_mut(Hgdi(dc.0)).map(|state| state.remap(change))
    }
}
