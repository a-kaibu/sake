//! 装置の頼みと状態の値の計算: 振る舞いの旗、ビューポート、浮動小数点の精度、表示の形の番号。

#[cfg(test)]
mod tests;

use sake_num::host_len;

/// D3DCREATE_PUREDEVICE。
pub const PUREDEVICE: u32 = 0x10;
/// D3DCREATE_SOFTWARE_VERTEXPROCESSING。
pub const SOFTWARE: u32 = 0x20;
/// D3DCREATE_HARDWARE_VERTEXPROCESSING。
pub const HARDWARE: u32 = 0x40;
/// D3DCREATE_MIXED_VERTEXPROCESSING。
pub const MIXED: u32 = 0x80;
/// 遠い方の奥行が近い方以下のときに、近い方に足す奥行 (0.001)。
const DEPTH_STEP: f32 = 0.001;

/// 振る舞いの旗の検査の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behavior {
    /// 受ける。
    Accepted,
    /// 最後のエラーを変えずに拒む。
    Refused,
    /// 最後のエラーを 0 にして拒む。
    Impure,
}

/// 振る舞いの旗 `flags` の検査。
///
/// # 契約
/// - 後: 頂点の処理の旗 (0x20・0x40・0x80) が丁度一つで、D3DCREATE_PUREDEVICE はハードウェアの処理とだけなら受ける @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake_d3d9_core::d3d8::device::tests::one_kind_of_vertex_processing_is_chosen) @kani(d3d8_behaviors)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
#[must_use]
pub const fn behavior(flags: u32) -> Behavior {
    match (flags & (SOFTWARE | HARDWARE | MIXED), flags & PUREDEVICE) {
        (SOFTWARE | MIXED, 0) | (HARDWARE, _) => Behavior::Accepted,
        (SOFTWARE | MIXED, _) => Behavior::Impure,
        _ => Behavior::Refused,
    }
}

/// 描く先の大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Extent {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
}

/// 大きさ `size` の描く先に据えるビューポート。
///
/// # 契約
/// - 拒む: 描く先の外へ出る矩形なら `None`
/// - 後: 遠い方の奥行が近い方以下なら、近い方に 0.001 を足した奥行にした語 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_views) @test(sake_d3d9_core::d3d8::device::tests::an_accepted_viewport_stays_in_the_target)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
#[must_use]
pub fn settled_view(words: [u32; 6], Extent { width: across, height: down }: Extent) -> Option<[u32; 6]> {
    let [x, y, width, height, near, far] = words;
    let inside = x.checked_add(width)? <= across && y.checked_add(height)? <= down;
    let far = if f32::from_bits(near) >= f32::from_bits(far) { (f32::from_bits(near) + DEPTH_STEP).to_bits() } else { far };
    inside.then_some([x, y, width, height, near, far])
}

/// x87 の制御語 `control` の精度を単精度にする。
///
/// # 契約
/// - 後: 精度の 2 桁 (8 と 9) が 0 で、他は変わらない @test(sake_d3d9_core::d3d8::device::tests::only_the_precision_bits_are_cleared)
///
/// 篩型で絞らない: どの制御語でも
#[must_use]
pub const fn single_precision(control: u16) -> u16 {
    control & !0x0300
}

/// X8R8G8B8 と、その後に同じ順で並ぶ R5G6B5。
const MODE_FORMATS: [u32; 2] = [22, 23];

/// 表示の形の表 `modes` (幅・高さ・更新の速さ) の、`index` 番目の D3DDISPLAYMODE。
///
/// # 契約
/// - 拒む: 無い番号なら `None`
/// - 後: 幅・高さ・更新の速さ・形式 (X8R8G8B8 の全ての後に、同じ大きさの R5G6B5) @test(sake_d3d9_core::d3d8::device::tests::each_mode_is_listed_in_both_formats)
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
#[must_use]
pub fn mode_at(modes: &[[u32; 3]], index: u32) -> Option<[u32; 4]> {
    let index = host_len(index);
    let (format, mode) = match (modes.get(index), index.checked_sub(modes.len())) {
        (Some(mode), _) => (MODE_FORMATS[0], mode),
        (None, Some(rest)) => (MODE_FORMATS[1], modes.get(rest)?),
        (None, None) => return None,
    };
    let [width, height, rate] = *mode;
    Some([width, height, rate, format])
}
