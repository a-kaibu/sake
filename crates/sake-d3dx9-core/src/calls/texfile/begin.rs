//! 画像の出所を読み、大きさを決めてテクスチャを作り始める。

use sake_num::{Absent, OrAbsent as _, host_len};
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Halt, Step as Stepped};

use super::faces::{invoke, surface_level};
use super::types::{Ask, Data, Job, Made, Step, Surface};
use super::{CREATE_TEXTURE, DEFAULT, E_FAIL, FROM_FILE, NONPOW2, Next, POOL_DEFAULT, POOL_SYSTEMMEM, Texturing};
use crate::bitmap::{self, Bitmap, MipFilter, Place, Unread};
use crate::calls::outside::{INVALIDCALL, INVALIDDATA, found, opened};
use crate::calls::texture::{Shape, make_for_file};
use crate::calls::{Math, Need, broken, done, refused};
use crate::cases::D3dx9Case;
use crate::image::{self, FileFormat, Info, Resource};
use crate::load::Format;
use crate::texture::Extent;

/// 画像の出所を読む。
///
/// # 契約
/// - 後: ゲストのメモリと読み終えた中身は [`start`]。名前が NULL なら D3DERR_INVALIDCALL、他は読み込みか資源引きを頼む @test(super::tests::a_file_is_read_before_the_texture_is_made)
pub(super) fn begin(state: &mut Math<'_>, ask: Ask) -> Next {
    match ask.data {
        Data::Guest { .. } | Data::File(_) => start(state, ask),
        Data::Named(text) => {
            if text.at().get() == 0 {
                return done(INVALIDCALL);
            }
            Ok(Stepped::Ask(Need::Read(text), Texturing::Reading(ask)))
        }
        Data::Resource { module, name } => Ok(Stepped::Ask(Need::Resource { module, name }, Texturing::Looking(ask))),
    }
}

/// ファイルを読む頼みの答え。
pub(super) fn file_read(state: &mut Math<'_>, ask: Ask, reply: Returned) -> Next {
    match opened(reply)? {
        Ok(bytes) => start(state, Ask { data: Data::File(bytes), ..ask }),
        Err(failed) => Ok(Stepped::Done(failed)),
    }
}

/// 資源を引く頼みの答え。
pub(super) fn resource_found(state: &mut Math<'_>, ask: Ask, reply: &Returned) -> Next {
    match found(reply)? {
        Some((at, size)) => start(state, Ask { data: Data::Guest { at, size }, ..ask }),
        None => done(INVALIDDATA),
    }
}

/// 画像の面と段 `place` を読み、その段からの情報と画素を返す。読めなければ呼び出しの答え。
///
/// # 契約
/// - 拒む: 読めない画像の番地は access violation、扱わない画像は `UnmeasuredImage`
/// - 後: 段の情報と画素か、D3DXERR_INVALIDDATA @test(super::tests::a_file_is_read_before_the_texture_is_made)
pub(super) fn picture(state: &mut Math<'_>, ask: &Ask, Place { face, level }: Place) -> Result<Result<(Info, Bitmap), u32>, Halt> {
    let read;
    let bytes: &[u8] = match &ask.data {
        Data::Guest { at, size } => {
            read = state.guest.read_vec(*at, host_len(*size))?;
            &read
        }
        Data::File(bytes) => bytes,
        Data::Named(_) | Data::Resource { .. } => return Err(broken("読む前の画像の出所")),
    };
    let Some(info) = image::info(bytes) else { return Ok(Err(INVALIDDATA)) };
    let at = MipFilter::read(info, ask.mip_filter).level(level);
    // DDS でない画像はどの段も同じ一枚なので、情報も変わらない。
    let shown = if info.file == FileFormat::Dds { bitmap::below(info, at).ok_or(refused(D3dx9Case::UnmeasuredImage))? } else { info };
    let decoded = if ask.shape == Shape::Flat { bitmap::decode_level(bytes, info, at) } else { bitmap::decode_place(bytes, info, Place { face, level: at }) };
    match decoded {
        Ok(picture) => Ok(Ok((bitmap::loaded_info(shown, &picture), picture))),
        Err(Unread::Broken) => Ok(Err(INVALIDDATA)),
        Err(Unread::Unmeasured) => Err(refused(D3dx9Case::UnmeasuredImage)),
    }
}

/// 頼まれた辺の長さ。D3DX_DEFAULT は画像の辺を 2 の冪に切り上げ、D3DX_DEFAULT_NONPOW2 と D3DX_FROM_FILE は画像の辺。
pub(super) fn side(asked: u32, picture: u32) -> Result<u32, Halt> {
    match asked {
        DEFAULT => bitmap::power_of_two(picture).ok_or(refused(D3dx9Case::UnmeasuredImage)),
        NONPOW2 | FROM_FILE => Ok(picture),
        0 => Err(refused(D3dx9Case::UnmeasuredTextureValue)),
        given => Ok(given),
    }
}

/// 画像の形式 `found` のテクスチャに頼む形式。
pub(super) const fn wanted(found: u32, key: u32) -> u32 {
    let opaque = if found == Format::R8G8B8.code() { Format::X8R8G8B8.code() } else { found };
    if key == 0 {
        opaque
    } else if opaque == Format::X8R8G8B8.code() {
        Format::A8R8G8B8.code()
    } else if opaque == Format::L8.code() {
        Format::A8L8.code()
    } else if opaque == Format::L16.code() {
        Format::A16B16G16R16.code()
    } else {
        opaque
    }
}

/// 画像を読んで大きさを決め、テクスチャを作り始める。
///
/// # 契約
/// - 拒む: 読めないデータと書けない出力先は access violation
/// - 後: データか出力先が NULL か大きさ 0 は D3DERR_INVALIDCALL、読めない中身は D3DXERR_INVALIDDATA。他は情報を書いてテクスチャを作る @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
pub(super) fn start(state: &mut Math<'_>, ask: Ask) -> Next {
    let empty = match &ask.data {
        Data::Guest { at, size } => at.get() == 0 || *size == 0,
        Data::File(bytes) => bytes.is_empty(),
        Data::Named(_) | Data::Resource { .. } => return Err(broken("読む前の画像の出所")),
    };
    if empty || ask.out.get() == 0 {
        return done(INVALIDCALL);
    }
    let (found, decoded) = match picture(state, &ask, Place { face: 0, level: 0 })? {
        Ok(found) => found,
        Err(answer) => return done(answer),
    };
    let (width, height) = (side(ask.width, found.width)?, side(ask.height, found.height)?);
    let depth = if ask.shape == Shape::Volume { side(ask.depth, found.depth)? } else { 1 };
    let mips = match ask.mips {
        DEFAULT => 0,
        FROM_FILE => found.mips,
        given => given,
    };
    let format = match ask.format {
        // 24 ビットの画像は X8R8G8B8 を頼む。色抜きがあれば透明度のある形式を頼む。
        0 | FROM_FILE => wanted(found.loaded_format(mips != 1 && (width, height) != (1, 1)), ask.key),
        DEFAULT => return Err(refused(D3dx9Case::UnmeasuredTextureValue)),
        given => given,
    };
    if ask.info.get() != 0 {
        state.guest.write_words(ask.info, &found.words())?;
    }
    // 立方体でない画像の立方体は、情報を書いてから失敗する (guest/d3dxtexcube.golden)。
    if ask.shape == Shape::Cube && found.resource != Resource::Cube {
        return done(E_FAIL);
    }
    // パレットの無い画像は、パレットを白で埋める。
    if ask.palette.get() != 0 {
        let entries = decoded.indexed.map(|indexed| indexed.entries(ask.key)).absent(Absent::Windows("d3dxtexfile"), vec![0xFF; 1024]);
        state.guest.write(ask.palette, &entries)?;
    }
    make_for_file(state, ask, Extent { width, height, depth, mips }, format)
}

/// テクスチャができた続き。DEFAULT の置き場は写しを作り、他は一番上の段を書き始める。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: 次の方法の呼び出し @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(in crate::calls) fn created(state: &mut Math<'_>, ask: Ask, made: Made) -> Next {
    let (pool, shape, usage, device) = (ask.pool, ask.shape, ask.usage, ask.device);
    let job = Job { ask, made, surface: Surface::default(), upper: Surface::default(), level: 0, levels: 1, answer: 0, step: Step::Surface, face: 0, loaded: 0 };
    if pool == POOL_DEFAULT {
        if shape != Shape::Flat {
            return Err(refused(D3dx9Case::UnmeasuredStaging));
        }
        let args = [made.width, made.height, made.mips, usage, made.format, POOL_SYSTEMMEM].map(Argument::Value);
        let rest = args.into_iter().chain([Argument::Block(vec![0; 4]), Argument::Value(0)]).collect();
        return invoke(state, device, CREATE_TEXTURE, rest, Job { step: Step::Staged, ..job });
    }
    surface_level(state, job, made.written(), 0, Step::Surface)
}
