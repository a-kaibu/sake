//! テクスチャの単位ごとの固定機能の状態。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::Groups;
use crate::enable::Enables;
use crate::texture::blend::Env;
use crate::texture::coords::Gens;

/// GL_TEXTURE0。
pub const TEXTURE0: u32 = 0x84c0;

/// GL_TEXTURE1。
pub const TEXTURE1: u32 = 0x84c1;

/// 固定機能の状態を持つテクスチャの単位の数 (GL_MAX_TEXTURE_UNITS と GL_MAX_TEXTURE_COORDS)。
pub const UNITS: usize = 8;

/// 束ねを持つテクスチャの単位の数 (GL_MAX_COMBINED_TEXTURE_IMAGE_UNITS)。
pub const IMAGE_UNITS: u32 = 160;

/// 単位の語 `word` の、座標を持つ単位の番号。
///
/// # 契約
/// - 拒む: [`UNITS`] の外の語は `None`
/// - 後: [`TEXTURE0`] からの番号 @test(sake-gl state::random::units_come_back)
#[must_use]
pub fn coordinate_unit(word: u32) -> Option<usize> {
    word.checked_sub(TEXTURE0).and_then(|unit| usize::try_from(unit).ok()).filter(|&unit| unit < UNITS)
}

/// 一つの単位の固定機能の状態。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Unit {
    /// 単位ごとの機能の入り切り。
    pub enables: Enables,
    /// 色との合わせ方。
    pub env: Env,
    /// 座標の作り方。
    pub gens: Gens,
}

impl Unit {
    /// 作ったときの値。
    pub const START: Unit = Unit { enables: Enables::NONE, env: Env::START, gens: Gens::START };
}

/// 今の単位の番号と、単位ごとの仕舞ってある状態。今の単位の状態は [`Groups`] の欄にあり、その番号の欄は使わない。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Units {
    /// 今の単位。
    pub active: u32,
    /// 単位ごとの状態。
    pub parked: [Unit; UNITS],
}

impl Units {
    /// 作ったときの値。
    pub const START: Units = Units { active: 0, parked: [Unit::START; UNITS] };
}

impl Groups {
    /// 単位 `unit` の固定機能の状態。持たない単位は `None`。
    ///
    /// # 契約
    /// - 後: 今の単位なら今の欄、他は仕舞ってある値 @test(sake-gl state::random::units_come_back)
    #[must_use]
    pub fn unit(&self, unit: usize) -> Option<Unit> {
        let parked = self.units.parked.get(unit)?;
        Some(if usize::try_from(self.units.active) == Ok(unit) { Unit { enables: self.enables.per_unit(), env: self.env, gens: self.gens } } else { *parked })
    }

    /// 今の単位を `unit` 番にする。単位ごとの状態を仕舞って、その単位のものを出す。固定機能の状態を持たない単位は
    /// 初めの値になる。
    ///
    /// # 契約
    /// - 後: 元の単位に戻せば元の状態 @test(sake-gl state::random::units_come_back)
    pub fn switch_unit(&mut self, unit: u32) {
        if unit == self.units.active {
            return;
        }
        let held = Unit { enables: self.enables.per_unit(), env: self.env, gens: self.gens };
        if let Some(slot) = usize::try_from(self.units.active).ok().and_then(|at| self.units.parked.get_mut(at)) {
            *slot = held;
        }
        let next = usize::try_from(unit).ok().and_then(|at| self.units.parked.get(at)).copied();
        let Unit { enables, env, gens } = next.absent(Absent::PastEnd, Unit::START);
        self.enables.take_unit(enables);
        self.env = env;
        self.gens = gens;
        self.units.active = unit;
    }
}
