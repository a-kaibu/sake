//! 登録の表と、並びで数える小さな模型との比べ。

use proptest::prelude::*;

use super::{Command, Icons, Key};

fn command() -> impl Strategy<Value = Command> {
    prop_oneof![
        any::<bool>().prop_map(|window| Command::Add { window }),
        Just(Command::Touch),
        Just(Command::Delete),
        prop_oneof![Just(0_u32), Just(3), Just(4), 5_u32..20].prop_map(Command::Version),
    ]
}

fn key() -> impl Strategy<Value = Key> {
    prop_oneof![(0_u32..3, 0_u32..3).prop_map(|(window, id)| Key::Window(window, id)), (0_u8..3).prop_map(|byte| Key::Guid([byte; 16]))]
}

proptest! {
    #[test]
    fn prop_icons_behave_as_a_set(steps in proptest::collection::vec((command(), key()), 0..60)) {
        let mut icons = Icons::default();
        let mut model: Vec<Key> = Vec::new();
        for (command, key) in steps {
            let had = model.contains(&key);
            let want = match command {
                Command::Add { window } => {
                    let add = window && !had;
                    if add {
                        model.push(key);
                    }
                    add
                }
                Command::Delete => {
                    model.retain(|other| *other != key);
                    had
                }
                Command::Touch => had,
                Command::Version(version) => had && version < 5,
            };
            prop_assert_eq!(icons.apply(command, key), Ok(want));
            prop_assert_eq!(icons.contains(key), model.contains(&key));
        }
    }
}
