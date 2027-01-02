//! 書いた値を両方の形から読み戻す。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Broken, Value, parse};
use crate::calendar;

mod writing;

fn value() -> impl Strategy<Value = Value> {
    let text = "[^\r\u{0}-\u{8}\u{b}\u{c}\u{e}-\u{1f}]{0,20}";
    let leaf = prop_oneof![
        text.prop_map(Value::String),
        any::<i64>().prop_map(Value::Integer),
        any::<i32>().prop_map(|real| Value::Real(f64::from(real).to_bits())),
        any::<bool>().prop_map(Value::Bool),
        proptest::collection::vec(any::<u8>(), 0..40).prop_map(Value::Data),
        any::<i32>().prop_map(|seconds| Value::Date(f64::from(seconds / 2).to_bits())),
    ];
    leaf.prop_recursive(3, 40, 20, move |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..18).prop_map(Value::Array),
            proptest::collection::vec((text, inner), 0..6).prop_map(|pairs| Value::Dictionary(pairs.into_iter().collect::<BTreeMap<_, _>>())),
        ]
    })
}

proptest! {
    #[test]
    fn both_forms_give_the_written_value(value in value()) {
        prop_assert_eq!(parse(&writing::xml(&value)), Ok(value.clone()));
        prop_assert_eq!(parse(&writing::binary(&value)), Ok(value));
    }

    #[test]
    fn any_bytes_are_answered(value in value(), noise in proptest::collection::vec(any::<u8>(), 0..80), at in any::<prop::sample::Index>(), byte in any::<u8>(), binary in any::<bool>()) {
        drop(parse(&noise));
        drop(parse(&[b"bplist00".as_slice(), &noise].concat()));
        let mut written = if binary { writing::binary(&value) } else { writing::xml(&value) };
        let at = at.index(written.len());
        if let Some(changed) = written.get_mut(at) {
            *changed = byte;
        }
        drop(parse(&written));
        written.truncate(at);
        prop_assert!(parse(&written).is_err() || !binary);
    }
}

/// Xcode が建てた `.app` の `Info.plist` の形。
#[test]
fn an_information_list_is_read() {
    let text = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n\t<key>NSMainNibFile</key>\n\t<!-- the nib -->\n\t<string>Main&#x4D;enu</string>\n\t<key>LSRequiresCarbon</key>\n\t<false/>\n</dict>\n</plist>\n";
    let held = [("NSMainNibFile".to_owned(), Value::String("MainMenu".to_owned())), ("LSRequiresCarbon".to_owned(), Value::Bool(false))].into_iter().collect::<BTreeMap<_, _>>();
    assert_eq!(parse(text), Ok(Value::Dictionary(held)));
}

/// 自分を指す並びと、何度も指して膨らむ並びは拒む。
#[test]
fn a_list_that_does_not_end_is_refused() {
    // 物 0: 並び [0]
    let mut own = b"bplist00\xA1\x00\x08".to_vec();
    own.extend([0, 0, 0, 0, 0, 0, 1, 1]);
    for number in [1u64, 0, 10] {
        own.extend(number.to_be_bytes());
    }
    assert_eq!(parse(&own), Err(Broken::Shape));
}

/// 番地の表が末尾の 32 バイトに続かないものは拒む (書いた物の途中で切れた残りが、偶然に末尾の形をしていても)。
#[test]
fn a_table_that_does_not_reach_the_end_is_refused() {
    let whole = writing::binary(&Value::Bool(true));
    assert_eq!(parse(&whole), Ok(Value::Bool(true)));
    let mut gapped = whole.clone();
    gapped.insert(whole.len() - 32, 0);
    assert_eq!(parse(&gapped), Err(Broken::Shape));
}

/// 日時は 2001 年の始まりからの秒。
#[test]
fn a_date_counts_from_2001() {
    assert_eq!(parse(b"<date>2001-01-02T00:00:01Z</date>"), Ok(Value::Date(86401f64.to_bits())));
    assert_eq!(calendar::broken_down(978_307_200).map(|tm| (tm.year, tm.month, tm.day)), Some((101, 0, 1)));
}

proptest! {
    /// 物の番号はバイナリの形だけにある。
    #[test]
    fn an_object_number_reads_back(at in any::<u64>()) {
        let value = Value::Array(vec![Value::Uid(at)]);
        prop_assert_eq!(parse(&writing::binary(&value)), Ok(value));
    }
}
