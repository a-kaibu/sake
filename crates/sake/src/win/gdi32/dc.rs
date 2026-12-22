//! DC の保存、復元とビットマップの予約。

use super::{Dc, DcState, Gdi, Hgdi, Object, Surface};

impl Dc {
    /// # 契約
    /// - 後: 現在の状態と、SaveDC で保存した全状態を一度ずつ返す
    /// - 変える: なし
    pub(super) fn states(&self) -> impl Iterator<Item = &DcState> {
        std::iter::once(&self.state).chain(&self.saved)
    }
}

/// # 契約
/// - 拒む: 0 と範囲外の深さは None
/// - 後: 正なら 1 始まり、負なら末尾から数えた保存位置 @test(saved_states_restore_bitmap_owner)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(usize, i32) -> Option<usize>)]
pub(super) fn restore_index(depth: usize, level: i32) -> Option<usize> {
    let n = usize::try_from(level.unsigned_abs()).ok()?;
    if n == 0 || n > depth {
        return None;
    }
    if level > 0 { n.checked_sub(1) } else { depth.checked_sub(n) }
}

impl Gdi {
    /// # 契約
    /// - 後: いずれかの DC の現在または保存中の指定欄に handle があれば真
    /// - 変える: なし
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
    /// - 変える: self.objects
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, Hgdi) -> Option<u32>)]
    pub fn save_dc(&mut self, handle: Hgdi) -> Option<u32> {
        let dc = self.dc_object_mut(handle)?;
        dc.saved.push(dc.state.clone());
        Some(u32::try_from(dc.saved.len()).unwrap_or(u32::MAX))
    }

    /// DC を保存していた状態に戻し、ビットマップの持ち主も DC の描く先と一致させる。
    ///
    /// 保存中もビットマップはこの DC のもの。戻した後に参照のなくなったものだけを放す。
    /// 標準のビットマップには持ち主を付けない。戻した深さとその上は積み場から捨てる。
    ///
    /// # 契約
    /// - 拒む: DC でなければ `None`、戻す先が無ければ `Some(false)` で何も変えない
    /// - 後: 戻せれば状態を戻して `Some(true)`。模様を並べる原点は、保存する前に失っていても、戻したブラシの原点になる @test(sake::guests brushorg::the_default_host_matches_windows) @test(sake::guests gditext::the_default_host_matches_windows) @test(saved_states_restore_bitmap_owner)
    /// - 変える: self.objects
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, Hgdi, i32) -> Option<bool>)]
    pub fn restore_dc(&mut self, handle: Hgdi, level: i32) -> Option<bool> {
        let Some(Object::Dc(dc)) = self.objects.get(&handle) else { return None };
        let Some(index) = restore_index(dc.saved.len(), level) else { return Some(false) };
        let snapshot = dc.saved.get(index)?;
        if snapshot.bitmap().is_some_and(|b| !self.is_stock(b) && self.owner(b) != Some(handle))
            || !matches!(self.get(snapshot.brush), Some(Object::Brush(_))) || !matches!(self.get(snapshot.pen), Some(Object::Pen(..)))
            || self.palette(snapshot.palette).is_none()
            || !matches!(self.get(snapshot.font), Some(Object::Font(..)))
        {
            return Some(false);
        }
        let dc = self.dc_object_mut(handle)?;
        let old = dc.state.bitmap();
        let restored = dc.saved.get_mut(index)?;
        std::mem::swap(&mut dc.state, restored);
        dc.state.attributes.brush_origin = dc.state.attributes.brush_origin.restored();
        let dropped = dc.saved.drain(index..).skip(1).filter_map(|state| state.bitmap()).collect::<Vec<_>>();
        for bitmap in old.into_iter().chain(dropped) {
            self.release_unused(handle, bitmap);
        }
        Some(true)
    }

    /// # 契約
    /// - 後: ビットマップが存在し、別の DC に予約されていなければ真
    /// - 変える: なし
    pub(super) fn available_bitmap(&self, bitmap: Hgdi, dc: Hgdi) -> bool {
        matches!(self.get(bitmap), Some(Object::Bitmap(_, owner)) if owner.is_none_or(|h| h == dc))
    }

    /// # 契約
    /// - 前: dc は生きている
    /// - 後: 現在も保存中も使っていないビットマップを放す
    /// - 変える: self.objects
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
    /// - 変える: self.objects
    pub(super) fn select_bitmap(&mut self, dc: Hgdi, bitmap: Hgdi) -> Option<Hgdi> {
        if !self.available_bitmap(bitmap, dc) {
            return None;
        }
        let state = self.dc_state_mut(dc)?;
        let old = state.bitmap()?;
        state.surface = Surface::Bitmap(bitmap);
        if old != bitmap {
            state.attributes.brush_origin = state.attributes.brush_origin.reselected();
        }
        self.set_owner(bitmap, Some(dc));
        self.release_unused(dc, old);
        Some(old)
    }

    /// ビットマップを選んでいる DC を書き換える。
    ///
    /// # 契約
    /// - 後: 標準でないビットマップなら、選んでいる DC を `owner` にする。ビットマップでなければ何もしない @test(the_gdi_scenario_matches_windows)
    /// - 変える: self.objects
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
            Some(Object::Brush(_) | Object::Dc(_) | Object::Palette(_) | Object::Pen(..) | Object::Font(..) | Object::ColorSpace(..) | Object::Region(_)) | None => None,
        }
    }
}
