//! シェーダーの語の分け方の証明: 版の語、命令の語、レジスタの語、相対の番地の語。

use super::pixel11::{Needed, Pixel11, Read};
use super::registers::{File, Register, Source, Target};
use super::{Model, Stage, Version, address_component, operands, version};

/// 規則を持つ版は決まった語だけで、無い版は、大きいほうの番号が 3 を超えるピクセルシェーダーの版だけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_shader_versions() {
    let word: u32 = kani::any();
    let stage = Stage::from_word(word);
    match version(word) {
        Some(Version::Known(model)) => {
            let (known, of) = match model {
                Model::Vertex11 => (0xFFFE_0101, Stage::Vertex),
                Model::Vertex20 => (0xFFFE_0200, Stage::Vertex),
                Model::Vertex2x => (0xFFFE_0201, Stage::Vertex),
                Model::Pixel2x => (0xFFFF_0201, Stage::Pixel),
                Model::Vertex30 => (0xFFFE_0300, Stage::Vertex),
                Model::Pixel30 => (0xFFFF_0300, Stage::Pixel),
                Model::Pixel11 => (0xFFFF_0101, Stage::Pixel),
                Model::Pixel20 => (0xFFFF_0200, Stage::Pixel),
            };
            assert!(word == known && stage == Some(of));
        }
        Some(Version::AbsentPixel { major, minor }) => {
            assert!((4..=255).contains(&major) && minor <= 255 && stage == Some(Stage::Pixel));
            assert_eq!(word, 0xFFFF_0000 | major << 8 | minor);
        }
        None => assert!(stage != Some(Stage::Pixel) || word >> 8 & 0xFF <= 3),
    }
    assert_eq!(stage.is_some(), word >> 17 == 0x7FFF);
}

/// 命令の後の語の数は、コメントなら書いた長さ、2.0 の版なら語に書いた 0 から 15、1.1 の版なら 1 から 5。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_operand_counts() {
    let head: u32 = kani::any();
    let model = match kani::any::<u8>() % 8 {
        0 => Model::Vertex11,
        1 => Model::Vertex20,
        2 => Model::Pixel11,
        3 => Model::Pixel20,
        4 => Model::Vertex30,
        5 => Model::Vertex2x,
        6 => Model::Pixel2x,
        _ => Model::Pixel30,
    };
    let Some(count) = operands(model, head) else { return };
    if head & 0x8000_FFFF == 0xFFFE {
        assert!(count == head >> 16 && count < 0x8000);
        return;
    }
    match model {
        Model::Vertex20 | Model::Pixel20 => assert!(count <= 15 && head & 0x00FF_0000 == 0 && count << 24 | head & 0xFFFF == head),
        Model::Vertex2x | Model::Pixel2x | Model::Vertex30 | Model::Pixel30 => {
            // 比較の命令は比較の種類を、流れと宣言の外の命令は述語の印を、ピクセルの texld は投影と偏りを持てる。
            let kept = match head & 0xFFFF {
                0x42 if matches!(model, Model::Pixel2x | Model::Pixel30) => 0x1003_0000,
                0x29 | 0x2D | 0x5E => 0x0007_0000,
                0x19..=0x1F | 0x26..=0x28 | 0x2A..=0x2C | 0x2F | 0x30 | 0x51 | 0x60 => 0,
                _ => 0x1000_0000,
            };
            assert!(count <= 15 && count << 24 | head & (0xFFFF | kept) == head);
        }
        Model::Vertex11 | Model::Pixel11 => assert!((1..=5).contains(&count) && head <= 0x51),
    }
}

/// 種類と番号と、書く先の成分と、元の入れ替えから、修飾の無い語が元どおりに戻る。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_register_words() {
    let word: u32 = kani::any();
    let kind = word >> 28 & 7 | word >> 8 & 0x18;
    let Some(register) = Register::from_word(word) else {
        assert!(kind > 10 && kind != 14 && kind != 17);
        assert!(Target::from_word(word).is_none() && Source::from_word(word).is_none());
        return;
    };
    let number = match register.file {
        File::Temp => 0,
        File::Input => 1,
        File::Constant => 2,
        File::Address => 3,
        File::Raster => 4,
        File::Color => 5,
        File::Texcoord => 6,
        File::Integer => 7,
        File::Pixel => 8,
        File::Depth => 9,
        File::Sampler => 10,
        File::Boolean => 14,
        File::Misc => 17,
    };
    assert!(number == kind && register.index == word & 0x7FF);
    let base = 0x8000_0000 | word & 0x7000_1FFF;
    if let Some(target) = Target::from_word(word) {
        let saturate = if target.saturate { 1 << 20 } else { 0 };
        assert!(target.register == register && (1..=15).contains(&target.mask));
        assert_eq!(word & !(1 << 21), base | target.mask << 16 | saturate);
    }
    if let Some(source) = Source::from_word(word) {
        let marks = if source.relative { 0x2000 } else { 0 } | if source.negated { 0x0100_0000 } else { 0 };
        assert!(source.register == register && source.swizzle <= 0xFF);
        assert_eq!(word, base | source.swizzle << 16 | marks);
    }
}

/// 相対の番地の語は a0 の一つの成分を並べたものだけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_address_component() {
    let word: u32 = kani::any();
    let at = word >> 16 & 3;
    let named = word == 0xB000_0000 | (at * 0x55) << 16;
    assert_eq!(address_component(word), named);
}

/// ps_1_1 で読めるのは、修飾の無い r・v・c・t の語だけで、番号は範囲の中、r は書いた成分、t は標本したテクスチャだけ。標本していない
/// t の誤りは、その t の語だけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_shader_registers() {
    let shader = Pixel11 { temps: kani::any::<u8>().into(), sampled: u32::from(kani::any::<u8>() & 15), arithmetic: kani::any(), constants: kani::any(), doubtful: kani::any() };
    let word: u32 = kani::any();
    let mask: u32 = kani::any();
    kani::assume(matches!(mask, 7 | 8 | 15));
    let (kind, number) = (word >> 28, word & 0xFF);
    match shader.reads(word, Needed(mask)) {
        Read::Unmeasured => return,
        Read::Unsampled(found) => {
            assert!(kind == 11 && found == number && number < 4 && shader.sampled >> number & 1 == 0 && mask == 15);
            return;
        }
        Read::Fine => assert_eq!(word & 0x0F00_FF00, 0),
    }
    let read = if word >> 16 & 0xFF == 0xFF { 8 } else { mask };
    match kind {
        8 => assert!(number < 2 && (shader.temps >> (4 * number) & read) == read),
        9 => assert!(number < 2),
        10 => assert!(number < 8),
        _ => assert!(kind == 11 && number < 4 && shader.sampled & (1 << number) != 0),
    }
}
