use super::{Made, Matrix, Shape};

const STRETCHED: Matrix = Matrix([[2.0, 0.0, 0.0, 0.0], [0.0, 4.0, 0.0, 0.0], [0.0, 0.0, 8.0, 0.0], [1.0, 2.0, 3.0, 1.0]]);
const QUARTER: Matrix = Matrix([[0.0, 2.0, 0.0, 0.0], [-2.0, 0.0, 0.0, 0.0], [0.0, 0.0, 2.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

#[test]
fn made_kinds_accumulate() {
    assert_eq!(Made::ROTATION.with(Made::SINGULAR).without(Made::SINGULAR), Made::ROTATION);
    assert_eq!(Matrix::shaped(Made::NONE), Shape::Identity);
    assert_eq!(Matrix::shaped(Made::TRANSLATION.with(Made::UNIFORM_SCALE)), Shape::Unturned);
    assert_eq!(Matrix::shaped(Made::TRANSLATION.with(Made::ROTATION)), Shape::Affine);
    assert_eq!(Matrix::shaped(Made::ROTATION.with(Made::PERSPECTIVE)), Shape::General);
}

#[test]
fn analysis_reads_the_entries() {
    assert_eq!(Matrix::IDENTITY.analysed(), (Shape::Identity, Made::NONE));
    assert_eq!(STRETCHED.analysed(), (Shape::Unturned, Made::TRANSLATION.with(Made::GENERAL_SCALE)));
    // 伸ばした回転は、二つの列の外積が三つ目と違うのでゆがみに数える。
    assert_eq!(QUARTER.analysed(), (Shape::Affine, Made::UNIFORM_SCALE.with(Made::GENERAL_3D)));
    let bent = Matrix([[1.0, 0.0, 0.0, 0.5], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
    assert_eq!(bent.analysed(), (Shape::General, Made::GENERAL));
}

#[test]
fn inverses_follow_the_shape() {
    let diagonal = Matrix([[0.5, 0.0, 0.0, 0.0], [0.0, 0.25, 0.0, 0.0], [0.0, 0.0, 0.125, 0.0], [0.0, 0.0, 0.0, 1.0]]);
    assert_eq!(STRETCHED.inverse_by_pack(Shape::Unturned, Made::GENERAL_SCALE), Some(diagonal));
    let shifted = Matrix([[0.5, 0.0, 0.0, -0.5], [0.0, 0.25, 0.0, -0.5], [0.0, 0.0, 0.125, -0.375], [0.0, 0.0, 0.0, 1.0]]);
    assert_eq!(STRETCHED.inverse_by_pack(Shape::Unturned, Made::TRANSLATION.with(Made::GENERAL_SCALE)), Some(shifted));
    let turned = Matrix([[0.0, 0.5, 0.0, 0.0], [-0.5, 0.0, 0.0, 0.0], [0.0, 0.0, 0.5, 0.0], [0.0, 0.0, 0.0, 1.0]]);
    assert_eq!(QUARTER.inverse_by_pack(Shape::Affine, Made::ROTATION.with(Made::UNIFORM_SCALE)), Some(turned));
    assert_eq!(QUARTER.inverse_by_pack(Shape::Affine, Made::ROTATION.with(Made::GENERAL_SCALE)), Some(turned));
    assert_eq!(Matrix([[0.0; 4]; 4]).inverse_by_pack(Shape::Unturned, Made::GENERAL_SCALE), None);
}
