//! 段に据えたテクスチャから、ラスタライザの標本の元を作る。

use super::{narrow, real};
use super::super::draw::Held;
use super::super::state::{Key, State};
use super::super::update::Layout as Kind;
use sake_num::host_len;
use sake_raster::fixed3d::{PixelProgram, Address, Body, Filter, FilterCodes, Format, Generation, Level, Mips, Side, Solid, Texture};

/// 段 `stage` に据えたテクスチャ `held` の標本の元。`colors` は今のパレット。
///
/// # 契約
/// - 拒む: 画素を測っていない種類・段・取り方なら `None`
/// - 後: 状態の取り方で標本するテクスチャ @test(sake::guests d3d8scene::the_default_host_matches_windows)
pub(super) fn sampled<'a>(state: &State, stage: u32, held: &Held<'a>, colors: &'a [[u8; 4]]) -> Option<Texture<'a>> {
    let word = |index: u32| state.word(Key::Stage(stage, index), 0);
    let faces = match held.layout {
        Kind::Flat | Kind::Volume => 1,
        Kind::Cube => FACES,
    };
    let each = held.levels.len().checked_div(faces)?;
    let first = host_len(held.lod).min(each.saturating_sub(1));
    let used = |face: &[Option<Vec<Level<'a>>>]| face.get(first..)?.iter().cloned().collect::<Option<Vec<_>>>();
    let fronts = |slices: &[Vec<Level<'a>>]| {
        let mut fronts = slices.iter().map(|level| level.first().copied());
        Some(Side { level: fronts.next()??, smaller: fronts.collect::<Option<Vec<_>>>()? })
    };
    let mut faces = held.levels.chunks(each.max(1));
    let levels = used(faces.next()?)?;
    let Side { level: largest, smaller } = fronts(&levels)?;
    let body = match held.layout {
        Kind::Flat => Body::Flat,
        Kind::Cube => {
            let sides = faces.map(|face| fronts(&used(face)?)).collect::<Option<Vec<_>>>()?;
            Body::Cube(Box::new(<[Side<'a>; 5]>::try_from(sides).ok()?))
        }
        Kind::Volume => Body::Volume(Solid { levels, address: Address::of(word(25))? }),
    };
    // 立方体と体積の ANISOTROPIC は LINEAR と同じ (D3D8.CUBE.ANISO)。
    let chosen = |codes: FilterCodes| match (Filter::eight(codes), held.layout) {
        (Filter::Anisotropic(_), Kind::Cube | Kind::Volume) => Filter::Linear,
        (filter, Kind::Flat | Kind::Cube | Kind::Volume) => filter,
    };
    let filter = chosen(FilterCodes { mag: word(16), min: word(17), most: word(21) });
    let mips = match word(18) {
        0 => None,
        code @ (1 | 2) => Some(Mips {
            filter: chosen(FilterCodes { mag: word(17), min: word(17), most: word(21) }),
            blends: code == 2,
            bias: real(state, Key::Stage(stage, 19), 0),
            least: narrow(f64::from(word(20))),
            last: u8::try_from(smaller.len()).ok()?,
        }),
        _ => return None,
    };
    Some(Texture {
        level: largest,
        smaller: if mips.is_some() { smaller } else { Vec::new() },
        format: Format::of(held.format)?,
        palette: colors,
        // 立方体は D3DTSS_ADDRESSU・V を読まず、面の端で止める (D3D8.CUBE.EDGE)。
        address: if matches!(body, Body::Cube(_)) { [Address::Clamp; 2] } else { [Address::of(word(13))?, Address::of(word(14))?] },
        border: word(15),
        filter,
        mips: mips.map(|mips| if matches!(filter, Filter::Anisotropic(_)) { Mips { filter, ..mips } } else { mips }),
        body, subtexel: Generation::Eight, key: None,
    })
}

/// 段 `stage` の立方体か体積の標本の取り方が、測っていないものか。
///
/// # 契約
/// - 後: 座標を法線か位置から作るか、立方体で小さい段を線形で混ぜるか、体積の形式を測っていなければ真 @test(sake::guests d3d8cube::the_default_host_matches_windows) @test(sake::guests d3d8volume::the_default_host_matches_windows) @test(sake::guests d3d8volformat::the_default_host_matches_windows) @test(sake::guests d3d8cubeaniso::the_default_host_matches_windows) @test(sake::guests d3d8bumpcube::the_default_host_matches_windows) @test(sake::guests d3d8voldxt::the_default_host_matches_windows)
pub(super) fn is_unmeasured_shape(state: &State, stage: u32, held: &Held<'_>) -> bool {
    let word = |stage: u32, index: u32| state.word(Key::Stage(stage, index), 0);
    // 座標の作り方は、頂点の座標 (0) と反射の向き (3) だけを測った。
    let generated = matches!(word(stage, 11) >> 16, 1 | 2);
    generated || held.layout == Kind::Cube && word(stage, 18) == 2 || held.layout == Kind::Volume && !SOLID_FORMATS.contains(&held.format)
}

/// 画素シェーダー `program` が段 `stage` の立方体か体積 `held` を読む組が、測ったものか。
///
/// # 契約
/// - 後: 段の座標か三つの内積の向きで読み、小さい段を混ぜないか、段の座標で読むなら真 @test(sake::guests d3d8pscube::the_default_host_matches_windows) @test(sake::guests d3d8psvolume::the_default_host_matches_windows) @test(sake::guests d3d8pscubemip::the_default_host_matches_windows)
pub(super) fn is_measured_in_shader(state: &State, stage: u32, held: &Held<'_>, program: &PixelProgram) -> bool {
    let mipped = state.word(Key::Stage(stage, 18), 0) != 0;
    let at = host_len(stage);
    program.reads_directions(at) && held.layout != Kind::Flat && (!mipped || program.samples_its_own(at))
}

/// 画素を測った体積テクスチャの形式 (D3DFORMAT): A8R8G8B8、X8R8G8B8、R5G6B5、A1R5G5B5、A4R4G4B4、A8、X4R4G4B4、A2B10G10R10、A8B8G8R8、
/// G16R16、L8、A8L8、V8U8、Q8W8V8U8、V16U16。
const SOLID_FORMATS: [u32; 20] = [0x3154_5844, 0x3254_5844, 0x3354_5844, 0x3454_5844, 0x3554_5844, 21, 22, 23, 25, 26, 28, 30, 31, 32, 34, 50, 51, 60, 63, 64];
/// 立方体の面の数。
const FACES: usize = 6;
