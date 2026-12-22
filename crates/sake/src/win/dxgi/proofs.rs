//! DXGI のオブジェクトの面・参照と、画面へ出す鎖の説明の検査。呼び出しとメモリの転送は除く (docs/proofs.tsv の範囲)。

use super::iid::Iid;
use super::modes::{Listing, listing};
use super::object::{Face, Lowered, Shape, lower};
use super::private::{Fetch, fetch};
use super::swap::show::shown;
use super::swap::{Flaw, Order, check, order};
use crate::win::cases::DxgiCase;

/// どの形も IUnknown に答え、主な面は照会できる。DXGI の形の IUnknown は主な面で、他は別の面。
#[kani::proof]
#[kani::unwind(1)]
fn dxgi_every_object_is_an_unknown() {
    let shape: Shape = kani::any();
    let dxgi = matches!(shape, Shape::Factory | Shape::Factory1 | Shape::Adapter | Shape::Output | Shape::SwapChain);
    assert_eq!(shape.answer(Iid::Unknown), Some(if dxgi { Face::Main } else { Face::Unknown }));
    // 装置の子は、どれも主な面で ID3D11DeviceChild に答える。
    assert_eq!(shape.answer(Iid::DeviceChild) == Some(Face::Main), !dxgi && shape != Shape::Device);
    // 別の IUnknown の面に答えるのは IUnknown だけ。
    let iid: Iid = kani::any();
    assert!(shape.answer(iid) != Some(Face::Unknown) || iid == Iid::Unknown);
}

/// 残る数は一つ減り、内の参照があるうちは消えない。
#[kani::proof]
#[kani::unwind(1)]
fn dxgi_released_references() {
    let (refs, holds): (u32, u32) = kani::any();
    match lower(refs, holds) {
        Lowered::Left(left) => assert!(left != 0 && refs - left == 1),
        Lowered::Hidden => assert!(refs <= 1 && holds != 0),
        Lowered::Gone => assert!(refs <= 1 && holds == 0),
    }
}

/// 写すのは、置き場があって足りるときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn dxgi_private_data_fits() {
    let (stored, room): (Option<usize>, Option<usize>) = kani::any();
    match (fetch(stored, room), stored, room) {
        (Fetch::Copy, Some(stored), Some(room)) => assert!(stored <= room),
        (Fetch::Short, Some(stored), Some(room)) => assert!(stored > room),
        (Fetch::Size, Some(_), None) | (Fetch::Missing, None, _) => {}
        _ => unreachable!(),
    }
}

/// 画面へ出せる 8 ビットずつの四つの形だけが並びを持つ。
#[kani::proof]
#[kani::unwind(1)]
fn dxgi_chain_formats() {
    let format: u32 = kani::any();
    match order(format) {
        Ok(Order::Rgba) => assert!(format == 28 || format == 29),
        Ok(Order::Bgra) => assert!(format == 87 || format == 91),
        Err(Flaw::Early(_)) => unreachable!(),
        Err(Flaw::Late(_) | Flaw::Unmeasured(_)) => assert!(!matches!(format, 28 | 29 | 87 | 91)),
    }
}

/// 通る説明は、大きさのある標本 1 つの裏の面で、面の数は 1 から 16。
#[kani::proof]
#[kani::unwind(1)]
fn dxgi_chain_descriptions() {
    let desc: [u32; 12] = kani::any();
    let [width, height, format, stereo, samples, quality, usage, buffers, scaling, effect, alpha, flags] = desc;
    if check(desc).is_ok() {
        assert!(width != 0 && height != 0 && samples == 1 && (1..=16).contains(&buffers) && order(format).is_ok());
        assert!(stereo == 0 && quality == 0 && usage == 0x30 && scaling == 0 && effect == 0 && alpha == 0 && matches!(flags, 0 | 2));
    }
}

/// 二つの並びは赤と青だけが入れ替わり、透けは落ちる。
#[kani::proof]
#[kani::unwind(5)]
fn dxgi_window_pixels() {
    let [red, green, blue, clear]: [u8; 4] = kani::any();
    let window = [blue, green, red, 0];
    assert_eq!(shown(Order::Rgba, [red, green, blue, clear]), window);
    assert_eq!(shown(Order::Bgra, [blue, green, red, clear]), window);
}

/// 測った形と旗だけに答え、立体の旗は形に依らず断る。任意の形と旗。
#[kani::proof]
#[kani::unwind(1)]
fn dxgi_mode_listing() {
    let (format, flags): (u32, u32) = kani::any();
    let full = matches!(format, 10 | 24 | 28 | 29 | 87 | 91);
    match listing(format, flags) {
        Ok(Listing::Invalid) => assert!(flags == 4),
        Ok(Listing::Full) => assert!(flags != 4 && flags <= 8 && full),
        Ok(Listing::Empty) => assert!(flags != 4 && flags <= 8 && !full),
        Err(DxgiCase::ModeFlags) => assert!(flags > 4 && flags != 8),
        Err(DxgiCase::ModeFormat) => assert!((flags < 4 || flags == 8) && !full),
        Err(_) => unreachable!(),
    }
}
