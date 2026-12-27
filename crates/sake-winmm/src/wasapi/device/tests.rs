use super::{E_INVALIDARG, E_NOTFOUND, ID, Property, named};
use crate::cases::WinmmCase;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 番号の文字列は、自分のものだけが終端を指す。
#[test]
fn only_the_own_id_names_an_endpoint() {
    assert_eq!(named(&units(ID), true), Ok(0));
    assert_eq!(named(&units(ID), false), Ok(E_NOTFOUND));
    assert_eq!(named(&units(&ID.replace("73616b65", "73616b66")), true), Ok(E_NOTFOUND));
    assert_eq!(named(&units("nobody"), true), Ok(E_INVALIDARG));
    assert_eq!(named(&units("{0.0.0}"), true), Err(WinmmCase::AudioEndpointName));
    assert_eq!(ID.len(), 0x37);
}

/// 全体の名前は、終端の説明の後に括弧の中の装置の名前。
#[test]
fn the_full_name_joins_the_description_and_the_adapter() {
    assert_eq!(Property::FullName.text(), format!("{} ({})", Property::Description.text(), Property::Adapter.text()));
}
