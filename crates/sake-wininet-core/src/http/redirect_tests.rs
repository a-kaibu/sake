//! `Location` の解き方と、方法の移り方。

use proptest::prelude::*;

use super::redirect::{Place, Reject, Server, Target, followed, moving, resolve};

fn base() -> Place {
    Place { server: Server { host: b"127.0.0.1".to_vec(), port: 8080 }, path: b"/dir/page?z=1".to_vec(), secure: false }
}

fn path_of(location: &str) -> Option<Vec<u8>> {
    match resolve(&base(), location.as_bytes()) {
        Ok(Target::Move(place)) => Some(place.path),
        Ok(Target::Stay) | Err(Reject::Port | Reject::Unmeasured) => None,
    }
}

proptest! {
    #[test]
    fn locations_resolve_inside_the_base(name in "[a-z]{1,8}", part in "#[a-z]{0,4}") {
        prop_assert_eq!(path_of(&name), Some(format!("/dir/{name}").into_bytes()));
        prop_assert_eq!(path_of(&format!("/{name}{part}")), Some(format!("/{name}").into_bytes()));
        prop_assert_eq!(path_of(&format!("../{name}")), Some(format!("/{name}").into_bytes()));
        prop_assert_eq!(path_of(&format!("?{name}")), Some(format!("/dir/page?{name}").into_bytes()));
        prop_assert_eq!(path_of(""), Some(b"/".to_vec()));
    }

    #[test]
    fn absolute_locations_name_their_server(port in 1u16.., name in "[a-z]{1,8}") {
        let expected = Target::Move(Place { server: Server { host: b"127.0.0.1".to_vec(), port }, path: format!("/{name}").into_bytes(), secure: false });
        prop_assert_eq!(resolve(&base(), format!("HTTP://127.0.0.1:{port}/{name}").as_bytes()), Ok(expected.clone()));
        prop_assert_eq!(resolve(&base(), format!("//127.0.0.1:{port}/{name}").as_bytes()), Ok(expected));
        prop_assert_eq!(resolve(&base(), format!("ftp://127.0.0.1/{name}").as_bytes()), Ok(Target::Stay));
        prop_assert_eq!(resolve(&base(), format!("http://127.0.0.1:{}/", 65536u32.saturating_add(u32::from(port))).as_bytes()), Err(Reject::Port));
        let over = Target::Move(Place { server: Server { host: b"127.0.0.1".to_vec(), port: 443 }, path: format!("/{name}").into_bytes(), secure: true });
        prop_assert_eq!(resolve(&base(), format!("https://127.0.0.1/{name}").as_bytes()), Ok(over.clone()));
        let Target::Move(secure_base) = over else { return Err(TestCaseError::fail("たどらない")) };
        let kept = resolve(&secure_base, format!("//127.0.0.1:{port}/{name}").as_bytes());
        prop_assert_eq!(kept, Ok(Target::Move(Place { server: Server { host: b"127.0.0.1".to_vec(), port }, path: format!("/{name}").into_bytes(), secure: true })));
    }

    #[test]
    fn only_some_methods_are_followed(status in 200u16..400) {
        prop_assert_eq!(moving(status), [300, 301, 302, 303, 307, 308].contains(&status));
        prop_assert_eq!(followed(status, b"GET"), Ok(Some(b"GET".to_vec())));
        let head: &[u8] = if status == 303 { b"GET" } else { b"HEAD" };
        prop_assert_eq!(followed(status, b"HEAD"), Ok(Some(head.to_vec())));
        prop_assert_eq!(followed(303, b"PUT"), Ok(Some(b"GET".to_vec())));
        prop_assert_eq!(followed(307, b"POST"), Ok(None));
        prop_assert_eq!(followed(status, b"post"), Err(Reject::Unmeasured));
    }
}
