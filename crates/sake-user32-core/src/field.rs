//! 1 行の入力欄の、書式の長方形と文字の送り。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::Size;

/// 大きさ `size` のクライアントの欄の、升の高さが `cell` の書体での書式の長方形 (左・上・右・下)。`margins` は左の余白が下位、右が上位の語。
///
/// # 契約
/// - 拒む: 高さか幅の残らない欄は `None`
/// - 後: 左右は 1 と余白の内側、下端はクライアントを越えず、高さはそこまでの `cell`、上端は升の上下に 1 が空くなら 1、他は 0 @test(the_format_stays_inside_the_client) @kani(user_field_format)
#[must_use]
pub const fn format(size: Size<i32>, margins: u32, cell: i32) -> Option<[i32; 4]> {
    let Size { width, height } = size;
    if cell <= 0 || height <= 0 || width <= 0 {
        return None;
    }
    let left = (margins & 0xFFFF).cast_signed().saturating_add(1);
    let right = width.saturating_sub(1).saturating_sub((margins >> 16).cast_signed());
    if right <= left {
        return None;
    }
    let (top, bottom) = if height.saturating_sub(cell) >= 2 { (1, cell.saturating_add(1)) } else { (0, if cell < height { cell } else { height }) };
    Some([left, top, right, bottom])
}

/// 文字の右の端と、書式の長方形の右の端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ends {
    /// 文字の右の端。
    pub text: i32,
    /// 長方形の右の端。
    pub room: i32,
}

/// 全てを選んでフォーカスを得た欄の、文字を左へ送る量と挿入点の左端。
///
/// # 契約
/// - 拒む: 負の端か、16 ビットを超えて送る文字は `None`
/// - 後: 文字が収まれば送らず、越えれば文字の右の端を長方形の右の端に合わせる。挿入点は文字の右の端で、長方形の中に留まる @test(long_text_is_sent_left) @kani(user_field_scroll)
#[must_use]
pub const fn scrolled(Ends { text: end, room: right }: Ends) -> Option<(u16, i32)> {
    if end < 0 || right <= 0 {
        return None;
    }
    let sent = if end > right { end.saturating_sub(right) } else { 0 };
    let [low, high, 0, 0] = sent.to_le_bytes() else { return None };
    let shown = end.saturating_sub(sent);
    Some((u16::from_le_bytes([low, high]), if shown < right { shown } else { right.saturating_sub(1) }))
}

/// `start` から幅 `widths` の文字を並べた右の端。
///
/// # 契約
/// - 拒む: 桁あふれは `None`
/// - 後: `start` に幅の和を足したもの @test(widths_add_up)
#[must_use]
pub fn advance(start: i32, widths: &[i32]) -> Option<i32> {
    let mut x = start;
    for width in widths {
        x = x.checked_add(*width)?;
    }
    Some(x)
}

/// 左へ `sent` 送ったときの位置 `x` の、16 ビットの座標。
///
/// # 契約
/// - 拒む: 16 ビットに入らなければ `None`
/// - 後: `x` から `sent` を引いたもの @test(widths_add_up)
#[must_use]
pub fn unsent(x: i32, sent: u16) -> Option<i16> {
    i16::try_from(x.saturating_sub(i32::from(sent))).ok()
}
