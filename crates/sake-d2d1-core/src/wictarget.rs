//! WIC のビットマップへの描画先 (CreateWicBitmapRenderTarget) が、ビットマップの方法を呼ぶ順と、画素の写し方。
//!
//! 全て Windows 実機 (guest/d2dwictarget.golden) で測った。
//! - 作るときは AddRef、GetPixelFormat、GetSize を二回の順に呼ぶ。受けない形式と記述は GetPixelFormat の後に、一インチの点の数の誤りは GetSize の後に、Release して返す。
//! - BeginDraw は GetSize、読み書きの Lock、GetDataPointer、GetStride、ロックの AddRef の順に呼び、ロックを持ったまま描く。
//! - EndDraw はロックの画素を書き、ロックを二回 Release する。Flush は画素を書かない。

use sake_save::Save;
use sake_vector::form::{Format, IGNORED, PREMULTIPLIED};
use sake_vector::image::Image;
use sake_vector::real::Real;
use sake_geom::Point;

use crate::wic::Source;

#[cfg(test)]
mod tests;

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。
const UNSUPPORTED_FORMAT: u32 = 0x8898_2F80;
/// DXGI_FORMAT_B8G8R8A8_UNORM。
const BGRA: u32 = 87;
/// DXGI_FORMAT_R8G8B8A8_UNORM。
const RGBA: u32 = 28;
/// DXGI_FORMAT_A8_UNORM。
const COVERAGE: u32 = 65;
/// DXGI_FORMAT_R16G16B16A16_UNORM。
const DEEP: u32 = 11;
/// D2D1_ALPHA_MODE_STRAIGHT。
const STRAIGHT: u32 = 2;

/// ゲストのオブジェクトの方法の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// IUnknown::AddRef。
    AddRef(u32),
    /// IUnknown::Release。
    Release(u32),
    /// IWICBitmapSource::GetSize。
    Size(u32),
    /// IWICBitmapSource::GetPixelFormat。
    Format(u32),
    /// IWICBitmap::Lock (全体を読み書き)。
    Lock {
        /// ビットマップ。
        bitmap: u32,
        /// 幅と高さ。
        size: [u32; 2],
    },
    /// IWICBitmapLock::GetDataPointer。
    Data(u32),
    /// IWICBitmapLock::GetStride。
    Stride(u32),
}

/// 呼び出しの戻りが、続きの求める形でない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unmeasured;

/// 記述の画素の形式。作れる組かはまだ決まっていない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Asked {
    /// DXGI_FORMAT。
    pub code: u32,
    /// D2D1_ALPHA_MODE。
    pub alpha: u32,
}

/// 記述の形式と透けの扱いで、GUID `guid` の形式のビットマップに描く描画先の形式。
///
/// # 契約
/// - 拒む: 掛けない色の覆いは [`Unmeasured`]
/// - 後: 受けない形式のビットマップは WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT、合わない記述は E_INVALIDARG @test(sake_d2d1_core::wictarget::tests::only_matching_descriptions_are_taken)
pub fn format(guid: &[u8; 16], Asked { code, alpha }: Asked) -> Result<Result<Format, u32>, Unmeasured> {
    let Some(source) = Source::of(guid) else { return Ok(Err(UNSUPPORTED_FORMAT)) };
    let (own, default, taken): (u32, u32, &[u32]) = match source {
        Source::PremultipliedBgra => (BGRA, PREMULTIPLIED, &[PREMULTIPLIED]),
        Source::Bgr => (BGRA, IGNORED, &[IGNORED]),
        Source::PremultipliedRgba => (RGBA, PREMULTIPLIED, &[PREMULTIPLIED]),
        Source::Alpha => (COVERAGE, STRAIGHT, &[PREMULTIPLIED]),
        Source::DeepPremultipliedRgba => (DEEP, PREMULTIPLIED, &[PREMULTIPLIED]),
        Source::Bgra | Source::Rgba | Source::Rgb => return Ok(Err(UNSUPPORTED_FORMAT)),
    };
    if source == Source::Alpha && alpha == STRAIGHT && (code == 0 || code == own) {
        return Err(Unmeasured);
    }
    let taken = alpha == 0 || taken.contains(&alpha);
    if !taken || (code != 0 && code != own) {
        return Ok(Err(E_INVALIDARG));
    }
    Ok(Ok(Format { code: own, alpha: if alpha == 0 { default } else { alpha } }))
}

/// 作っている途中の描画先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 工場。
    pub factory: u32,
    /// WIC のビットマップ。
    pub source: u32,
    /// 出力先。
    pub out: u32,
    /// 描画先の種類 (D2D1_RENDER_TARGET_TYPE)。
    pub kind: u32,
    /// 記述の形式と透けの扱い。
    pub asked: Asked,
    /// 一インチの点の数。記述の数が誤りなら `None`。
    pub dots: Option<[Real; 2]>,
}

/// 作る途中で、戻りを待つ呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Creating {
    /// AddRef。
    Added(Job),
    /// GetPixelFormat。
    Named(Job),
    /// 一回目の GetSize。
    Sized(Job, Format),
    /// 二回目の GetSize。
    Resized(Job, Format),
    /// 受けなかったビットマップの Release。
    Dropped(Job, u32),
}

/// 作る途中の次の一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Create {
    /// 呼び出して、戻りを [`Creating`] で受ける。
    Ask(Call, Creating),
    /// 描画先を作る。
    Make(Job, Format, [Real; 2], [u32; 2]),
    /// NULL を書いてこの失敗を答える。
    Fail(Job, u32),
}

/// 大きさ・番地などの 1 語の戻り。
fn word(contents: &[Vec<u8>], at: usize) -> Result<u32, Unmeasured> {
    contents.get(at).and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).ok_or(Unmeasured)
}

/// HRESULT が失敗なら [`Unmeasured`]。
const fn succeeded(result: u32) -> Result<(), Unmeasured> {
    if result & 0x8000_0000 == 0 { Ok(()) } else { Err(Unmeasured) }
}

/// 作る途中の呼び出しの戻りを受けた次の一手。
///
/// # 契約
/// - 拒む: 失敗した GetPixelFormat と GetSize は [`Unmeasured`]
/// - 後: 実機の順の次の呼び出し @test(sake_d2d1_core::wictarget::tests::creation_calls_in_order)
pub fn created(step: Creating, result: u32, contents: &[Vec<u8>]) -> Result<Create, Unmeasured> {
    Ok(match step {
        Creating::Added(job) => Create::Ask(Call::Format(job.source), Creating::Named(job)),
        Creating::Named(job) => {
            succeeded(result)?;
            let guid = contents.first().and_then(|bytes| bytes.first_chunk()).ok_or(Unmeasured)?;
            match format(guid, job.asked)? {
                Ok(format) => Create::Ask(Call::Size(job.source), Creating::Sized(job, format)),
                Err(code) => Create::Ask(Call::Release(job.source), Creating::Dropped(job, code)),
            }
        }
        Creating::Sized(job, format) => {
            succeeded(result)?;
            Create::Ask(Call::Size(job.source), Creating::Resized(job, format))
        }
        Creating::Resized(job, format) => {
            succeeded(result)?;
            match job.dots {
                Some(dots) => Create::Make(job, format, dots, [word(contents, 0)?, word(contents, 1)?]),
                None => Create::Ask(Call::Release(job.source), Creating::Dropped(job, E_INVALIDARG)),
            }
        }
        Creating::Dropped(job, code) => Create::Fail(job, code),
    })
}

/// BeginDraw で取ったロック。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// ロック。
    pub lock: u32,
    /// 画素の番地。
    pub data: u32,
    /// 行の幅。
    pub stride: u32,
}

/// BeginDraw の途中で、戻りを待つ呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Beginning {
    /// GetSize。
    Sized {
        /// WIC のビットマップ。
        source: u32,
    },
    /// Lock。
    Locked,
    /// GetDataPointer。
    Pointed {
        /// ロック。
        lock: u32,
    },
    /// GetStride。
    Strided {
        /// ロック。
        lock: u32,
        /// 画素の番地。
        data: u32,
    },
    /// ロックの AddRef。
    Added(Held),
    /// 失敗の後のロックの Release。
    Dropped {
        /// 覚える失敗。
        code: u32,
    },
}

/// BeginDraw の次の一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Begin {
    /// 呼び出して、戻りを [`Beginning`] で受ける。
    Ask(Call, Beginning),
    /// ロックの画素を読んで描き始める。
    Load(Held),
    /// この失敗を覚えて、描き始めない。
    Fail(u32),
}

/// BeginDraw の呼び出しの戻りを受けた次の一手。
///
/// # 契約
/// - 拒む: 失敗した GetSize は [`Unmeasured`]
/// - 後: 失敗した Lock はその失敗、失敗した GetDataPointer と GetStride はロックを返してからその失敗、他は実機の順の次の呼び出し @test(sake_d2d1_core::wictarget::tests::a_failed_lock_is_returned_once)
pub fn begun(step: Beginning, result: u32, contents: &[Vec<u8>]) -> Result<Begin, Unmeasured> {
    let failed = result & 0x8000_0000 != 0;
    Ok(match step {
        Beginning::Sized { source } => {
            succeeded(result)?;
            Begin::Ask(Call::Lock { bitmap: source, size: [word(contents, 0)?, word(contents, 1)?] }, Beginning::Locked)
        }
        Beginning::Locked if failed => Begin::Fail(result),
        Beginning::Locked => {
            let lock = word(contents, 1)?;
            Begin::Ask(Call::Data(lock), Beginning::Pointed { lock })
        }
        Beginning::Pointed { lock } | Beginning::Strided { lock, .. } if failed => Begin::Ask(Call::Release(lock), Beginning::Dropped { code: result }),
        Beginning::Pointed { lock } => Begin::Ask(Call::Stride(lock), Beginning::Strided { lock, data: word(contents, 1)? }),
        Beginning::Strided { lock, data } => Begin::Ask(Call::AddRef(lock), Beginning::Added(Held { lock, data, stride: word(contents, 0)? })),
        Beginning::Added(held) => Begin::Load(held),
        Beginning::Dropped { code } => Begin::Fail(code),
    })
}

/// 行の幅 `stride` の、形式の画素を `image` の大きさだけ持つ場所のバイト数。
///
/// # 契約
/// - 拒む: 行が幅に足りないか、数が大き過ぎれば `None`
/// - 後: 最後の行の終わりまで @test(sake_d2d1_core::wictarget::tests::rows_come_back)
#[must_use]
pub fn span(image: &Image, stride: u32) -> Option<usize> {
    let [width, height] = image.pixels();
    let row = usize::try_from(width).ok()?.checked_mul(image.format().bytes())?;
    let stride = usize::try_from(stride).ok().filter(|stride| *stride >= row)?;
    let Some(above) = usize::try_from(height).ok()?.checked_sub(1) else { return Some(0) };
    above.checked_mul(stride)?.checked_add(row)
}

/// ロックの画素 `bytes` (行の幅 `stride`) を `image` に写す。
///
/// # 契約
/// - 後: `bytes` の行が `image` の行になる @test(sake_d2d1_core::wictarget::tests::rows_come_back)
pub fn load(image: &mut Image, bytes: &[u8], stride: u32) {
    let [width, _] = image.pixels();
    let Some(row) = usize::try_from(width).ok().and_then(|width| width.checked_mul(image.format().bytes())) else { return };
    let stride = usize::try_from(stride).ok().filter(|stride| *stride != 0);
    for (line, y) in stride.into_iter().flat_map(|stride| bytes.chunks(stride)).zip(0..) {
        if let Some(pixels) = line.get(..row) {
            image.put_row(Point { x: 0, y }, pixels);
        }
    }
}

/// `image` の行を、行の幅 `stride` のロックの画素 `bytes` に写す。行の間のバイトは変えない。
///
/// # 契約
/// - 後: [`load`] の逆 @test(sake_d2d1_core::wictarget::tests::rows_come_back)
pub fn store(image: &Image, bytes: &mut [u8], stride: u32) {
    let [width, _] = image.pixels();
    let Some(stride) = usize::try_from(stride).ok().filter(|stride| *stride != 0) else { return };
    for (line, y) in bytes.chunks_mut(stride).zip(0..) {
        if let Some(pixels) = image.row(Point { x: 0, y }, width)
            && let Some(held) = line.get_mut(..pixels.len())
        {
            held.copy_from_slice(pixels);
        }
    }
}
