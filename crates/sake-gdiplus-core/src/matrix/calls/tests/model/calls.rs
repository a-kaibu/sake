//! 呼び出し一つの引数と、関数とモデルへの当て方。

use super::*;
use sake_winapi::portable::HandleOut;

/// 呼び出し一つ。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Call {
    Create(Place),
    Create2([u32; 6], Place),
    Create3(Place, Place, Place),
    Create3I(Place, Place, Place),
    Clone(Which, Place),
    Delete(Which),
    Set(Which, [u32; 6]),
    Get(Which, Place),
    Multiply(Which, Which, u32),
    Translate(Which, [u32; 2], u32),
    Scale(Which, [u32; 2], u32),
    Shear(Which, [u32; 2], u32),
    Rotate(Which, u32, u32),
    Invert(Which),
    Transform(Which, Place, i32),
    TransformI(Which, Place, i32),
    Vector(Which, Place, i32),
    VectorI(Which, Place, i32),
    Invertible(Which, Place),
    Identity(Which, Place),
    Equal(Which, Which, Place),
}

/// REAL のビット。恒等・逆の無い行列・移動が混ざる値。
fn real() -> impl Strategy<Value = u32> {
    prop_oneof![
        prop::sample::select(vec![0.0_f32, 1.0, 1.0, -1.0, 2.0, 0.5, 90.0, f32::NAN, f32::INFINITY, 3.0e9]).prop_map(f32::to_bits),
        any::<u32>(),
    ]
}

fn count() -> impl Strategy<Value = i32> {
    prop_oneof![8 => -1_i32..6, 1 => Just(40), 1 => prop::sample::select(vec![i32::MIN, i32::MAX])]
}

pub(crate) fn call() -> impl Strategy<Value = Call> {
    let six = || prop::array::uniform6(real());
    let two = || prop::array::uniform2(real());
    let order = || 0_u32..3;
    let create = prop_oneof![
        place().prop_map(Call::Create),
        (six(), place()).prop_map(|(m, out)| Call::Create2(m, out)),
        (place(), place(), place()).prop_map(|(a, b, c)| Call::Create3(a, b, c)),
        (place(), place(), place()).prop_map(|(a, b, c)| Call::Create3I(a, b, c)),
        (which(), place()).prop_map(|(m, out)| Call::Clone(m, out)),
        which().prop_map(Call::Delete),
    ];
    let change = prop_oneof![
        (which(), six()).prop_map(|(m, v)| Call::Set(m, v)),
        (which(), which(), order()).prop_map(|(a, b, o)| Call::Multiply(a, b, o)),
        (which(), two(), order()).prop_map(|(m, v, o)| Call::Translate(m, v, o)),
        (which(), two(), order()).prop_map(|(m, v, o)| Call::Scale(m, v, o)),
        (which(), two(), order()).prop_map(|(m, v, o)| Call::Shear(m, v, o)),
        (which(), real(), order()).prop_map(|(m, v, o)| Call::Rotate(m, v, o)),
        which().prop_map(Call::Invert),
    ];
    let ask = prop_oneof![
        (which(), place()).prop_map(|(m, out)| Call::Get(m, out)),
        (which(), place(), count()).prop_map(|(m, at, n)| Call::Transform(m, at, n)),
        (which(), place(), count()).prop_map(|(m, at, n)| Call::TransformI(m, at, n)),
        (which(), place(), count()).prop_map(|(m, at, n)| Call::Vector(m, at, n)),
        (which(), place(), count()).prop_map(|(m, at, n)| Call::VectorI(m, at, n)),
        (which(), place()).prop_map(|(m, out)| Call::Invertible(m, out)),
        (which(), place()).prop_map(|(m, out)| Call::Identity(m, out)),
        (which(), which(), place()).prop_map(|(a, b, out)| Call::Equal(a, b, out)),
        // 同じポインタは NaN を持つ行列でも等しい。
        (which(), place()).prop_map(|(a, out)| Call::Equal(a, a, out)),
    ];
    prop_oneof![2 => create, 2 => change, 3 => ask]
}

fn reals<const N: usize>(bits: [u32; N]) -> [Real; N] {
    bits.map(Real::from_bits)
}

impl Call {
    /// 関数を呼ぶ。
    pub(crate) fn make(&self, state: State<'_>, model: &Model) -> Result<Answer, Halt> {
        let handle = |which| model.handle(which);
        let number = |count: i32| DataLength(count.cast_unsigned());
        match *self {
            Call::Create(out) => create_matrix(state, (HandleOut::narrow(out.va()),)),
            Call::Create2(m, out) => {
                let [a, b, c, d, e, f] = reals(m);
                create_matrix2(state, (a, b, c, d, e, f, HandleOut::narrow(out.va())))
            }
            Call::Create3(a, b, c) => create_matrix3(state, (a.va(), b.va(), HandleOut::narrow(c.va()))),
            Call::Create3I(a, b, c) => create_matrix3i(state, (a.va(), b.va(), HandleOut::narrow(c.va()))),
            Call::Clone(m, out) => clone_matrix(state, (handle(m), HandleOut::narrow(out.va()))),
            Call::Delete(m) => delete_matrix(state, (handle(m),)),
            Call::Set(m, v) => {
                let [a, b, c, d, e, f] = reals(v);
                set_matrix_elements(state, (handle(m), a, b, c, d, e, f))
            }
            Call::Get(m, out) => get_matrix_elements(state, (handle(m), out.va())),
            Call::Multiply(m, by, order) => multiply_matrix(state, (handle(m), handle(by), EnumNumber(order))),
            Call::Translate(m, v, order) => {
                let [x, y] = reals(v);
                translate_matrix(state, (handle(m), x, y, EnumNumber(order)))
            }
            Call::Scale(m, v, order) => {
                let [x, y] = reals(v);
                scale_matrix(state, (handle(m), x, y, EnumNumber(order)))
            }
            Call::Shear(m, v, order) => {
                let [x, y] = reals(v);
                shear_matrix(state, (handle(m), x, y, EnumNumber(order)))
            }
            Call::Rotate(m, degrees, order) => rotate_matrix(state, (handle(m), Real::from_bits(degrees), EnumNumber(order))),
            Call::Invert(m) => invert_matrix(state, (handle(m),)),
            Call::Transform(m, at, n) => transform_matrix_points(state, (handle(m), at.va(), number(n))),
            Call::TransformI(m, at, n) => transform_matrix_points_i(state, (handle(m), at.va(), number(n))),
            Call::Vector(m, at, n) => vector_transform_matrix_points(state, (handle(m), at.va(), number(n))),
            Call::VectorI(m, at, n) => vector_transform_matrix_points_i(state, (handle(m), at.va(), number(n))),
            Call::Invertible(m, out) => is_matrix_invertible(state, (handle(m), out.va())),
            Call::Identity(m, out) => is_matrix_identity(state, (handle(m), out.va())),
            Call::Equal(a, b, out) => is_matrix_equal(state, (handle(a), handle(b), out.va())),
        }
    }
}

impl Model {
    /// モデルに当てる。
    pub(crate) fn apply(&mut self, call: &Call) -> Result<Answer, Halt> {
        match *call {
            Call::Create(out) => self.create(Matrix::IDENTITY, out.va()),
            Call::Create2(m, out) => self.create(Matrix::of(reals(m)), out.va()),
            Call::Create3(a, b, c) => self.onto([a.va(), b.va(), c.va()], Real::from_bits),
            Call::Create3I(a, b, c) => self.onto([a.va(), b.va(), c.va()], whole),
            Call::Clone(m, out) => {
                if out.va().get() == 0 {
                    return status(Status::InvalidParameter);
                }
                match self.find(self.handle(m)) {
                    Ok(matrix) => self.hand(matrix, out.va()),
                    Err(answer) => answer,
                }
            }
            Call::Delete(m) => {
                let handle = self.handle(m);
                match self.find(handle) {
                    Ok(_) => {
                        self.matrices.remove(&handle.0);
                        status(Status::Ok)
                    }
                    Err(answer) => answer,
                }
            }
            Call::Set(m, v) => self.set(self.handle(m), Matrix::of(reals(v))),
            Call::Get(m, out) => {
                if out.va().get() == 0 {
                    return status(Status::InvalidParameter);
                }
                match self.find(self.handle(m)) {
                    Ok(matrix) => {
                        let words = matrix.elements().map(|element| element.bits().to_le_bytes());
                        self.put(out.va(), words.as_flattened())?;
                        status(Status::Ok)
                    }
                    Err(answer) => answer,
                }
            }
            Call::Multiply(m, by, order) => {
                let (handle, by) = (self.handle(m), self.handle(by));
                let factor = match self.find(by) {
                    Ok(factor) => factor,
                    Err(answer) => return answer,
                };
                if handle == by {
                    return status(Status::ObjectBusy);
                }
                self.change(handle, order, |matrix, order| matrix.multiplied(&factor, order))
            }
            Call::Translate(m, v, order) => {
                let [x, y] = reals(v);
                self.change(self.handle(m), order, |matrix, order| matrix.translated(x, y, order))
            }
            Call::Scale(m, v, order) => {
                let [x, y] = reals(v);
                self.change(self.handle(m), order, |matrix, order| matrix.scaled(x, y, order))
            }
            Call::Shear(m, v, order) => {
                let [x, y] = reals(v);
                self.change(self.handle(m), order, |matrix, order| matrix.sheared(x, y, order))
            }
            Call::Rotate(m, degrees, order) => {
                self.change(self.handle(m), order, |matrix, order| matrix.rotated(Real::from_bits(degrees), order))
            }
            Call::Invert(m) => {
                let handle = self.handle(m);
                match self.find(handle) {
                    Ok(matrix) => match matrix.inverted() {
                        Some(inverse) => self.set(handle, inverse),
                        None => status(Status::InvalidParameter),
                    },
                    Err(answer) => answer,
                }
            }
            Call::Transform(m, at, n) => self.points(self.handle(m), at.va(), n, Matrix::point),
            Call::Vector(m, at, n) => self.points(self.handle(m), at.va(), n, Matrix::vector),
            Call::TransformI(m, at, n) => match usize::try_from(n) {
                Ok(count) => self.whole_points(self.handle(m), at.va(), count, Matrix::point),
                Err(_) => status(Status::OutOfMemory),
            },
            Call::VectorI(m, at, n) => {
                let handle = self.handle(m);
                match usize::try_from(n) {
                    Ok(count) if handle.0 != 0 && at.va().get() != 0 => self.whole_points(handle, at.va(), count, Matrix::vector),
                    _ => status(Status::InvalidParameter),
                }
            }
            Call::Invertible(m, out) => self.tell(self.handle(m), out.va(), |matrix| matrix.inverted().is_some()),
            Call::Identity(m, out) => self.tell(self.handle(m), out.va(), Matrix::is_identity),
            Call::Equal(a, b, out) => {
                let (handle, other) = (self.handle(a), self.handle(b));
                let against = match self.find(other) {
                    Ok(against) => against,
                    Err(answer) => return answer,
                };
                self.tell(handle, out.va(), |matrix| handle == other || matrix.equals(&against))
            }
        }
    }
}
