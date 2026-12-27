use crate::open::*;

#[test]
fn every_disposition_has_one_meaning() {
    for value in 0..16 {
        let expected = match value {
            1 => Some((Create::New, false)),
            2 => Some((Create::IfMissing, true)),
            3 => Some((Create::Never, false)),
            4 => Some((Create::IfMissing, false)),
            5 => Some((Create::Never, true)),
            _ => None,
        };
        assert_eq!(disposition(value), expected, "{value}");
    }
}
