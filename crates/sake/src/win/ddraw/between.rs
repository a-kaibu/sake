//! 二つの面の間の転送と塗りを、誰がどうするか。面の置き場所と形式だけで決まり、画素は読まない。
//!
//! 実機 (guest/ddblocks.golden・guest/ddcross.golden・guest/ddscale.golden): システムメモリどうしは CPU が、ビデオメモリどうしは表示装置が写す。
//! CPU は形式を変えず、表示装置は変える。二つの置き場所の間は、同じ形式なら CPU、違えば表示装置への転送路 (同じ大きさだけ) が写す。

use super::api::{E_NOTIMPL, E_OUTOFMEMORY};
use super::blit::Means;
use super::plane::{Cell, Format};
use super::desc::PixelFormat;
use super::surface::E_FAIL;
use super::tint::Tint;
use super::{DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY, Surface};
use crate::win::cases::DdrawCase;

const DDPF_RGB: u32 = 0x40;
const DDPF_ZBUFFER: u32 = 0x400;
/// 1・2・4 ビットの色表の番号。
const DDPF_SMALL_PALETTES: u32 = 0x1808;

/// 画素の、転送から見た種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cloth {
    /// RGB と、8 ビットの色表の番号。
    Color,
    /// 深度。
    Depth,
    /// CPU が写さない形式 (4 ビット以下・α だけ・明るさ・傾き)。
    Loose,
    /// 横 2 画素ずつの YUV。
    Pair,
    /// 色の面が別にある YUV。
    Planar,
    /// 4×4 画素ずつの DXT。
    Block,
}

/// 転送の片側の面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Side {
    described: PixelFormat,
    pub(super) format: Format,
    video: bool,
    texture: bool,
}

impl Side {
    /// 面 `surface` の、転送から見たところ。
    ///
    /// # 契約
    /// - 後: 面の記述の形式・画素の形式と、ビデオメモリにあるか・テクスチャか
    ///
    /// 篩型で絞らない: 状態を写すだけ
    #[flux_rs::spec(fn(&Surface) -> Side)]
    pub(super) const fn of(surface: &Surface) -> Side {
        Side { described: surface.described, format: surface.format(), video: surface.is(DDSCAPS_VIDEOMEMORY), texture: surface.is(DDSCAPS_TEXTURE) }
    }

    /// 表示装置が画素を読む形式か。置き場所をまたぐ転送は、そうでない形式の画素を写さない。
    ///
    /// # 契約
    /// - 後: 名のある RGB と 8 ビットの色表と、[`SAMPLED`] の形式なら真 @test(sake::guests ddacross::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 形式はどれでも (照らすだけ)
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn sampled(&self) -> bool {
        match self.format {
            Format::Rgb32 | Format::Argb32 | Format::Rgb555 | Format::Rgb565 | Format::Argb1555 | Format::Argb4444 | Format::Indexed8 => true,
            Format::Rgb24 | Format::Raw(Cell::Pair | Cell::Planar | Cell::Block8 | Cell::Block16) => false,
            Format::Raw(Cell::Bits1 | Cell::Bits2 | Cell::Bits4 | Cell::Bits8 | Cell::Bits16 | Cell::Bits24 | Cell::Bits32) => {
                let PixelFormat { flags, bits, masks, .. } = self.described;
                SAMPLED.contains(&(flags, bits, masks))
            }
        }
    }

    /// 画素の種類。
    ///
    /// # 契約
    /// - 後: まとまりの形か、記述の旗で決まる種類 @test(sake::guests ddblocks::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self) -> Cloth)]
    const fn cloth(&self) -> Cloth {
        let flags = self.described.flags;
        match self.format {
            Format::Raw(Cell::Pair) => Cloth::Pair,
            Format::Raw(Cell::Planar) => Cloth::Planar,
            Format::Raw(Cell::Block8 | Cell::Block16) => Cloth::Block,
            Format::Rgb32 | Format::Argb32 | Format::Rgb24 | Format::Rgb555 | Format::Rgb565 | Format::Argb1555 | Format::Argb4444 | Format::Indexed8 => Cloth::Color,
            Format::Raw(Cell::Bits1 | Cell::Bits2 | Cell::Bits4 | Cell::Bits8 | Cell::Bits16 | Cell::Bits24 | Cell::Bits32) => {
                if flags & DDPF_ZBUFFER != 0 {
                    Cloth::Depth
                } else if flags & DDPF_RGB != 0 && flags & DDPF_SMALL_PALETTES == 0 {
                    Cloth::Color
                } else {
                    Cloth::Loose
                }
            }
        }
    }
}

/// 表示装置の読む、RGB でない形式の旗・ビット数・マスク: α だけ・明るさ・明るさと α・傾き・傾きと明るさ。
const SAMPLED: [(u32, u32, [u32; 4]); 5] = [
    (0x2, 8, [0; 4]),
    (0x2_0000, 8, [0xff, 0, 0, 0]),
    (0x2_0001, 16, [0xff, 0, 0, 0xff00]),
    (0x8_0000, 16, [0xff, 0xff00, 0, 0]),
    (0xc_0000, 32, [0xff, 0xff00, 0xff_0000, 0]),
];

/// 転送の矩形と効果の、写し方を分けるところ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    /// 二つの矩形の大きさが同じか。
    pub(super) level: bool,
    /// 転送元の矩形が面の全体か。
    pub(super) whole: bool,
    /// 二つの矩形の四隅が、どちらも 4 画素のまとまりの角か。
    pub(super) aligned: bool,
    /// 転送元の色のキーがあるか。
    pub(super) keyed: bool,
    /// 鏡映があるか。
    pub(super) mirrored: bool,
    /// 一つの面の中の、二つの矩形の重なる縦の拡大。
    pub(super) fold: Fold,
}

/// 一つの面の中の、二つの矩形の重なる縦の拡大か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fold {
    /// そうでない。
    Apart,
    /// 転送元の行が二つ以上で、横は同じ大きさか、二つ以上の列からの拡大。
    Over,
    /// ほかの大きさ。
    Other,
}

/// 写し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// CPU が、同じ形式の画素を一つずつ写す。
    Pixels,
    /// 画素のまとまりのバイトをそのまま写す。
    Units,
    /// 画素を変えながら写す。キーは表示装置の照らし方で、鏡映はしない。
    Device {
        /// 拡大と縮小の写像。
        means: Means,
        /// 形式の変換。無ければビットをそのまま写す。
        tint: Option<Tint>,
    },
    /// 主面のウィンドウへ、画素の真ん中で拡大と縮小をしながら写す。
    Window {
        /// 形式の変換。
        tint: Option<Tint>,
        /// 鏡映が効くか。
        mirrors: bool,
    },
    /// 成功するが、何も書かない。
    Nothing,
}

/// 写さない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// 実機の返すエラー。
    Answer(u32),
    /// 実機の答えを測れない使い方。
    Unmeasured(DdrawCase),
}

/// 面 `from` から面 `onto` への転送の写し方。
///
/// # 契約
/// - 拒む: 実機の返すエラーか、測れない使い方 @test(sake::guests ddblocks::the_default_host_matches_windows) @test(sake::guests ddcross::the_default_host_matches_windows)
/// - 後: 写し方。[`Way::Pixels`] と、変換の無い [`Way::Device`] は、一画素のバイト数の同じ面の間だけ @kani(ddraw_ways_keep_the_pixel_size)
///
/// 篩型で絞らない: 形式はどれでも (照らすだけ)
#[flux_rs::spec(fn(&Side, &Side, Shape) -> Result<Way, Refusal>)]
pub(super) fn way(onto: &Side, from: &Side, shape: Shape) -> Result<Way, Refusal> {
    let same = onto.format == from.format && onto.described.same(&from.described);
    match (onto.video, from.video) {
        (false, false) => processor(onto, from, shape, same),
        (true, true) => device(onto, from, shape, same),
        (true, false) | (false, true) => crossing(onto, from, shape, same),
    }
}

/// 主面の、クリッパのウィンドウへの転送。どの置き場所の面も表示の合成へ渡り、鏡映は、画面と同じ形式のシステムメモリの面からだけ効く。
///
/// 実機: 色表の番号の面からは、色表を付けても何も写らない。A4R4G4B4 は、下のバイトを赤、上のバイトを緑として写る。
///
/// # 契約
/// - 拒む: キー付きの転送は E_OUTOFMEMORY。画面と形式の違うシステムメモリの面の鏡映は E_NOTIMPL。A4R4G4B4 か番号の面からのキー付きの転送と、R8G8B8 と、RGB でない形式は測れない使い方 @test(sake::guests ddprimary::the_default_host_matches_windows)
/// - 後: 写し方 @test(sake::guests ddprimary::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形式はどれでも (照らすだけ)
#[flux_rs::spec(fn(&Side, Shape) -> Result<Way, Refusal>)]
pub(super) const fn window(from: &Side, shape: Shape) -> Result<Way, Refusal> {
    let tint = match from.format {
        Format::Rgb32 => None,
        Format::Argb32 | Format::Rgb555 | Format::Rgb565 | Format::Argb1555 => Tint::new(from.format, Format::Rgb32),
        Format::Argb4444 | Format::Indexed8 if shape.keyed => return Err(Refusal::Unmeasured(DdrawCase::DeviceTransfer)),
        Format::Argb4444 => Some(Tint::HALVES),
        Format::Indexed8 => None,
        Format::Rgb24 | Format::Raw(_) => return Err(Refusal::Unmeasured(DdrawCase::DeviceTransfer)),
    };
    if shape.keyed {
        return Err(Refusal::Answer(E_OUTOFMEMORY));
    }
    let mirrors = !from.video && matches!(from.format, Format::Rgb32);
    if shape.mirrored && !from.video && !mirrors {
        return Err(Refusal::Answer(E_NOTIMPL));
    }
    if matches!(from.format, Format::Indexed8) { Ok(Way::Nothing) } else { Ok(Way::Window { tint, mirrors }) }
}

/// システムメモリどうしの転送。
///
/// # 契約
/// - 拒む: 形式が違うか、CPU の写さない形式なら E_NOTIMPL。YUV は転送元の全体を同じ大きさに写すときだけ受ける。DXT を圧縮し直す転送は測れない使い方 @test(sake::guests ddblocks::the_default_host_matches_windows)
/// - 後: 写し方
///
/// 篩型で絞らない: 形式はどれでも (照らすだけ)
#[flux_rs::spec(fn(&Side, &Side, Shape, bool) -> Result<Way, Refusal>)]
const fn processor(onto: &Side, from: &Side, shape: Shape, same: bool) -> Result<Way, Refusal> {
    match (onto.cloth(), from.cloth()) {
        (Cloth::Block, _) | (_, Cloth::Block) => {
            if same && shape.level && shape.aligned && !shape.keyed && !shape.mirrored {
                Ok(Way::Units)
            } else {
                Err(Refusal::Unmeasured(DdrawCase::BlockFormatTransfer))
            }
        }
        (Cloth::Color, Cloth::Color) | (Cloth::Depth, Cloth::Depth) if same => Ok(Way::Pixels),
        (Cloth::Pair, Cloth::Pair) if same && shape.level && shape.whole && !shape.keyed && !shape.mirrored => Ok(Way::Units),
        (Cloth::Color | Cloth::Depth | Cloth::Loose | Cloth::Pair | Cloth::Planar, Cloth::Color | Cloth::Depth | Cloth::Loose | Cloth::Pair | Cloth::Planar) => {
            Err(Refusal::Answer(E_NOTIMPL))
        }
    }
}

/// ビデオメモリどうしの転送。
///
/// 実機: 鏡映は効かない。色表の番号は灰色として読む。A4R4G4B4 と 16 ビットの面の間は、同じ大きさならビットのまま写る。
///
/// # 契約
/// - 拒む: 番号の面への変換と、A4R4G4B4 への変換は E_FAIL。A4R4G4B4 か番号の面からのキー付きの転送と、一つの面の中の重なる縦の拡大のうち、キー付きか、横を縮めるか、1 画素からの拡大のものと、深度の面と色の面の間と、YUV などの形式は測れない使い方 @test(sake::guests ddcross::the_default_host_matches_windows)
/// - 後: 表示装置の写し方
///
/// 篩型で絞らない: 形式はどれでも (照らすだけ)
#[flux_rs::spec(fn(&Side, &Side, Shape, bool) -> Result<Way, Refusal>)]
fn device(onto: &Side, from: &Side, shape: Shape, same: bool) -> Result<Way, Refusal> {
    const FAILED: Result<Way, Refusal> = Err(Refusal::Answer(E_FAIL));
    let means = match shape.fold {
        Fold::Apart => Means::Device,
        Fold::Over if !shape.keyed => Means::DeviceOver,
        Fold::Over | Fold::Other => return Err(Refusal::Unmeasured(DdrawCase::DeviceGrowOverItself)),
    };
    let raw = Ok(Way::Device { means, tint: None });
    if (onto.cloth(), from.cloth()) == (Cloth::Depth, Cloth::Depth) && same && !shape.keyed {
        return raw;
    }
    // 実機: この二つの形式をキー付きで読むと、表示装置の描画が障害で止まる。
    if shape.keyed && matches!(from.format, Format::Argb4444 | Format::Indexed8) {
        return Err(Refusal::Unmeasured(DdrawCase::DeviceTransfer));
    }
    match (from.format, onto.format) {
        (Format::Argb4444, Format::Argb4444) | (Format::Indexed8, Format::Indexed8) => raw,
        (Format::Rgb555 | Format::Rgb565 | Format::Argb1555, Format::Argb4444) if shape.level && !shape.keyed => raw,
        (Format::Argb4444, Format::Argb1555) => Ok(Way::Device { means: Means::DeviceAlpha, tint: None }),
        (Format::Rgb32 | Format::Argb32 | Format::Rgb555 | Format::Rgb565 | Format::Argb1555 | Format::Argb4444, Format::Indexed8)
        | (Format::Rgb32 | Format::Argb32 | Format::Rgb555 | Format::Rgb565 | Format::Argb1555 | Format::Indexed8, Format::Argb4444) => FAILED,
        (Format::Rgb24 | Format::Raw(_), _) | (_, Format::Rgb24 | Format::Raw(_)) => Err(Refusal::Unmeasured(DdrawCase::DeviceTransfer)),
        (
            Format::Rgb32 | Format::Argb32 | Format::Rgb555 | Format::Rgb565 | Format::Argb1555 | Format::Argb4444 | Format::Indexed8,
            Format::Rgb32 | Format::Argb32 | Format::Rgb555 | Format::Rgb565 | Format::Argb1555,
        ) => {
            let means = if from.format == Format::Argb4444 { Means::DeviceAlpha } else { means };
            Ok(Way::Device { means, tint: Tint::new(from.format, onto.format) })
        }
    }
}

/// システムメモリとビデオメモリの間の転送。
///
/// # 契約
/// - 拒む: 形式が違えば、拡大・縮小・キー・鏡映は E_NOTIMPL、同じ大きさでも、画素のバイト数が違うか表示装置の読まない形式なら E_FAIL。ただし 16 ビットの RGB のシステムメモリの面から X8R8G8B8 のビデオメモリの面へは写せる。
///   DXT と、同じ形式の YUV などは測れない使い方 @test(sake::guests ddcross::the_default_host_matches_windows) @test(sake::guests ddacross::the_default_host_matches_windows)
/// - 後: 同じ形式なら CPU の写し方。違えば、画素のビットをそのまま写すか、変えながら写す
///
/// 篩型で絞らない: 形式はどれでも (照らすだけ)
#[flux_rs::spec(fn(&Side, &Side, Shape, bool) -> Result<Way, Refusal>)]
fn crossing(onto: &Side, from: &Side, shape: Shape, same: bool) -> Result<Way, Refusal> {
    if same {
        // 実機: 表示装置への転送路は、色表の番号のテクスチャと、テクスチャでない番号の面を違う形式とみなす。拡大・縮小・キー・鏡映は CPU が写す。
        if onto.format == Format::Indexed8 && onto.texture != from.texture && shape.level && !shape.keyed && !shape.mirrored {
            return Err(Refusal::Answer(E_FAIL));
        }
        return match onto.cloth() {
            Cloth::Color | Cloth::Depth => Ok(Way::Pixels),
            Cloth::Loose | Cloth::Pair | Cloth::Planar | Cloth::Block => Err(Refusal::Unmeasured(DdrawCase::DeviceTransfer)),
        };
    }
    if onto.cloth() == Cloth::Block || from.cloth() == Cloth::Block {
        return Err(Refusal::Unmeasured(DdrawCase::DeviceTransfer));
    }
    if !shape.level || shape.keyed || shape.mirrored {
        return Err(Refusal::Answer(E_NOTIMPL));
    }
    if onto.sampled() && from.sampled() && onto.format.bytes() == from.format.bytes() {
        return Ok(Way::Device { means: Means::Device, tint: None });
    }
    if onto.video && matches!((from.format, onto.format), (Format::Rgb555 | Format::Rgb565 | Format::Argb1555, Format::Rgb32)) {
        return Ok(Way::Device { means: Means::Device, tint: Tint::new(from.format, onto.format) });
    }
    Err(Refusal::Answer(E_FAIL))
}

/// 面 `side` を値 `raw` で塗ると、画素に書かれる値。
///
/// 実機: 表示装置は、ビデオメモリの X8R8G8B8 の使わない 8 ビットに 0 を書く。CPU は値のまま書く。
///
/// # 契約
/// - 拒む: システムメモリの、色でも深度でもない面は E_NOTIMPL。ビデオメモリのそれと、X1R5G5B5 の使わないビットの立つ値は測れない使い方 @test(sake::guests ddblocks::the_default_host_matches_windows)
/// - 後: 書く値 @test(sake::guests ddblocks::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形式と値はどれでも (照らすだけ)
#[flux_rs::spec(fn(&Side, u32) -> Result<u32, Refusal>)]
pub(super) const fn painted(side: &Side, raw: u32) -> Result<u32, Refusal> {
    match (side.cloth(), side.video) {
        (Cloth::Color, true) => match side.format {
            Format::Rgb32 => Ok(raw & 0x00ff_ffff),
            Format::Rgb555 if raw & 0x8000 != 0 => Err(Refusal::Unmeasured(DdrawCase::DeviceTransfer)),
            Format::Rgb555 | Format::Rgb24 | Format::Argb32 | Format::Rgb565 | Format::Argb1555 | Format::Argb4444 | Format::Indexed8 | Format::Raw(_) => Ok(raw),
        },
        (Cloth::Color, false) | (Cloth::Depth, _) => Ok(raw),
        (Cloth::Loose | Cloth::Pair | Cloth::Planar | Cloth::Block, false) => Err(Refusal::Answer(E_NOTIMPL)),
        (Cloth::Loose | Cloth::Pair | Cloth::Planar | Cloth::Block, true) => Err(Refusal::Unmeasured(DdrawCase::DeviceTransfer)),
    }
}

#[cfg(kani)]
impl Side {
    /// 任意の置き場所の、色の形式と、深度・明るさ・YUV・DXT の面。
    ///
    /// # 契約
    /// - 後: [`Format::COLORS`] の全てと、色でない種類ごとの一つの、どれもありうる
    pub(super) fn any() -> Side {
        let which: usize = kani::any();
        let plain = PixelFormat { size: 32, flags: DDPF_RGB, four_cc: 0, bits: 0, masks: [0; 4] };
        let (flags, format) = match which {
            0 => (DDPF_ZBUFFER, Format::Raw(Cell::Bits16)),
            1 => (0x2, Format::Raw(Cell::Bits8)),
            2 => (0x4, Format::Raw(Cell::Pair)),
            3 => (0x4, Format::Raw(Cell::Planar)),
            4 => (0x4, Format::Raw(Cell::Block8)),
            _ => {
                kani::assume(which - 5 < Format::COLORS.len());
                (DDPF_RGB, Format::COLORS[which - 5])
            }
        };
        Side { described: PixelFormat { flags, bits: if which == 1 { 8 } else { 0 }, ..plain }, format, video: kani::any(), texture: kani::any() }
    }
}
