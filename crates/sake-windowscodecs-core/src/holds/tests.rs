//! 源に足す参照の数の性質。Windows で測った数の表 (guest/wicscaler.golden) と比べる。

use super::Kind;

/// 行はビットマップ・切り抜き・ほかの順。列は形式や縦横がそのままのときと、変わるとき。
#[test]
fn references_match_the_measured_table() {
    let kinds = [Kind::Bitmap, Kind::Clipper, Kind::Filter];
    let table = |holds: fn(Kind, bool) -> usize| kinds.map(|kind| [holds(kind, false), holds(kind, true)]);
    assert_eq!(table(Kind::converter_holds), [[3, 4], [3, 3], [3, 3]]);
    assert_eq!(table(Kind::turner_holds), [[1, 2], [1, 1], [2, 2]]);
    assert_eq!(table(Kind::scaler_holds), [[2, 4], [2, 3], [3, 4]]);
}
