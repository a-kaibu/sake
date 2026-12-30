//! シェーダと頂点の並びを作る方法の性質の試験。

use proptest::prelude::*;

use super::super::testing::{OUT, THIS, a_device, memory, table, words as written};
use super::*;

proptest! {
    #[test]
    fn no_code_makes_no_shader(size in 0u32..4, linkage in Just(0u32)) {
        let objects = table(a_device());
        let mut memory = memory(0);
        let creating = Creating { objects: &objects, guest: Guest::sole(&mut memory) };
        let done = CreatePixelShader::start(creating, (ComObject(THIS), Va::new(0), DataLength(size), ComObject(linkage), Va::new(OUT)));
        let declined = matches!(done, Ok(Step::Done(_)));
        prop_assert!(declined);
        prop_assert_eq!(written(&memory), vec![0]);
        let creating = Creating { objects: &objects, guest: Guest::sole(&mut memory) };
        let laid = CreateInputLayout::start(creating, (ComObject(THIS), Va::new(0), DataLength(0), Va::new(0), DataLength(size), Va::new(OUT)));
        let declined = matches!(laid, Ok(Step::Done(_)));
        prop_assert!(declined);
    }
}
