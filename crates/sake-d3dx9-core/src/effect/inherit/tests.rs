use proptest::prelude::*;

use crate::effect::{Compiled, Parameter, Pass, Shader, Table, Technique};

/// 一つの葉の形。
#[derive(Clone, Copy, Debug)]
enum Leaf {
    Vector(u32),
    Matrix(u32, u32),
}

fn leaf() -> impl Strategy<Value = Leaf> {
    prop_oneof![(1u32..=4).prop_map(Leaf::Vector), (1u32..=4, 1u32..=4).prop_map(|(rows, columns)| Leaf::Matrix(rows, columns))]
}

/// `leaves` を並べた構造体一つの効果。値の語の番号は 0 から。
fn structure(leaves: &[Leaf]) -> Table {
    let mut at = 0;
    let mut parameters = vec![Parameter::default()];
    for &leaf in leaves {
        let (class, rows, columns) = match leaf {
            Leaf::Vector(columns) => (1, 1, columns),
            Leaf::Matrix(rows, columns) => (2, rows, columns),
        };
        let words = rows.saturating_mul(columns);
        parameters.push(Parameter { class, kind: 3, rows, columns, at, bytes: words.saturating_mul(4), ..Parameter::default() });
        at = at.saturating_add(words);
    }
    let children: Vec<u32> = (1..=leaves.len()).map(|index| u32::try_from(index).unwrap()).collect();
    parameters[0] = Parameter { class: 5, members: children.len().try_into().unwrap(), children, bytes: at.saturating_mul(4), ..Parameter::default() };
    Table { parameters, top: vec![0], ..Table::default() }
}

/// レジスターに並べた形を語の列にして作る別の道。各欄は値の語の番号か、すき間。
fn image(leaves: &[Leaf]) -> Vec<Option<u32>> {
    let mut image = Vec::new();
    let mut word = 0_u32;
    for &leaf in leaves {
        match leaf {
            Leaf::Vector(columns) => {
                image.extend((0..4).map(|lane| (lane < columns).then(|| word.saturating_add(lane))));
                word = word.saturating_add(columns);
            }
            Leaf::Matrix(rows, columns) => {
                for column in 0..4 {
                    image.extend((0..4).map(|row| (row < rows && column < columns).then(|| word.saturating_add(row.saturating_mul(columns)).saturating_add(column))));
                }
                word = word.saturating_add(rows.saturating_mul(columns));
            }
        }
    }
    image
}

/// `leaves` の構造体の複製が引き継ぐ語の番号。
fn copied(leaves: &[Leaf]) -> Vec<u32> {
    let table = structure(leaves);
    let held: Vec<u32> = (0..table.parameters[0].bytes / 4).collect();
    let mut found: Vec<u32> = table.inherited(&held).iter().map(|inherited| inherited.word).collect();
    found.sort_unstable();
    found
}

#[test]
fn measured_shapes_keep_the_measured_words() {
    let scalar = Leaf::Vector(1);
    // float a[5]、float3 d[3]、float3x3 l、float3x4 n3、float3x3 m[2] (guest/d3dxfxclone.golden)。
    assert_eq!(copied(&[scalar; 5]), [0, 1]);
    assert_eq!(copied(&[Leaf::Vector(3); 3]), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(copied(&[Leaf::Matrix(3, 3)]), [0, 1, 2, 3, 4, 6, 7]);
    assert_eq!(copied(&[Leaf::Matrix(3, 4)]), [0, 1, 2, 4, 5, 6, 8, 9, 10]);
    assert_eq!(copied(&[Leaf::Matrix(3, 3); 2]), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12]);
}

proptest! {
    #[test]
    fn every_shader_is_referenced_once(passes in proptest::collection::vec((0u32..4, 0u32..4), 0..5)) {
        let passes: Vec<Pass> = passes.iter().map(|&(vertex, pixel)| Pass { vertex: Shader::Code(vertex), pixel: Shader::Code(pixel), ..Pass::default() }).collect();
        let mut expected = Vec::new();
        for pass in &passes {
            for shader in [&pass.vertex, &pass.pixel] {
                if let Shader::Code(number) = *shader && !expected.contains(&number) {
                    expected.push(number);
                }
            }
        }
        for number in 0..4 {
            if !expected.contains(&number) {
                expected.push(number);
            }
        }
        let shaders = vec![Compiled::default(); 4];
        let table = Table { shaders, techniques: vec![Technique { passes, ..Technique::default() }], ..Table::default() };
        prop_assert_eq!(table.referenced(), expected);
    }

    #[test]
    fn the_copy_is_the_front_of_the_register_image(leaves in proptest::collection::vec(leaf(), 1..8)) {
        let total = usize::try_from(structure(&leaves).parameters[0].bytes / 4).unwrap();
        let mut expected: Vec<u32> = image(&leaves).into_iter().take(total).flatten().collect();
        expected.sort_unstable();
        prop_assert_eq!(copied(&leaves), expected);
    }
}
