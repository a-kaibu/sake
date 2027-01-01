//! テクスチャの段の状態の既定と、Direct3D 6 までの装置で描くときに効く段 0 の状態。
//!
//! Direct3D 6 までの装置は、レンダーステートと段の状態を別々に覚えて読ませる。描くときに効くのは、どちらの表でも後から
//! 変えた方で、覚えている値と同じ値の書き込みは何も変えない (guest/d3d6text.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// 段の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stage {
    /// 段。
    pub stage: u32,
    /// 状態の番号 (D3DTEXTURESTAGESTATETYPE)。
    pub state: u32,
}

/// 段の状態を置かないうちの値 (実機: d3d7tss.golden)。
///
/// COLOROP (1) は段 0 が MODULATE (4) で他は DISABLE (1)、ALPHAOP (4) は段 0 が SELECTARG1 (2) で他は DISABLE、COLORARG1 (2) と ALPHAARG1 (5) は TEXTURE (2)、
/// COLORARG2 (3) と ALPHAARG2 (6) は CURRENT (1)、アドレッシング (12 から 14) は WRAP (1)、フィルタ (16 から 18) は
/// POINT (1)。0 は 0xffffffff、MAXANISOTROPY (21) は 1 (実機: d3d7halcopy.golden の tss)。
#[must_use]
pub const fn texstate_default(Stage { stage, state }: Stage) -> u32 {
    match state {
        1 | 4 => {
            if stage == 0 {
                if state == 1 { 4 } else { 2 }
            } else {
                1
            }
        }
        0 => 0xffff_ffff,
        2 | 5 => 2,
        3 | 6 | 12..=14 | 16..=18 | 21 => 1,
        _ => 0,
    }
}

/// 描くときに効く、段 0 の状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Texels {
    /// 置いたことのある状態の (番号, 値)。番号はどれも一度だけ。
    changed: Vec<(u32, u32)>,
    /// アルファの演算を、透明さを持たない形式なら頂点のアルファにするか (混ぜ方の MODULATE)。
    loose: bool,
}

/// 置く段の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Put {
    /// 状態の番号。
    pub index: u32,
    /// 値。
    pub value: u32,
}

impl Texels {
    /// 状態 `index` の値。後から置いた値で、置いていなければ段 0 の既定。
    #[must_use]
    pub fn at(&self, index: u32) -> u32 {
        self.changed.iter().find(|(known, _)| *known == index).map(|(_, value)| *value).absent_with(Absent::Unset, || texstate_default(Stage { stage: 0, state: index }))
    }

    /// 置いたことのある状態の (番号, 値)。
    pub fn changed(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.changed.iter().copied()
    }

    /// アルファの演算が、透明さを持たない形式では頂点のアルファになるか。
    #[must_use]
    pub const fn loose(&self) -> bool {
        self.loose
    }

    /// 段の状態を置く。ALPHAOP (4) を置くと、混ぜ方の MODULATE の扱いは消える。
    pub fn put(&mut self, Put { index, value }: Put) {
        self.changed.retain(|(known, _)| *known != index);
        self.changed.push((index, value));
        if index == 4 {
            self.loose = false;
        }
    }

    /// レンダーステート `index` が `value` へ変わった。端の扱い (3・44・45)、境の色 (43)、拡大 (17) と縮小 (18) の補間、
    /// 混ぜ方 (21) は段の状態へ移る。縮小の補間の 1 から 6 でない値と、ほかの番号は何も変えない。
    pub fn follow(&mut self, index: usize, value: u32) {
        let puts: &[(u32, u32)] = match index {
            3 => &[(13, value), (14, value)],
            44 => &[(13, value)],
            45 => &[(14, value)],
            43 => &[(15, value)],
            17 => &[(16, if value == 2 { 2 } else { 1 })],
            18 if matches!(value, 1..=6) => &shrinking(value),
            21 => &blending(value),
            _ => &[],
        };
        for (index, value) in puts {
            self.put(Put { index: *index, value: *value });
        }
        if index == 21 {
            self.loose = matches!(value, 2 | 6);
        }
    }
}

/// 縮小の補間 (D3DTEXTUREFILTER) を、段の MINFILTER (17) と MIPFILTER (18) へ移す。2・4・6 は面の中を直線で混ぜ、3・4 は
/// 最も近い段、5・6 は隣の段と混ぜる。
const fn shrinking(value: u32) -> [(u32, u32); 2] {
    let inside = if matches!(value, 2 | 4 | 6) { 2 } else { 1 };
    let between = match value {
        3 | 4 => 2,
        5 | 6 => 3,
        _ => 1,
    };
    [(17, inside), (18, between)]
}

/// 混ぜ方 (D3DTEXTUREBLEND) を、段の COLOROP (1) と ALPHAOP (4) へ移す。DECALALPHA (3) はテクスチャの透明さで混ぜ、
/// MODULATE (2)・MODULATEALPHA (4)・6 は掛け、ADD (8) は足し、ほかはテクスチャの色のまま。
const fn blending(value: u32) -> [(u32, u32); 2] {
    let (color, alpha) = match value {
        2 | 6 => (4, 2),
        3 => (13, 3),
        4 => (4, 4),
        8 => (7, 3),
        _ => (2, 2),
    };
    [(1, color), (4, alpha)]
}

#[cfg(test)]
mod tests;
