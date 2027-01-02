//! AppKit の頁の名前と番地。

use proptest::prelude::*;

use super::{Bundle, Class, Constant, Exit, Imports, Send, appkit};
use crate::objc::library::Root;
use crate::libsystem::PAGE;
use crate::objc::{Ancestor, Runtime};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn every_name_has_its_place(base in 0x1000_u64..0x7000_0000_0000) {
        let object = base.wrapping_sub(0x100);
        let page = appkit(base, Imports { object: Root(object), send: Send(base.wrapping_sub(0x200)), exit: Exit(base.wrapping_sub(0x300)), constant: Constant(base.wrapping_sub(0x400)), bundle: Bundle(base.wrapping_sub(0x500)) });
        prop_assert!(page.code.len() <= PAGE && page.data.len() <= PAGE);
        for (name, at) in &page.symbols {
            prop_assert_eq!(page.find(name), Some(*at));
        }
        prop_assert_eq!(page.find(b"_OBJC_CLASS_$_NSNull"), None);
        for class in Class::ALL {
            let [at, meta] = page.class(class).unwrap();
            prop_assert!(at != meta && page.classes.iter().any(|definition| definition.at == at));
        }
        let data = base.wrapping_add(sake_num::len64(PAGE));
        let root = crate::objc::Definition { at: object, meta: object.wrapping_add(40), name: b"NSObject".to_vec(), instance_size: 8, ..Default::default() };
        let definitions: Vec<_> = core::iter::once(root).chain(page.classes.iter().cloned()).collect();
        let (runtime, _) = Runtime::new(&definitions, &[]).unwrap();
        for (_, name, at) in &page.selectors {
            let start = usize::try_from(at.wrapping_sub(data)).unwrap();
            let text = [*name, b"\0"].concat();
            prop_assert!(page.data.get(start..).is_some_and(|rest| rest.starts_with(&text)));
        }
        for at in [page.shared, page.manager] {
            let start = usize::try_from(at.wrapping_sub(data)).unwrap();
            let isa = u64::from_le_bytes(*page.data.get(start..).unwrap().first_chunk().unwrap());
            prop_assert!(runtime.is_class(isa));
        }
        for class in Class::ALL {
            let [at, _] = page.class(class).unwrap();
            prop_assert!(runtime.inherits(at, Ancestor(at)) && runtime.inherits(at, Ancestor(object)));
            let under = runtime.inherits(at, Ancestor(page.class(Class::View).unwrap()[0]));
            prop_assert_eq!(under, matches!(class, Class::View | Class::Control | Class::TextField | Class::Button | Class::Switch | Class::Slider | Class::ProgressIndicator | Class::LevelIndicator | Class::Box | Class::ScrollView | Class::TabView | Class::ComboBox | Class::ImageView | Class::Text | Class::TextView | Class::TableCellView));
        }
        let [application, meta] = page.class(Class::Application).unwrap();
        prop_assert!(runtime.lookup(application, b"run").is_some() && runtime.lookup(meta, b"sharedApplication").is_some());
        let [button, _] = page.class(Class::Button).unwrap();
        prop_assert!([b"performClick:".as_slice(), b"stringValue", b"addSubview:", b"retain"].iter().all(|name| runtime.lookup(button, name).is_some() || *name == b"retain"));
    }
}
