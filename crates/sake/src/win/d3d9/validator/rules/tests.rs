//! シェーダーの命令の規則の試験。語は Direct3D 9 のシェーダーの語の並び。

use super::{Model, Program, Reads, Verdict, address_component, components, operation, register_index, register_type};

/// 種類 `kind` の番号 `index` の、成分 `mask` を書く語。
fn target(kind: u32, index: u32, mask: u32) -> u32 {
    0x8000_0000 | (kind & 7) << 28 | (kind & 0x18) << 8 | mask << 16 | index
}

/// 種類 `kind` の番号 `index` を、入れ替え `swizzle` で読む語。
fn source(kind: u32, index: u32, swizzle: u32) -> u32 {
    target(kind, index, 0) | swizzle << 16
}

/// 命令 `opcode` の語の並び。
fn words(model: Model, opcode: u32, operands: &[u32]) -> Vec<u32> {
    let length = if model == Model::Vertex11 { 0 } else { u32::try_from(operands.len()).expect("短い命令") };
    let mut words = vec![length << 24 | opcode];
    words.extend_from_slice(operands);
    words
}

/// 頂点の位置 v0 (xyzw) と法線 v1 (xyz) を宣言した頂点シェーダー。
fn vertex(model: Model) -> Program {
    let mut program = Program::new(model);
    assert_eq!(program.instruction(&words(model, 0x1F, &[0x8000_0000, target(1, 0, 15)])), Verdict::Valid);
    assert_eq!(program.instruction(&words(model, 0x1F, &[0x8000_0003, target(1, 1, 7)])), Verdict::Valid);
    program
}

/// 座標 t0 と標本化 s0 を宣言したピクセルシェーダー。
fn pixel() -> Program {
    let mut program = Program::new(Model::Pixel20);
    assert_eq!(program.instruction(&words(Model::Pixel20, 0x1F, &[0x8000_0000, target(3, 0, 3)])), Verdict::Valid);
    assert_eq!(program.instruction(&words(Model::Pixel20, 0x1F, &[0x9000_0000, target(10, 0, 15)])), Verdict::Valid);
    program
}

#[test]
fn the_table_of_operations_matches_the_measured_shaders() {
    let shape = |opcode| operation(opcode).map(|found| (found.sources, found.reads, found.slots11, found.slots20));
    assert_eq!(shape(0x01), Some((1, Reads::Same, 1, 1)), "mov");
    assert_eq!(shape(0x04), Some((3, Reads::Same, 1, 1)), "mad");
    assert_eq!(shape(0x07), Some((1, Reads::Scalar, 1, 1)), "rsq");
    assert_eq!(shape(0x0E), Some((1, Reads::Scalar, 10, 1)), "exp");
    assert_eq!(shape(0x08), Some((2, Reads::Three, 1, 1)), "dp3");
    assert_eq!(shape(0x09), Some((2, Reads::Four, 1, 1)), "dp4");
    assert_eq!(shape(0x24), Some((1, Reads::Three, 0, 3)), "nrm");
    assert_eq!(shape(0x2E), Some((1, Reads::Same, 0, 1)), "mova");
    assert_eq!(shape(0x42), None, "texld は頂点シェーダーの算術でない");
}

#[test]
fn the_register_word_is_split() {
    for (word, kind, index) in [(0x800F_0003, 0, 3), (0xA0E4_005F, 2, 95), (0xC00F_0000, 4, 0), (0x800F_0800, 8, 0), (0xA0E4_0801, 10, 1), (0xE00F_0007, 6, 7)] {
        assert_eq!((register_type(word), register_index(word)), (kind, index), "{word:08x}");
    }
}

#[test]
fn the_swizzle_picks_the_read_components() {
    let xyzw = source(0, 0, 0xE4);
    let wwww = source(0, 0, 0xFF);
    let yxzw = source(0, 0, 0xE1);
    assert_eq!(components(xyzw, Reads::Same, 5), 5);
    assert_eq!(components(yxzw, Reads::Same, 1), 2);
    assert_eq!(components(wwww, Reads::Four, 1), 8);
    assert_eq!(components(xyzw, Reads::Three, 15), 7);
    assert_eq!(components(xyzw, Reads::Scalar, 1), 8);
}

#[test]
fn the_address_word_names_one_component() {
    assert_eq!([0xB000_0000, 0xB055_0000, 0xB0AA_0000, 0xB0FF_0000].map(address_component), [Some(1), Some(2), Some(4), Some(8)]);
    assert_eq!([0xB0E4_0000, 0xB000_0001, 0xA000_0000, 0].map(address_component), [None; 4]);
}

/// 決まりに合う列の後の、合わない命令は、どれも `Valid` にならない。
#[test]
fn every_broken_rule_is_not_valid() {
    let (v11, v20, p20) = (Model::Vertex11, Model::Vertex20, Model::Pixel20);
    let (constant, relative) = (source(2, 0, 0xE4), source(2, 0, 0xE4) | 0x2000);
    let fine: [(Model, u32, Vec<u32>); 9] = [
        (v11, 0x01, vec![target(4, 0, 15), source(1, 0, 0xE4)]),
        (v20, 0x01, vec![target(4, 1, 15), source(1, 0, 0xFF)]),
        (v20, 0x2E, vec![target(3, 0, 3), source(1, 0, 0xE4)]),
        (v20, 0x24, vec![target(0, 0, 7), source(1, 1, 0xE4)]),
        (v11, 0x01, vec![target(3, 0, 1), source(1, 0, 0xE4)]),
        (v11, 0x02, vec![target(0, 0, 7), source(1, 1, 0xE4), constant]),
        (p20, 0x42, vec![target(0, 0, 15), source(3, 0, 0xE4), 0xA0E4_0800]),
        (p20, 0x01, vec![target(8, 0, 15), source(2, 31, 0xE4)]),
        (p20, 0x51, vec![target(2, 31, 15), 0, 0, 0, 0]),
    ];
    let start = |model| if model == p20 { pixel() } else { vertex(model) };
    for (model, opcode, operands) in fine {
        assert_eq!(start(model).instruction(&words(model, opcode, &operands)), Verdict::Valid, "{model:?} {opcode:x} {operands:x?}");
    }
    let broken: [(&str, Model, u32, Vec<u32>); 24] = [
        ("二度目の宣言", v20, 0x1F, vec![0x8000_0005, target(1, 0, 15)]),
        ("同じ使い道の宣言", v20, 0x1F, vec![0x8000_0003, target(1, 2, 15)]),
        ("範囲の外の入力", v20, 0x1F, vec![0x8000_0005, target(1, 16, 15)]),
        ("二度目の標本化", p20, 0x1F, vec![0x9000_0000, target(10, 0, 15)]),
        ("範囲の外の定数の定義", p20, 0x51, vec![target(2, 32, 15), 0, 0, 0, 0]),
        ("書いていない一時レジスタ", v20, 0x01, vec![target(0, 0, 15), source(0, 1, 0xE4)]),
        ("範囲の外の一時レジスタ", v20, 0x01, vec![target(0, 12, 15), constant]),
        ("宣言していない成分", v20, 0x01, vec![target(0, 0, 15), source(1, 1, 0xE4)]),
        ("二つの入力", v20, 0x02, vec![target(0, 0, 7), source(1, 0, 0xE4), source(1, 1, 0xE4)]),
        ("二つの定数", v20, 0x02, vec![target(0, 0, 15), constant, source(2, 1, 0xE4)]),
        ("範囲の外の定数", v20, 0x01, vec![target(0, 0, 15), source(2, 256, 0xE4)]),
        ("書いていない a0", v20, 0x01, vec![target(0, 0, 15), relative, 0xB000_0000]),
        ("書いていない a0 (vs_1_1)", v11, 0x01, vec![target(0, 0, 15), relative]),
        ("vs_1_1 の a0.y", v11, 0x01, vec![target(3, 0, 2), constant]),
        ("vs_2_0 の mov a0", v20, 0x01, vec![target(3, 0, 1), constant]),
        ("vs_1_1 の mova", v11, 0x2E, vec![target(3, 0, 1), constant]),
        ("成分の無い書き込み", v20, 0x01, vec![target(0, 0, 0), constant]),
        ("一つに並べていない rsq", v20, 0x07, vec![target(0, 0, 15), constant]),
        ("余った語", v20, 0x01, vec![target(0, 0, 15), constant, constant]),
        ("範囲の外の座標の出力", v20, 0x01, vec![target(6, 8, 15), constant]),
        ("一部だけの oFog", v11, 0x01, vec![target(4, 1, 1), source(1, 0, 0xFF)]),
        ("範囲の外の ps の定数", p20, 0x01, vec![target(0, 0, 15), source(2, 32, 0xE4)]),
        ("宣言していない標本化", p20, 0x42, vec![target(0, 0, 15), source(3, 0, 0xE4), 0xA0E4_0801]),
        ("ps_2_0 に無い命令", p20, 0x5F, vec![]),
    ];
    for (name, model, opcode, operands) in broken {
        assert_ne!(start(model).instruction(&words(model, opcode, &operands)), Verdict::Valid, "{name}");
    }
    let mut late = vertex(v20);
    assert_eq!(late.instruction(&words(v20, 0x01, &[target(0, 0, 15), constant])), Verdict::Valid);
    assert_ne!(late.instruction(&words(v20, 0x1F, &[0x8000_0005, target(1, 2, 15)])), Verdict::Valid, "命令の後の宣言");
    let mut full = vertex(v11);
    let add = words(v11, 0x01, &[target(0, 0, 15), constant]);
    assert!((0..128).all(|_| full.instruction(&add) == Verdict::Valid));
    assert_ne!(full.instruction(&add), Verdict::Valid, "枠の溢れ");
}
