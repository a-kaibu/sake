//! シェーダーの語の分け方の証明: 版の語と、相対の番地の語。

use super::{Model, Version, address_component, version};

/// 規則を持つ版は三つだけで、無い版は、大きいほうの番号が 3 を超えるピクセルシェーダーの版だけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_shader_versions() {
    let word: u32 = kani::any();
    match version(word) {
        Some(Version::Known(model)) => assert_eq!(word, match model {
            Model::Vertex11 => 0xFFFE_0101,
            Model::Vertex20 => 0xFFFE_0200,
            Model::Pixel20 => 0xFFFF_0200,
        }),
        Some(Version::AbsentPixel { major, minor }) => {
            assert!((4..=255).contains(&major) && minor <= 255);
            assert_eq!(word, 0xFFFF_0000 | major << 8 | minor);
        }
        None => assert!(word >> 16 != 0xFFFF || word >> 8 & 0xFF <= 3),
    }
}

/// 相対の番地の語は a0 の一つの成分を並べたものだけで、答えはその成分一つ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_address_component() {
    let word: u32 = kani::any();
    let at = word >> 16 & 3;
    let named = word == 0xB000_0000 | (at * 0x55) << 16;
    assert_eq!(address_component(word), if named { Some(1 << at) } else { None });
}
