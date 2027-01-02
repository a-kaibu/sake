//! 片方の段だけの組。

use proptest::prelude::*;

use super::builds;
use crate::{Linked, Stage, link_alone, read};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// 片方の段だけの組の一様変数と属性は、その段の宣言して読むもの。
    #[test]
    fn a_stage_alone_lists_its_own_names(count in 1_usize..5, varying in any::<bool>()) {
        let names: Vec<String> = (0..count).map(|at| format!("held{at}")).collect();
        let declared = format!("uniform float {}; ", names.join(", "));
        let sum = names.join(" + ");
        let (kept, read_back) = if varying { ("varying float shade; ", "shade + ") } else { ("", "") };
        let wanted: Vec<Vec<u8>> = names.iter().map(|name| name.as_bytes().to_vec()).collect();
        let listed = |linked: &Linked| linked.uniforms.iter().map(|uniform| uniform.name.clone()).collect::<Vec<_>>();
        let vertex = format!("{declared}void main() {{ gl_Position = vec4({sum}); }}");
        let linked = link_alone(&read(Stage::Vertex, vertex.as_bytes()).unwrap()).unwrap();
        prop_assert_eq!(listed(&linked), wanted.clone());
        builds(&linked);
        let fragment = format!("{declared}{kept}void main() {{ gl_FragColor = vec4({read_back}{sum}); }}");
        let linked = link_alone(&read(Stage::Fragment, fragment.as_bytes()).unwrap()).unwrap();
        prop_assert_eq!(listed(&linked), wanted);
        prop_assert!(!linked.positioned);
        builds(&linked);
    }
}
