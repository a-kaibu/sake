//! 矩形と枠の固定文 (SS_BLACKRECT から SS_WHITEFRAME) の塗り方。Windows 実機 (guest/ctlframe.golden) で測った。

#[cfg(test)]
mod tests;

/// SS_TYPEMASK。
const SS_TYPEMASK: u32 = 0x1F;
/// SS_BLACKRECT。
const SS_BLACKRECT: u32 = 0x04;
/// SS_GRAYRECT。
const SS_GRAYRECT: u32 = 0x05;
/// SS_WHITERECT。
const SS_WHITERECT: u32 = 0x06;
/// SS_BLACKFRAME。
const SS_BLACKFRAME: u32 = 0x07;
/// SS_GRAYFRAME。
const SS_GRAYFRAME: u32 = 0x08;
/// SS_WHITEFRAME。
const SS_WHITEFRAME: u32 = 0x09;

/// 塗る濃さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    /// 三次元の濃い影の色。
    Black,
    /// 三次元の影の色。
    Gray,
    /// ウィンドウの色。
    White,
}

/// 塗る所と濃さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Painted {
    /// 全面。
    Rect(Shade),
    /// 外の 1 画素。
    Frame(Shade),
}

/// 固定文の様式 `style` の塗り方。矩形でも枠でもない様式 (SS_ETCHEDFRAME など) は `None`。
///
/// # 契約
/// - 後: 下の 5 ビットだけで決まる @test(frames_follow_the_type_bits)
///
/// 篩型で絞らない: 様式はどの値でも (分けるだけ)
#[must_use]
pub const fn painted(style: u32) -> Option<Painted> {
    match style & SS_TYPEMASK {
        SS_BLACKRECT => Some(Painted::Rect(Shade::Black)),
        SS_GRAYRECT => Some(Painted::Rect(Shade::Gray)),
        SS_WHITERECT => Some(Painted::Rect(Shade::White)),
        SS_BLACKFRAME => Some(Painted::Frame(Shade::Black)),
        SS_GRAYFRAME => Some(Painted::Frame(Shade::Gray)),
        SS_WHITEFRAME => Some(Painted::Frame(Shade::White)),
        _ => None,
    }
}
