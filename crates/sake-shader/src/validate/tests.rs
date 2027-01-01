//! シェーダーの命令の規則の試験。語は Direct3D 9 のシェーダーの語の並び。

use super::registers::{File, Register, Source, Target};
use super::vertex::Edition;
use super::{Fault, Model, Program, Reads, Step, address_component, operands};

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
    let length = match model {
        Model::Vertex11 | Model::Pixel11 => 0,
        Model::Vertex20 | Model::Vertex2x | Model::Vertex30 | Model::Pixel20 | Model::Pixel2x | Model::Pixel30 => u32::try_from(operands.len()).expect("短い命令"),
    };
    let mut words = vec![length << 24 | opcode];
    words.extend_from_slice(operands);
    words
}

/// 誤りの無い答え。
const FINE: Step = Step::Go(Vec::new());

/// 頂点の位置 v0 (xyzw) と法線 v1 (xyzw) を宣言した頂点シェーダーか、座標 t0 (xy) と標本化 s0 を宣言したピクセルシェーダー。
fn started(model: Model) -> Program {
    let mut program = Program::new(model);
    let declared = match model {
        Model::Vertex11 | Model::Vertex20 | Model::Vertex2x | Model::Vertex30 => [[0x8000_0000, target(1, 0, 15)], [0x8000_0003, target(1, 1, 15)]],
        Model::Pixel20 | Model::Pixel2x | Model::Pixel30 => [[0x8000_0000, target(3, 0, 3)], [0x9000_0000, target(10, 0, 15)]],
        Model::Pixel11 => return program,
    };
    for one in declared {
        assert_eq!(program.instruction(&words(model, 0x1F, &one)), FINE);
    }
    program
}

#[test]
fn the_table_of_operations_matches_the_measured_shaders() {
    let shape = |edition: Edition, opcode| edition.shape(opcode).map(|found| (found.sources, found.reads, found.slots));
    assert_eq!(shape(Edition::One, 0x01), Some((1, Reads::Same, 1)), "mov");
    assert_eq!(shape(Edition::Two, 0x04), Some((3, Reads::Same, 1)), "mad");
    assert_eq!(shape(Edition::One, 0x07), Some((1, Reads::Scalar, 1)), "rsq");
    assert_eq!(shape(Edition::One, 0x0E), Some((1, Reads::Scalar, 10)), "vs_1_1 の exp");
    assert_eq!(shape(Edition::Two, 0x0E), Some((1, Reads::Scalar, 1)), "exp");
    assert_eq!(shape(Edition::Two, 0x08), Some((2, Reads::Three, 1)), "dp3");
    assert_eq!(shape(Edition::Two, 0x24), Some((1, Reads::Three, 3)), "nrm");
    assert_eq!(shape(Edition::One, 0x2E), None, "vs_1_1 に mova は無い");
    assert_eq!(shape(Edition::Two, 0x42), None, "texld は頂点シェーダーの算術でない");
}

#[test]
fn the_operand_counts_follow_the_version() {
    assert_eq!(operands(Model::Vertex20, 0x0300_0002), Some(3));
    assert_eq!(operands(Model::Vertex11, 0x0000_0002), Some(3));
    assert_eq!(operands(Model::Vertex11, 0x0300_0002), None, "vs_1_1 の命令は長さを書かない");
    assert_eq!(operands(Model::Pixel11, 0x0000_0042), Some(1));
    assert_eq!(operands(Model::Pixel20, 0x1300_0002), None, "条件付きの命令");
    assert_eq!(operands(Model::Pixel11, 0x0012_FFFE), Some(0x12), "コメント");
    for model in [Model::Vertex11, Model::Vertex20, Model::Vertex2x, Model::Vertex30, Model::Pixel11, Model::Pixel20, Model::Pixel2x, Model::Pixel30] {
        assert_eq!(Program::new(model).model(), model);
    }
}

#[test]
fn the_register_word_is_split() {
    for (word, file, index) in [
        (0x800F_0003, File::Temp, 3),
        (0xA0E4_005F, File::Constant, 95),
        (0xC00F_0000, File::Raster, 0),
        (0x800F_0800, File::Pixel, 0),
        (0xA0E4_0801, File::Sampler, 1),
        (0xE00F_0007, File::Texcoord, 7),
        (0xF0E4_0002, File::Integer, 2),
    ] {
        assert_eq!(Register::from_word(word), Some(Register { file, index }), "{word:08x}");
    }
    assert_eq!(Register::from_word(0xB0E4_0800), None, "規則を持たない種類");
    assert_eq!(Target::from_word(0x8000_0000), None, "書く成分が無い");
    assert!(Target::from_word(0x801F_0000).is_some_and(|target| target.saturate));
    assert!(Source::from_word(0x81E4_0000).is_some_and(|source| source.negated));
    assert_eq!(Source::from_word(0x8BE4_0000), None, "絶対値の修飾");
}

#[test]
fn the_swizzle_picks_the_read_components() {
    let of = |swizzle| Source::from_word(source(0, 0, swizzle)).expect("修飾の無い元");
    assert_eq!(of(0xE4).components(Reads::Same.places(5)), 5);
    assert_eq!(of(0xE1).components(Reads::Same.places(1)), 2);
    assert_eq!(of(0xFF).components(Reads::Four.places(1)), 8);
    assert_eq!(of(0xE4).components(Reads::Three.places(15)), 7);
    assert_eq!(of(0xE4).components(Reads::Scalar.places(1)), 8);
    assert!(of(0xE4).straight() && !of(0xE4).replicated() && of(0x55).replicated() && !of(0x55).straight());
}

#[test]
fn the_address_word_names_one_component() {
    assert_eq!([0xB000_0000, 0xB055_0000, 0xB0AA_0000, 0xB0FF_0000].map(address_component), [true; 4]);
    assert_eq!([0xB0E4_0000, 0xB000_0001, 0xA000_0000, 0].map(address_component), [false; 4]);
}

/// 二つの決まりを破った命令は、報告の順を測っていないので答えない。
#[test]
fn one_instruction_reports_one_rule() {
    let fault = || Fault::new(1, String::new());
    assert_eq!(Step::gather(vec![Vec::new(), vec![fault(), fault()]]), Step::Go(vec![fault(), fault()]));
    assert_eq!(Step::gather(vec![vec![fault()], vec![fault()]]), Step::Unmeasured);
    // 二つの定数と、範囲の外の書く先。
    let mut program = started(Model::Vertex20);
    let both = words(Model::Vertex20, 0x02, &[target(0, 12, 15), source(2, 0, 0xE4), source(2, 1, 0xE4)]);
    assert_eq!(program.instruction(&both), Step::Unmeasured);
}

/// 決まりに合う命令は誤りが無く、合わない命令は、どれも誤り無しにならない。
#[test]
fn every_broken_rule_is_not_valid() {
    let (v11, v20, p20) = (Model::Vertex11, Model::Vertex20, Model::Pixel20);
    let (constant, relative) = (source(2, 0, 0xE4), source(2, 0, 0xE4) | 0x2000);
    let fine: [(Model, u32, Vec<u32>); 11] = [
        (v11, 0x01, vec![target(4, 0, 15), source(1, 0, 0xE4)]),
        (v20, 0x01, vec![target(4, 1, 15), source(1, 0, 0xFF)]),
        (v20, 0x2E, vec![target(3, 0, 3), source(1, 0, 0xE4)]),
        (v20, 0x24, vec![target(0, 0, 7), source(1, 1, 0xE4)]),
        (v20, 0x01, vec![target(0, 0, 15), relative, 0xB000_0000]),
        (v11, 0x01, vec![target(3, 0, 1), source(1, 0, 0xE4)]),
        (v11, 0x02, vec![target(0, 0, 7), source(1, 1, 0xE4), constant]),
        (p20, 0x42, vec![target(0, 0, 15), source(3, 0, 0xE4), 0xA0E4_0800]),
        (p20, 0x01, vec![target(8, 0, 15), source(2, 31, 0xE4)]),
        (p20, 0x51, vec![target(2, 31, 15), 0, 0, 0, 0]),
        (p20, 0x01, vec![target(0, 0, 15) | 1 << 21, constant]),
    ];
    for (model, opcode, operands) in fine {
        assert_eq!(started(model).instruction(&words(model, opcode, &operands)), FINE, "{model:?} {opcode:x} {operands:x?}");
    }
    let broken: [(&str, Model, u32, Vec<u32>); 28] = [
        ("二度目の宣言", v20, 0x1F, vec![0x8000_0005, target(1, 0, 15)]),
        ("同じ使い道の宣言", v20, 0x1F, vec![0x8000_0003, target(1, 2, 15)]),
        ("範囲の外の入力", v20, 0x1F, vec![0x8000_0005, target(1, 16, 15)]),
        ("一部だけの宣言", v20, 0x1F, vec![0x8000_0005, target(1, 2, 7)]),
        ("二度目の標本化", p20, 0x1F, vec![0x9000_0000, target(10, 0, 15)]),
        ("範囲の外の定数の定義", p20, 0x51, vec![target(2, 32, 15), 0, 0, 0, 0]),
        ("書いていない一時レジスタ (vs_1_1)", v11, 0x01, vec![target(0, 0, 15), source(0, 1, 0xE4)]),
        ("書いていない一時レジスタ (ps_2_0)", p20, 0x01, vec![target(0, 0, 15), source(0, 1, 0xE4)]),
        ("範囲の外の一時レジスタ", v20, 0x01, vec![target(0, 12, 15), constant]),
        ("宣言していない入力", v20, 0x01, vec![target(0, 0, 15), source(1, 2, 0xE4)]),
        ("二つの入力", v20, 0x02, vec![target(0, 0, 7), source(1, 0, 0xE4), source(1, 1, 0xE4)]),
        ("二つの定数", v20, 0x02, vec![target(0, 0, 15), constant, source(2, 1, 0xE4)]),
        ("二つの定数 (vs_1_1)", v11, 0x02, vec![target(0, 0, 15), constant, source(2, 1, 0xE4)]),
        ("範囲の外の定数 (vs_1_1)", v11, 0x01, vec![target(0, 0, 15), source(2, 256, 0xE4)]),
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
        ("符号を逆にした元を oC0 へ", p20, 0x01, vec![target(8, 0, 15), constant | 0x0100_0000]),
        ("一つに並べていない dp2add", p20, 0x5A, vec![target(0, 0, 1), constant, constant, constant]),
    ];
    for (name, model, opcode, operands) in broken {
        assert_ne!(started(model).instruction(&words(model, opcode, &operands)), FINE, "{name}");
    }
}

/// 版の語と終わりの語を除いた ps_1_1 の列 `body` が決まりに合うか。
fn sound(body: &[&[u32]]) -> bool {
    let mut program = Program::new(Model::Pixel11);
    body.iter().all(|words| program.instruction(words) == FINE) && program.finish() == FINE
}

/// 体験版 e155 の三つの形は合い、一つずつ崩した列は合わない。
#[test]
fn only_sound_shaders_are_taken() {
    const TEX: [u32; 2] = [0x42, 0xB00F_0000];
    const COPY: [u32; 3] = [1, 0x800F_0000, 0xB0E4_0000];
    let define = [0x51, 0xA00F_0000, 0xFFFF, 0, 0, 0];
    let gray = [8, 0x8007_0000, 0xB0E4_0000, 0xA0E4_0000];
    let alpha = [1, 0x8008_0000, 0xB0FF_0000];
    let share = [3, 0x800F_0001, 0xA0E4_0000, 0xB0E4_0000];
    let scale = [5, 0x800F_0000, 0xA0E4_0001, 0x80E4_0001];
    let sum = [2, 0x800F_0000, 0xB0E4_0000, 0x80E4_0000];
    assert!(sound(&[&define, &TEX, &gray, &alpha]));
    assert!(sound(&[&define, &TEX, &share, &scale, &sum, &alpha]));
    assert!(sound(&[&TEX, &COPY]));
    let broken: [&[&[u32]]; 17] = [
        &[],                                              // 答えを書かない
        &[&define, &TEX, &gray],                          // アルファを書かない
        &[&COPY],                                         // 標本していない t0 を読む
        &[&TEX, &scale, &COPY],                           // 書いていない r1 を読む
        &[&TEX, &TEX, &COPY],                             // 同じ標本を二度
        &[&[0x42, 0xB00F_0001], &TEX, &COPY],             // 標本の順
        &[&TEX, &COPY, &[0x42, 0xB00F_0001]],             // 算術の後の標本
        &[&TEX, &define, &COPY],                          // 標本の後の def
        &[&define, &define, &TEX, &COPY],                 // 二度目の def
        &[&[0x42, 0xB00F_0004], &COPY],                   // 無い t4
        &[&TEX, &[1, 0x800F_0002, 0xB0E4_0000], &COPY],   // 無い r2
        &[&TEX, &[1, 0x800F_0000, 0xA0E4_0008], &COPY],   // 無い c8
        &[&TEX, &[1, 0x801F_0000, 0xB0E4_0000], &COPY],   // 修飾した書く先
        &[&TEX, &[1, 0x800F_0000, 0xB1E4_0000], &COPY],   // 修飾した元
        &[&TEX, &[8, 0x8008_0000, 0xB0E4_0000, 0xB0E4_0000], &COPY], // アルファだけの dp3
        &[&TEX, &[0x4000_0001, 0x800F_0000, 0xB0E4_0000]], // 組にした命令
        &[&TEX, &COPY, &COPY, &COPY, &COPY, &COPY, &COPY, &COPY, &COPY, &COPY], // 九つの算術
    ];
    for (index, body) in broken.iter().enumerate() {
        assert!(!sound(body), "崩した列 {index}");
    }
}
