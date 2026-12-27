//! 射影と自由の向き (2.14 の単位の向き) と、その上の距離。計算の丸めは FreeType の ttinterp.c (版 35) と同じ結果になる。

/// 2.14 の 1。
pub const UNIT: i64 = 1 << 14;

/// 2.14 の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vector {
    /// 横の成分。
    pub x: i64,
    /// 縦の成分。
    pub y: i64,
}

impl Vector {
    /// 横の向き。
    pub const X: Vector = Vector { x: UNIT, y: 0 };
    /// 縦の向き。
    pub const Y: Vector = Vector { x: 0, y: UNIT };

    /// 差 (`dx`, `dy`) のこの向きへの射影 (半分は 0 から遠い方へ)。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 軸の向きはその成分、他は内積を 2.14 で割った値 @test(the_projection_on_an_axis_is_the_component)
    pub(super) fn project(self, dx: i64, dy: i64) -> Option<i64> {
        if self == Vector::X {
            return Some(dx);
        }
        if self == Vector::Y {
            return Some(dy);
        }
        muldiv(dx.checked_mul(self.x)?.checked_add(dy.checked_mul(self.y)?)?, 1, UNIT)
    }

    /// 差 (`dx`, `dy`) のこの向きへの射影を、成分ごとの積を丸めてから足す (ClearType の描画)。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 成分ごとの [`muldiv`] の和。軸の向きはその成分 @test(the_projection_on_an_axis_is_the_component)
    pub(super) fn project_by_parts(self, dx: i64, dy: i64) -> Option<i64> {
        muldiv(dx, self.x, UNIT)?.checked_add(muldiv(dy, self.y, UNIT)?)
    }

    /// (`dx`, `dy`) の向きの、成分が最も近い 2.14 の値の単位の向き (ClearType の描画)。長さ 0 なら `None`。
    ///
    /// # 契約
    /// - 拒む: 長さ 0 か、溢れれば `None`
    /// - 後: 各成分は真の値に最も近い整数 (半分は 0 から遠い方へ) @test(the_nearest_vectors_have_unit_length)
    pub(super) fn nearest_unit(dx: i64, dy: i64) -> Option<Vector> {
        let square = |value: i64| u128::from(value.unsigned_abs()).checked_pow(2);
        let length = square(dx)?.checked_add(square(dy)?)?;
        let part = |value: i64| {
            // 成分の 2 倍の切り捨てに 1 を足して半分にすると、四捨五入になる。
            let twice = square(value)?.checked_mul(square(UNIT)?)?.checked_mul(4)?.checked_div(length)?.isqrt();
            let size = i64::try_from(twice.checked_add(1)? / 2).ok()?;
            size.checked_mul(value.signum())
        };
        Some(Vector { x: part(dx)?, y: part(dy)? })
    }

    /// (`dx`, `dy`) の向きの単位の向き。長さ 0 なら `None`。
    ///
    /// FreeType の FT_Vector_NormLen (32 ビットの桁あふれを使うニュートン法) と同じ値にする。
    ///
    /// # 契約
    /// - 拒む: 長さ 0 か、成分が 32 ビットに収まらなければ `None`
    /// - 後: 2.14 の長さがほぼ 1 の向き @test(the_normalized_vectors_have_unit_length)
    pub(super) fn normalized(dx: i64, dy: i64) -> Option<Vector> {
        let (wide, tall) = (u32::try_from(dx.unsigned_abs()).ok()?, u32::try_from(dy.unsigned_abs()).ok()?);
        let signed = |wide: i64, tall: i64| Vector { x: wide.saturating_mul(dx.signum()), y: tall.saturating_mul(dy.signum()) };
        match (wide, tall) {
            (0, 0) => return None,
            (0, _) => return Some(signed(0, UNIT)),
            (_, 0) => return Some(signed(UNIT, 0)),
            _ => {}
        }
        let rough = |wide: u32, tall: u32| if wide > tall { wide.saturating_add(tall >> 1) } else { tall.saturating_add(wide >> 1) };
        let length = rough(wide, tall);
        // FreeType の shift: 長さの目安を 2/3 × 2^16 から 4/3 × 2^16 に入れる。
        let zeros = length.leading_zeros();
        let above = u32::from(length >= 0xAAAA_AAAA_u32.wrapping_shr(zeros));
        let shift = i64::from(zeros).checked_sub(15)?.checked_sub(i64::from(above))?;
        let by = u32::try_from(shift.unsigned_abs()).ok()?;
        let moved = |value: u32| if shift > 0 { value.wrapping_shl(by) } else { value.wrapping_shr(by) };
        let (x, y) = (moved(wide), moved(tall));
        let length = if shift > 0 { rough(x, y) } else { moved(length) };
        let mut correction = 0x1_0000_u32.wrapping_sub(length).cast_signed();
        for _ in 0..64 {
            let corrected = |value: u32| value.wrapping_add((value.cast_signed().wrapping_mul(correction) >> 16).cast_unsigned());
            let (u, v) = (corrected(x), corrected(y));
            let squares = u.wrapping_mul(u).wrapping_add(v.wrapping_mul(v)).cast_signed();
            let error = squares.wrapping_neg().checked_div(0x200)?;
            let step = error.wrapping_mul(0x1_0000_i32.wrapping_add(correction) >> 8).checked_div(0x1_0000)?;
            correction = correction.wrapping_add(step);
            if step <= 0 {
                return Some(signed(i64::from(u / 4), i64::from(v / 4)));
            }
        }
        None
    }
}

/// `a` × `b` / `over` に最も近い整数 (半分は 0 から遠い方へ)。
///
/// # 契約
/// - 拒む: `over` が 0 か、溢れれば `None`
/// - 後: FreeType の FT_MulDiv と同じ値 @test(the_quotient_rounds_away_from_zero)
pub(super) fn muldiv(a: i64, b: i64, over: i64) -> Option<i64> {
    let product = a.checked_mul(b)?;
    let size = over.unsigned_abs();
    let magnitude = product.unsigned_abs().checked_add(size / 2)?.checked_div(size)?;
    let magnitude = i64::try_from(magnitude).ok()?;
    if (product < 0) == (over < 0) { Some(magnitude) } else { magnitude.checked_neg() }
}
