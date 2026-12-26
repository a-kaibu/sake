use super::{Compare, Keep, compare, keep};

#[test]
fn words_keep_the_numbers() {
    for word in 1..=8 {
        assert_eq!(Compare::of(word).map(compare), Some(word));
        assert_eq!(Keep::of(word).map(keep), Some(word));
    }
}
