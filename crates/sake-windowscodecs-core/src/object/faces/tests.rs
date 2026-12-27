//! 面の答え方の性質。

use proptest::prelude::*;

use super::{IID_FACTORY, IID_IUNKNOWN, answering, wanted};
use crate::cases::WindowscodecsCase;
use crate::object::{Face, Object};
use crate::source::Objects;

proptest! {
    #[test]
    fn a_pointer_answers_its_own_face(addr in 1u32.., other in any::<u32>()) {
        let mut objects = Objects::default();
        objects.insert(Face::Factory, addr, Object::Factory);
        prop_assert_eq!(answering(&objects, addr, IID_FACTORY), Ok(Some(Face::Factory)));
        prop_assert_eq!(answering(&objects, addr, IID_IUNKNOWN), Ok(Some(Face::Factory)));
        prop_assert_eq!(wanted(Face::Palette, IID_IUNKNOWN), Ok(Some(Face::Unknown)));
        if other != addr {
            prop_assert_eq!(answering(&objects, other, IID_FACTORY), Err(WindowscodecsCase::NotWicObject));
        }
    }
}
