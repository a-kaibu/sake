//! 次の段の画像: 前の段を、画素の中心を合わせた双線形で縮める。重みは 1/256 に丸め、値は偶数の側に丸める
//! (guest/gl2later.golden、互換パック)。

#[cfg(test)]
mod tests;

use sake_num::{Absent, Clamped as _, OrAbsent as _};

use super::{Base, Level, Texels, byte};

/// 8 ビットの成分で持つことを測った内部の形式: RGB・RGBA・明るさとアルファ・アルファ・強さ。
const MEASURED: [u32; 16] = [1, 2, 3, 4, 0x1906, 0x1907, 0x1908, 0x1909, 0x190a, 0x803c, 0x8040, 0x8045, 0x8049, 0x804b, 0x8051, 0x8058];

/// 一つの向きの、読む二つの画素と、後の画素の重み (256 分の)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tap {
    first: u32,
    second: u32,
    weight: u32,
}

/// 長さ `from` を `to` に縮めるときの、`at` 番目の画素の読み方。
fn tap(at: u32, from: u32, to: u32) -> Tap {
    let (place, long, short) = (u64::from(at), u64::from(from), u64::from(to).max(1));
    // 中心の位置 ((2 at + 1) long - short) / (2 short) を 1/256 の単位に丸める。`from` は `to` 以上なので負にならない。
    let middle = place.saturating_mul(2).saturating_add(1).saturating_mul(long).saturating_sub(short);
    let position = middle.saturating_mul(256).saturating_add(short).checked_div(short.saturating_mul(2)).absent(Absent::DividedByZero, 0);
    let last = from.saturating_sub(1);
    let first = u32::clamped(position >> 8).min(last);
    let [weight, ..] = position.to_le_bytes();
    Tap { first, second: first.saturating_add(1).min(last), weight: u32::from(weight) }
}

/// 四つの画素 (左下・右下・左上・右上) の、横の重み `right` と縦の重み `up` の一成分。
fn mixed([low_left, low_right, high_left, high_right]: [u8; 4], right: u32, up: u32) -> u8 {
    let row = |left: u8, beside: u8| u32::from(left).saturating_mul(256_u32.saturating_sub(right)).saturating_add(u32::from(beside).saturating_mul(right));
    let sum = row(low_left, low_right).saturating_mul(256_u32.saturating_sub(up)).saturating_add(row(high_left, high_right).saturating_mul(up));
    let (whole, rest) = (sum >> 16, sum & 0xffff);
    let up_one = rest > 0x8000 || (rest == 0x8000 && whole & 1 == 1);
    u8::clamped(whole.saturating_add(u32::from(up_one)))
}

/// 幅 `from` の `texels` を、大きさ `to` に縮める。
fn shrunk(texels: &[[u8; 4]], [from_width, from_height]: [u32; 2], [width, height]: [u32; 2]) -> Vec<[u8; 4]> {
    let at = |column: u32, row: u32| {
        let place = u64::from(row).saturating_mul(u64::from(from_width)).saturating_add(u64::from(column));
        texels.get(usize::clamped(place)).copied().absent(Absent::PastEnd, [0; 4])
    };
    let mut made = Vec::new();
    for row in 0..height {
        let down = tap(row, from_height, height);
        for column in 0..width {
            let across = tap(column, from_width, width);
            let corners = [at(across.first, down.first), at(across.second, down.first), at(across.first, down.second), at(across.second, down.second)];
            made.push([0, 1, 2, 3].map(|part| mixed(corners.map(|corner| corner.get(part).copied().absent(Absent::PastEnd, 0)), across.weight, down.weight)));
        }
    }
    made
}

impl Level {
    /// この段の次の段の画像。
    ///
    /// # 契約
    /// - 拒む: 両方の辺が 1 なら `Ok(None)`、縁があるか、測っていない形式は `Err`
    /// - 後: 辺を半分 (1 まで) にした同じ形式の画像 @test(sake::guests gl2later::the_default_host_matches_windows)
    pub(in crate::texture) fn halved(&self) -> Result<Option<Level>, Unmeasured> {
        let looks = self.looks;
        if looks.border != 0 || !MEASURED.contains(&looks.internal.word) {
            return Err(Unmeasured);
        }
        let Some(next) = looks.halved() else { return Ok(None) };
        let (from, to) = ([looks.width, looks.height], [next.width, next.height]);
        let texels = match &self.texels {
            // アルファを持たない画像の段は、アルファ 1 を持つ。
            Texels::Bytes(texels) if matches!(looks.internal.base, Base::Rgb) => Texels::Bytes(shrunk(texels, from, to).into_iter().map(|[red, green, blue, _]| [red, green, blue, u8::MAX]).collect()),
            Texels::Bytes(texels) => Texels::Bytes(shrunk(texels, from, to)),
            Texels::Floats(texels) => {
                let held: Vec<[u8; 4]> = texels.iter().map(|texel| texel.map(byte)).collect();
                Texels::Floats(shrunk(&held, from, to).into_iter().map(|texel| texel.map(|part| f32::from(part) / 255.0)).collect())
            }
            Texels::Indices(_) => return Err(Unmeasured),
        };
        Ok(Some(Level { looks: next, texels }))
    }
}

/// 縮め方を測っていない画像。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::texture) struct Unmeasured;
