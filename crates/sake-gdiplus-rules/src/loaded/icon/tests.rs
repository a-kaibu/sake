use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn each_entry_stands_alone(bodies in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..12), 1..4)) {
        let mut data = vec![0, 0, 1, 0];
        data.extend(u16::try_from(bodies.len()).unwrap_or(0).to_le_bytes());
        let mut at = 6_usize.saturating_add(bodies.len().saturating_mul(16));
        for body in &bodies {
            data.extend([4, 4, 0, 0, 1, 0, 32, 0]);
            data.extend(u32::try_from(body.len()).unwrap_or(0).to_le_bytes());
            data.extend(u32::try_from(at).unwrap_or(0).to_le_bytes());
            at = at.saturating_add(body.len());
        }
        for body in &bodies {
            data.extend_from_slice(body);
        }
        let made = entries(&data).and_then(Result::ok).ok_or_else(|| TestCaseError::fail("読めない"))?;
        prop_assert_eq!(made.len(), bodies.len());
        for (one, body) in made.iter().zip(&bodies) {
            prop_assert_eq!(one.get(22..), Some(body.as_slice()));
        }
    }
}
