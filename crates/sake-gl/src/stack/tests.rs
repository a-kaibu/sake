use proptest::prelude::*;

use super::Stack;
use crate::error::GlError;
use crate::matrix::Matrix;

fn scale(by: f32) -> Matrix {
    Matrix::IDENTITY.scaled(by, by, by)
}

#[test]
fn stacks_hold_their_depth() {
    let mut stack = Stack::<3>::default();
    assert_eq!(stack.pop(), Err(GlError::StackUnderflow));
    let moved = Matrix::translation(1.0, 2.0, 3.0);
    stack.push().unwrap();
    stack.load(moved);
    stack.push().unwrap();
    assert_eq!((stack.push(), stack.depth(), stack.top()), (Err(GlError::StackOverflow), 3, moved));
    stack.pop().unwrap();
    stack.pop().unwrap();
    assert_eq!((stack.depth(), stack.top()), (1, Matrix::IDENTITY));
}

/// guest/glcalc.c の stale と同じ順。
#[test]
fn singular_matrices_keep_the_last_inverse() {
    let mut stack = Stack::<4>::default();
    stack.load(scale(2.0));
    assert_eq!(stack.inverse_transposed(false), scale(0.5));
    stack.load(scale(0.0));
    assert_eq!(stack.inverse_transposed(false), scale(0.5));
    stack.reset();
    // 使わなかった行列の逆は作られない。
    stack.load(scale(4.0));
    stack.load(scale(0.0));
    assert_eq!(stack.inverse_transposed(false), Matrix::IDENTITY);
    stack.load(scale(16.0));
    assert_eq!(stack.inverse_transposed(false), scale(0.0625));
    stack.push().unwrap();
    stack.load(scale(0.0));
    assert_eq!(stack.inverse_transposed(false), scale(0.0625));
    stack.load(scale(4.0));
    assert_eq!(stack.inverse_transposed(false), scale(0.25));
    stack.pop().unwrap();
    stack.load(scale(0.0));
    assert_eq!(stack.inverse_transposed(false), scale(0.0625));
}

#[derive(Clone, Copy, Debug)]
enum Call {
    Push,
    Pop,
    /// 2 の `by` 乗の伸縮を置く。`None` は逆の無い行列。
    Load(Option<i8>),
    Reset,
    Inverse,
}

fn calls() -> impl Strategy<Value = Vec<Call>> {
    let call = prop_oneof![
        Just(Call::Push),
        Just(Call::Pop),
        proptest::option::weighted(0.6, -4..=4i8).prop_map(Call::Load),
        Just(Call::Reset),
        Just(Call::Inverse),
    ];
    proptest::collection::vec(call, 0..60)
}

/// 積み場の一つの行列の模型: 伸縮の指数と、最後に作った逆の指数。
#[derive(Clone, Copy, Debug)]
struct Slot {
    by: Option<i8>,
    inverse: i8,
    changed: bool,
}

const UNIT: Slot = Slot { by: Some(0), inverse: 0, changed: false };

fn power(by: Option<i8>) -> Matrix {
    // 単精度の指数の欄で 2 の冪を作る。
    scale(by.map_or(0.0, |by| f32::from_bits(u32::from(127u8.saturating_add_signed(by)) << 23)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn stacks_follow_a_list_of_matrices(calls in calls()) {
        let mut stack = Stack::<4>::default();
        let mut model = vec![UNIT];
        for call in calls {
            let top = model.len().saturating_sub(1);
            match call {
                Call::Push if model.len() == 4 => prop_assert_eq!(stack.push(), Err(GlError::StackOverflow)),
                Call::Push => {
                    prop_assert_eq!(stack.push(), Ok(()));
                    model.push(model[top]);
                }
                Call::Pop if model.len() == 1 => prop_assert_eq!(stack.pop(), Err(GlError::StackUnderflow)),
                Call::Pop => {
                    prop_assert_eq!(stack.pop(), Ok(()));
                    model.pop();
                }
                Call::Load(by) => {
                    stack.load(power(by));
                    model[top] = Slot { by, changed: true, ..model[top] };
                }
                Call::Reset => {
                    stack.reset();
                    model[top] = UNIT;
                }
                Call::Inverse => {
                    let slot = &mut model[top];
                    if let (true, Some(by)) = (slot.changed, slot.by) {
                        slot.inverse = by.saturating_neg();
                    }
                    slot.changed = false;
                    prop_assert_eq!(stack.inverse_transposed(false), power(Some(slot.inverse)));
                }
            }
            let top = model.len().saturating_sub(1);
            prop_assert_eq!((stack.depth(), stack.top()), (model.len(), power(model[top].by)));
        }
    }
}

proptest::proptest! {
    #[test]
    fn made_kinds_outlive_the_identity(power in 0i8..8) {
        use crate::matrix::Made;
        // 2 の冪なら、長さの二乗で割っても丸めが出ない。
        let by = f32::from(1u16 << power);
        let mut stack: Stack<2> = Stack::default();
        stack.load(scale(2.0));
        stack.forget();
        stack.analyse();
        proptest::prop_assert_eq!(stack.normal_matrix().map(|made| made.0[0][0]), Some(0.5));
        // 単位行列にしても操作の種類は残る。
        stack.reset();
        stack.load(scale(by));
        stack.note(Made::ROTATION);
        stack.analyse();
        proptest::prop_assert_eq!(stack.normal_matrix().map(|made| made.0[0][0]), Some(1.0 / by));
    }
}

#[test]
fn singular_matrices_leave_the_general_shape() {
    use crate::matrix::Made;
    let mut stack: Stack<2> = Stack::default();
    stack.load(scale(0.0));
    stack.forget();
    stack.analyse();
    // 逆の無い行列の後は、回転だけを掛けても掃き出し法になり、単位行列の上の転置にならない。
    stack.reset();
    stack.load(Matrix::rotation(30.0, 1.0, 2.0, 3.0));
    stack.note(Made::ROTATION);
    assert_eq!(stack.inverse_transposed(true), stack.top().normal_matrix().unwrap());
}
