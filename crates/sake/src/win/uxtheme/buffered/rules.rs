//! 描画のバッファの純な規則: 画素の形、大きさ、写す四角、画素の変え方。

use crate::win::gdi32::surface::Depth;
use crate::win::geom::Rect;

/// BP_PAINTPARAMS の大きさ。
pub(super) const PARAMS_SIZE: u32 = 16;

/// 最初の描画のバッファのハンドル (値はゲストが見比べるだけで、読みに行かない)。
const FIRST: u32 = 0x00D8_0008;
/// 次のハンドルまでの差。
const STEP: u32 = 8;

/// 前に `begun` 個のバッファを始めたときの、次のバッファのハンドル。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: NULL でなく、前のどのハンドルより大きい @kani(buffered_paint_handles)
///
/// 篩型で絞らない: 数はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub(super) const fn handle(begun: u32) -> Option<u32> {
    match begun.checked_mul(STEP) {
        Some(past) => past.checked_add(FIRST),
        None => None,
    }
}

/// BufferedPaintInit の後の、残る呼び出しの数。
///
/// # 契約
/// - 後: 一つ多い数 (あふれは飽和) @kani(buffered_paint_counts) @test(sake::guests bufpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (あふれは飽和)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn entered(inits: u32) -> u32 {
    inits.saturating_add(1)
}

/// BufferedPaintUnInit の後の、残る呼び出しの数。
///
/// # 契約
/// - 拒む: 残っていなければ `None`
/// - 後: 一つ少ない数 @kani(buffered_paint_counts) @test(sake::guests bufpaint::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (残りが無ければ拒む)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub(super) const fn left(inits: u32) -> Option<u32> {
    inits.checked_sub(1)
}

/// BP_BUFFERFORMAT。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// BPBF_COMPATIBLEBITMAP。
    Compatible,
    /// BPBF_DIB (下の行から)。
    Dib,
    /// BPBF_TOPDOWNDIB (上の行から)。
    TopDown,
    /// BPBF_TOPDOWNMONODIB (上の行から、白黒)。
    TopDownMono,
}

impl Form {
    /// 画素のビット数。
    ///
    /// # 契約
    /// - 後: 白黒なら 1 ビット、他は 32 ビット @test(sake::guests bufpaint::the_default_host_matches_windows)
    pub(super) const fn depth(self) -> Depth {
        match self {
            Form::Compatible | Form::Dib | Form::TopDown => Depth::Rgb32,
            Form::TopDownMono => Depth::Indexed1,
        }
    }

    /// GetBufferedPaintBits が画素の番地を教えるか。
    ///
    /// # 契約
    /// - 後: BPBF_COMPATIBLEBITMAP だけが教えない @test(sake::guests bufpaint::the_default_host_matches_windows)
    pub(super) const fn lends_bits(self) -> bool {
        match self {
            Form::Compatible => false,
            Form::Dib | Form::TopDown | Form::TopDownMono => true,
        }
    }

    /// 上の行から並ぶか。
    ///
    /// # 契約
    /// - 後: BPBF_TOPDOWNDIB と BPBF_TOPDOWNMONODIB だけが上から @test(sake::guests bufpaint::the_default_host_matches_windows)
    const fn top_down(self) -> bool {
        match self {
            Form::Compatible | Form::Dib => false,
            Form::TopDown | Form::TopDownMono => true,
        }
    }
}

/// 番号 `format` の形。
///
/// # 契約
/// - 拒む: 0 から 3 でなければ `None` @kani(buffered_paint_form_and_size)
/// - 後: BP_BUFFERFORMAT の形
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> Option<Form>)]
pub(super) const fn form(format: u32) -> Option<Form> {
    match format {
        0 => Some(Form::Compatible),
        1 => Some(Form::Dib),
        2 => Some(Form::TopDown),
        3 => Some(Form::TopDownMono),
        _ => None,
    }
}

/// 四角 `area` のバッファの DIB の幅と高さ (上の行から並ぶなら高さは負)。
///
/// # 契約
/// - 拒む: 空の四角か、大きさが 32 ビットの符号付きに収まらなければ `None` @kani(buffered_paint_form_and_size)
/// - 後: 幅 (白黒なら 32 の倍数へ切り上げる) と高さ @kani(buffered_paint_form_and_size)
///
/// 篩型で絞らない: 四角はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(Form, Rect<i32>) -> Option<(i32, i32)>)]
pub(super) fn dib_size(form: Form, area: Rect<i32>) -> Option<(i32, i32)> {
    if area.is_empty() {
        return None;
    }
    let width = area.right.checked_sub(area.left)?;
    let height = area.bottom.checked_sub(area.top)?;
    let width = match form {
        Form::TopDownMono => width.checked_add(31)? & !31,
        Form::Compatible | Form::Dib | Form::TopDown => width,
    };
    Some((width, if form.top_down() { height.checked_neg()? } else { height }))
}

/// 左右か上下の逆の四角か (BufferedPaintClear と BufferedPaintSetAlpha が断る)。
///
/// # 契約
/// - 後: 左が右より大きいか、上が下より大きければ真 @kani(buffered_paint_turned_is_not_flat)
///
/// 篩型で絞らない: 四角はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Rect<i32>) -> bool)]
pub(super) const fn turned(area: Rect<i32>) -> bool {
    area.left > area.right || area.top > area.bottom
}

/// 写す四角: `area` から `exclude` を除いた残り。
///
/// # 契約
/// - 後: `exclude` の外の `area` の全ての点を一度ずつ含む四角の並び @test(sake::guests bufpaint::the_default_host_matches_windows) @test(the_pieces_cover_the_rest_once)
///
/// 篩型で絞らない: 四角はどの値でも (重なりを取る)
#[flux_rs::spec(fn(Rect<i32>, Option<Rect<i32>>) -> Vec<Rect<i32>>)]
pub(super) fn pieces(area: Rect<i32>, exclude: Option<Rect<i32>>) -> Vec<Rect<i32>> {
    let Some(exclude) = exclude else {
        return vec![area];
    };
    wide(area).subtract(wide(exclude)).into_iter().filter_map(narrow).collect()
}

/// 64 ビットの座標にする。
///
/// # 契約
/// - 後: 同じ四角
///
/// 篩型で絞らない: 四角はどの値でも (広げるだけ)
#[flux_rs::spec(fn(Rect<i32>) -> Rect<i64>)]
fn wide(rect: Rect<i32>) -> Rect<i64> {
    Rect { left: i64::from(rect.left), top: i64::from(rect.top), right: i64::from(rect.right), bottom: i64::from(rect.bottom) }
}

/// 32 ビットの座標にする。
///
/// # 契約
/// - 拒む: 32 ビットに収まらない座標なら `None`
/// - 後: 同じ四角
///
/// 篩型で絞らない: 四角はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(Rect<i64>) -> Option<Rect<i32>>)]
fn narrow(rect: Rect<i64>) -> Option<Rect<i32>> {
    let side = |value: i64| i32::try_from(value).ok();
    Some(Rect { left: side(rect.left)?, top: side(rect.top)?, right: side(rect.right)?, bottom: side(rect.bottom)? })
}

/// 画素の変え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    /// 0 にする。
    Erase,
    /// 上の 8 ビットを替える。
    Alpha(u8),
}

impl Change {
    /// 形 `form` の画素を変えられるか。
    ///
    /// # 契約
    /// - 後: 上の 8 ビットは、番地を答えない装置のビットマップと白黒の画素では替えられない @test(sake::guests bufpaint::the_default_host_matches_windows) @test(sake::guests bufwindow::the_default_host_matches_windows)
    pub(super) const fn fits(self, form: Form) -> bool {
        match (self, form) {
            (Change::Alpha(_), Form::Compatible | Form::TopDownMono) => false,
            (Change::Erase, Form::Compatible | Form::Dib | Form::TopDown | Form::TopDownMono) | (Change::Alpha(_), Form::Dib | Form::TopDown) => true,
        }
    }

    /// 画素 `raw` を変えた値。
    ///
    /// # 契約
    /// - 後: 0 にするか、下の 24 ビットを残して上の 8 ビットを替える @kani(buffered_paint_change_keeps_the_colour)
    ///
    /// 篩型で絞らない: 画素はどの値でも (ビットを替えるだけ)
    #[flux_rs::spec(fn(Self, u32) -> u32)]
    pub(super) const fn raw(self, raw: u32) -> u32 {
        match self {
            Change::Erase => 0,
            Change::Alpha(alpha) => {
                let [blue, green, red, _] = raw.to_le_bytes();
                u32::from_le_bytes([blue, green, red, alpha])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pieces;
    use crate::win::geom::Rect;

    /// 小さい格子の全ての除く四角で、残りの点を一度ずつ、除く点を一度も含まない。
    #[test]
    fn the_pieces_cover_the_rest_once() {
        let area = Rect { left: 1, top: 1, right: 4, bottom: 4 };
        let sides = || (0..=5).flat_map(|from| (from + 1..=5).map(move |to| (from, to)));
        for (left, right) in sides() {
            for (top, bottom) in sides() {
                let exclude = Rect { left, top, right, bottom };
                let left = pieces(area, Some(exclude));
                for x in 0..6 {
                    for y in 0..6 {
                        let wanted = usize::from(area.contains(x, y) && !exclude.contains(x, y));
                        assert_eq!(left.iter().filter(|piece| piece.contains(x, y)).count(), wanted, "{exclude:?} ({x}, {y})");
                    }
                }
            }
        }
        assert_eq!(pieces(area, None), vec![area]);
    }
}
