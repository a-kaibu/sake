//! デバイス・問い合わせ・DXGI の証明。
use super::*;

/// 受ける旗は実機の受けた五つの組だけで、拒む旗は一つだけ立っている。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn d3d11_creation_flags() {
    let flags: u32 = kani::any();
    match accepted(flags) {
        Some(Accepted::Made) => assert_eq!(flags & !0x1A9, 0),
        Some(Accepted::Missing | Accepted::Unsupported | Accepted::Bad) => assert!(flags.is_power_of_two()),
        None => assert!(flags & !0x1A9 != 0),
    }
}

/// 段の番号は、上の桁 9 から 11 と、下の桁の実在する組。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn d3d11_feature_levels() {
    let level: u32 = kani::any();
    let (major, minor) = (level >> 12, (level >> 8) & 0xF);
    let named = match major {
        9 => minor >= 1 && minor <= 3,
        10 | 11 => minor <= 1,
        _ => false,
    };
    assert_eq!(known_level(level), named && level & 0xFF == 0);
}

/// 答えは、大きさが答えの語の数に合うときだけある (OPTIONS2 は一語長くてもよい)。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn d3d11_feature_sizes() {
    let (feature, size): (u32, u32) = kani::any();
    if let Some((words, longer)) = answer(Question { feature, size }) {
        assert!(feature < 21 && !words.is_empty());
        assert_eq!(size, (words.len() as u32 + u32::from(longer)) * 4);
        assert!(!longer || feature == 14);
    }
}

/// 問い合わせの大きさは、あれば GetData の 4 の倍数の大きさ。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn d3d11_query_sizes() {
    let kind: u32 = kani::any();
    match size(kind) {
        Some(size) => assert!(kind < 16 && size % 4 == 0 && size >= 4 && size <= 88),
        None => assert!(kind >= 16),
    }
}

/// 受けた範囲は、寸法が負でなく、深さが 0 から 1 の昇順。
#[kani::proof]
#[kani::unwind(7)]
pub(super) fn d3d11_viewports() {
    let words: [u32; 6] = kani::any();
    let [left, top, width, height, near, far] = words.map(f32::from_bits);
    match viewport(words) {
        Some(true) => assert!(width >= 0.0 && height >= 0.0 && near >= 0.0 && near <= far && far <= 1.0 && left.is_finite() && top.is_finite()),
        Some(false) => assert!(!(width >= 0.0 && height >= 0.0 && near >= 0.0 && near <= far && far <= 1.0 && left.is_finite() && top.is_finite())),
        None => assert!(left.abs() > 32_769.0 || top.abs() > 32_769.0 || width.abs() > 32_769.0 || height.abs() > 32_769.0),
    }
}

/// 受けた矩形の幅と高さは負でない。
#[kani::proof]
#[kani::unwind(5)]
pub(super) fn d3d11_scissors() {
    let [left, top, right, bottom]: [i32; 4] = kani::any();
    let words = [left, top, right, bottom].map(i32::cast_unsigned);
    let (width, height) = (i64::from(right) - i64::from(left), i64::from(bottom) - i64::from(top));
    assert_eq!(scissor(words), width >= 0 && height >= 0);
}

/// 受けた範囲は 16 個の組に揃い、シェーダの読める数を超えない。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn d3d11_constant_ranges() {
    let [first, count]: [u32; 2] = kani::any();
    let aligned = first & 0xF == 0 && count & 0xF == 0;
    assert_eq!(fits([first, count]), aligned && u64::from(count) * 16 <= 0x1_0000);
}

/// どの形も IUnknown に答え、主な面は照会できる。DXGI の形の IUnknown は主な面で、他は別の面。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn dxgi_every_object_is_an_unknown() {
    let shape: Shape = kani::any();
    let dxgi = matches!(shape, Shape::Factory | Shape::Factory1 | Shape::Adapter | Shape::Output | Shape::SwapChain);
    assert_eq!(shape.answer(Iid::Unknown), Some(if dxgi { Face::Main } else { Face::Unknown }));
    // 装置の子は、どれも主な面で ID3D11DeviceChild に答える。
    assert_eq!(shape.answer(Iid::DeviceChild) == Some(Face::Main), !dxgi && !matches!(shape, Shape::Device { .. }));
    // 別の IUnknown の面に答えるのは IUnknown だけ。
    let iid: Iid = kani::any();
    assert!(shape.answer(iid) != Some(Face::Unknown) || iid == Iid::Unknown);
}

/// 残る数は一つ減り、内の参照があるうちは消えない。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn dxgi_released_references() {
    let (refs, holds): (u32, u32) = kani::any();
    match lower(Counts { refs, holds }) {
        Lowered::Left(left) => assert!(left != 0 && refs - left == 1),
        Lowered::Hidden => assert!(refs <= 1 && holds != 0),
        Lowered::Gone => assert!(refs <= 1 && holds == 0),
    }
}

/// 写すのは、置き場があって足りるときだけ。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn dxgi_private_data_fits() {
    let (stored, room): (Option<usize>, Option<usize>) = kani::any();
    match (fetch(stored, room), stored, room) {
        (Fetch::Copy, Some(stored), Some(room)) => assert!(stored <= room),
        (Fetch::Short, Some(stored), Some(room)) => assert!(stored > room),
        (Fetch::Size, Some(_), None) | (Fetch::Missing, None, _) => {}
        _ => unreachable!(),
    }
}

/// 測った形と旗だけに答え、立体の旗は形に依らず断る。任意の形と旗。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn dxgi_mode_listing() {
    let (format, flags): (u32, u32) = kani::any();
    let full = matches!(format, 10 | 24 | 28 | 29 | 87 | 91);
    match listing(Listed { format, flags }) {
        Ok(Listing::Invalid) => assert!(flags == 4),
        Ok(Listing::Full) => assert!(flags != 4 && flags <= 8 && full),
        Ok(Listing::Empty) => assert!(flags != 4 && flags <= 8 && !full),
        Err(Unmeasured::Flags) => assert!(flags > 4 && flags != 8),
        Err(Unmeasured::Format) => assert!((flags < 4 || flags == 8) && !full),
    }
}
