//! 形の間の変換。
use super::*;

/// 型 `from` の値を型 `to` に変えられるか。
///
/// # 契約
/// - 後: 型 `from` の値を型 `to` に変えられるか @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Type, &Type) -> Fit)]
pub(crate) fn convert(from: &Type, to: &Type) -> Fit {
    if let Some(fit) = crate::method::upward(from, to) {
        return fit;
    }
    match (&from.kind, &to.kind) {
        (Kind::Number(own), Kind::Number(wanted)) => fit(own.shape, wanted.shape),
        (Kind::Object(own), Kind::Object(wanted)) => {
            if own.class.accepts(wanted.class) && own.element == wanted.element {
                Fit::Fits { cut: false }
            } else {
                Fit::Never
            }
        }
        (Kind::Null, Kind::Object(_)) | (Kind::Text, Kind::Text) | (Kind::Void, Kind::Void) => Fit::Fits { cut: false },
        (Kind::Struct(_) | Kind::Array(..), Kind::Struct(_) | Kind::Array(..)) => {
            if from.kind == to.kind || leaves(from) == leaves(to) { Fit::Fits { cut: false } } else { gather(from, to) }
        }
        (Kind::Number(own), Kind::Struct(_) | Kind::Array(..)) => {
            if single(own.shape) {
                if parts(to).iter().all(Option::is_some) { Fit::Explicit } else { Fit::Never }
            } else if matches!(own.shape, Shape::Matrix(..)) {
                Fit::Never
            } else {
                gather(from, to)
            }
        }
        (Kind::Struct(_) | Kind::Array(..), Kind::Number(_) | Kind::Object(_)) | (Kind::Object(_), Kind::Struct(_) | Kind::Array(..)) => {
            gather(from, to)
        }
        (Kind::Void | Kind::Null | Kind::Text | Kind::Number(_) | Kind::Object(_) | Kind::Struct(_) | Kind::Array(..), _) => Fit::Never,
    }
}
