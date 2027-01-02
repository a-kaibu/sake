//! CPU で読むビットマップ (CPU_READ | CANNOT_DRAW) の Map と Unmap。画素は呼んだプログラムのメモリの区画に写して見せる。
//!
//! 一行のバイト数は幅の 4 倍 (guest/d2dmap.golden)。

use sake_geom::Point;
use sake_save::Save;
use sake_vector::form::Format;
use sake_winapi::args::{ComObject, EnumNumber};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Held;
use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::drawing::{given, refused};
use crate::surfaces::{Replied, Wanting};

/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// D2DERR_WRONG_STATE。
const WRONG_STATE: u32 = sake_vector::scene::WRONG_STATE;
/// D2D1_MAP_OPTIONS_READ。CPU で読むビットマップの Map が受けるのはこの値だけ。
const READ: u32 = 1;

/// ビットマップの Map の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapping {
    /// CPU で読むビットマップでない。
    Unmappable,
    /// CPU で読むビットマップで、Map していない。
    Readable,
    /// Map していて、画素はこの番地の区画にある。
    Mapped(u32),
}

/// 途中の Map か Unmap。
#[derive(Clone, Copy, Debug, Save)]
pub enum Underway {
    /// 区画を受け取って、画素と `rect` を書く。
    Filling {
        /// ビットマップ。
        this: u32,
        /// D2D1_MAPPED_RECT の番地。
        rect: u32,
    },
    /// 区画を返して S_OK。
    Freeing,
}

type Mapped = Result<Step<Wanting, Underway>, Halt>;

const fn answered(value: u32) -> Mapped {
    Ok(Step::Done(Answer::new(value)))
}

/// 一画素のバイト数。
fn each(format: Format) -> Result<u32, Halt> {
    u32::try_from(format.bytes()).map_err(|_| refused(D2d1Case::HugeImage))
}

/// ビットマップ `this` の画素を区画 `block` に写し、`rect` に一行のバイト数と区画の番地を書く。
fn fill(held: &mut Held<'_>, (this, rect): (u32, u32), block: u32) -> Mapped {
    if block == 0 {
        return answered(E_OUTOFMEMORY);
    }
    let image = held.bitmaps.image(this)?;
    let [width, height] = image.pixels();
    let pitch = width.saturating_mul(each(image.format())?);
    for y in 0..height {
        let row = image.row(Point { x: 0, y }, width).ok_or_else(|| refused(D2d1Case::HugeImage))?;
        held.guest.write(Va::new(block.wrapping_add(y.wrapping_mul(pitch))), row)?;
    }
    held.guest.write_words(Va::new(rect), &[pitch, block])?;
    held.bitmaps.set_mapped(this, Some(block));
    answered(0)
}

/// ID2D1Bitmap1::Map。
pub struct Map;

impl Operation for Map {
    type Args = (ComObject, EnumNumber, Va);
    type State<'a> = Held<'a>;
    type Ask = Wanting;
    type Next = Underway;

    /// # 契約
    /// - 拒む: ビットマップでないか、NULL の出力先
    /// - 後: CPU で読むビットマップでないか READ でない指定は E_INVALIDARG、Map 中は D2DERR_WRONG_STATE で何も書かない。他は区画を頼む @test(sake_d2d1_core::bitmaps::tests::a_readable_bitmap_is_mapped_once) @test(sake::guests d2dmap::the_default_host_matches_windows)
    fn start(held: Held<'_>, (this, options, rect): Self::Args) -> Mapped {
        let mapping = held.bitmaps.mapping(this.0)?;
        if mapping == Mapping::Unmappable || options.0 != READ {
            return answered(E_INVALIDARG);
        }
        if mapping != Mapping::Readable {
            return answered(WRONG_STATE);
        }
        given(&[rect])?;
        let shape = held.bitmaps.shape(this.0)?;
        let [width, height] = shape.pixels;
        let bytes = width.saturating_mul(each(shape.format)?).saturating_mul(height);
        Ok(Step::Ask(Wanting::Allocate(bytes), Underway::Filling { this: this.0, rect: rect.get() }))
    }

    /// # 契約
    /// - 後: 区画に画素を写して S_OK。区画が無ければ E_OUTOFMEMORY @test(sake_d2d1_core::bitmaps::tests::a_readable_bitmap_is_mapped_once)
    fn resume(mut held: Held<'_>, underway: Underway, replied: Replied) -> Mapped {
        match (underway, replied) {
            (Underway::Filling { this, rect }, Replied::Word(block)) => fill(&mut held, (this, rect), block),
            _ => Err(refused(D2d1Case::NotObject)),
        }
    }
}

/// ID2D1Bitmap1::Unmap。
pub struct Unmap;

impl Operation for Unmap {
    type Args = (ComObject,);
    type State<'a> = Held<'a>;
    type Ask = Wanting;
    type Next = Underway;

    /// # 契約
    /// - 拒む: ビットマップでない
    /// - 後: Map 中でなければ D2DERR_WRONG_STATE。Map 中なら区画を返すことを頼む @test(sake_d2d1_core::bitmaps::tests::a_readable_bitmap_is_mapped_once) @test(sake::guests d2dmap::the_default_host_matches_windows)
    fn start(held: Held<'_>, (this,): Self::Args) -> Mapped {
        let Mapping::Mapped(block) = held.bitmaps.mapping(this.0)? else { return answered(WRONG_STATE) };
        held.bitmaps.set_mapped(this.0, None);
        Ok(Step::Ask(Wanting::Free(block), Underway::Freeing))
    }

    /// # 契約
    /// - 後: S_OK @test(sake_d2d1_core::bitmaps::tests::a_readable_bitmap_is_mapped_once)
    fn resume(_: Held<'_>, _: Underway, _: Replied) -> Mapped {
        answered(0)
    }
}
