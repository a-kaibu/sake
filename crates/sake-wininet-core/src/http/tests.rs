
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::guest::{Guest, Va};

use super::headers::{Refusal, apply, split};
use super::options;
use super::query::raw;
use super::security::Mask;
use super::url::{Target, canonical_path};
use super::{Entry, Handles, Header, Hinternet, Node, Timeouts, Wire};

fn entry(parent: u32) -> Entry {
    Entry { parent, timeouts: Timeouts::default(), context: 0, node: Node::Internet { agent: Vec::new(), asynchronous: false } }
}

fn header() -> impl Strategy<Value = Header> {
    ("[A-Za-z][A-Za-z-]{0,6}", "[a-z0-9]{1,6}").prop_map(|(name, value)| Header { name: name.into_bytes(), value: value.into_bytes() })
}

proptest! {
    #[test]
    fn handles_form_a_tree(parents in prop::collection::vec(any::<prop::sample::Index>(), 1..12), which in any::<prop::sample::Index>()) {
        let mut handles = Handles::default();
        let mut made: Vec<(u32, u32)> = Vec::new();
        for pick in parents {
            let parent = if made.is_empty() { 0 } else { pick.index(made.len().saturating_add(1)).checked_sub(1).and_then(|at| made.get(at)).map_or(0, |&(handle, _)| handle) };
            let handle = handles.insert(entry(parent));
            prop_assert!(handle.is_ok());
            if let Ok(handle) = handle {
                prop_assert!(made.iter().all(|&(other, _)| other != handle));
                made.push((handle, parent));
            }
        }
        let &(victim, _) = which.get(&made);
        prop_assert!(handles.close(victim).is_some());
        prop_assert!(handles.close(victim).is_none());
        // 親は子より先に作るので、順に見れば下の木が決まる
        let mut gone = vec![victim];
        for &(handle, parent) in &made {
            if gone.contains(&parent) {
                gone.push(handle);
            }
            prop_assert_eq!(handles.get(handle).is_none(), gone.contains(&handle));
        }
    }

    /// InternetOpenUrl の要求を閉じると接続ごと閉じ、他の要求は要求だけ閉じる。
    #[test]
    fn closing_an_opened_url_closes_its_connection(owned in any::<bool>()) {
        let mut handles = Handles::default();
        let net = handles.insert(entry(0)).map_err(|_| TestCaseError::fail("ハンドル"))?;
        let node = Node::Connect { host: b"h".to_vec(), port: 80, login: crate::auth::Login::default(), owned };
        let connection = handles.insert(Entry { node, ..entry(net) }).map_err(|_| TestCaseError::fail("ハンドル"))?;
        let node = Node::Request { verb: b"GET".to_vec(), path: b"/".to_vec(), secure: false, headers: Vec::new(), flags: 0, security: Mask::default(), sent: None, response: None, moved: None, login: crate::auth::Login::default(), auth: Box::default(), report: None, revalidating: false };
        let request = handles.insert(Entry { node, ..entry(connection) }).map_err(|_| TestCaseError::fail("ハンドル"))?;
        prop_assert_eq!(handles.closing(net), net);
        prop_assert_eq!(handles.closing(connection), connection);
        prop_assert_eq!(handles.closing(request), if owned { connection } else { request });
    }

    #[test]
    fn a_canonical_path_is_a_fixed_point(path in "(/[a-z .]{0,4}){0,5}(\\?[a-z ./]{0,5})?") {
        if let Ok(canonical) = canonical_path(path.as_bytes()) {
            prop_assert!(!canonical.contains(&b' '));
            prop_assert_eq!(canonical_path(&canonical), Ok(canonical.clone()));
        }
    }

    #[test]
    fn lines_split_into_a_name_and_a_value(name in "[A-Za-z][A-Za-z0-9-]{0,8}", value in "[a-z0-9]{0,8}", pad in "[ \t]{0,3}") {
        let line = format!("{pad}{name}{pad}:{pad}{value}{pad}");
        prop_assert_eq!(split(line.as_bytes()), Ok(Header { name: name.clone().into_bytes(), value: value.into_bytes() }));
        prop_assert_eq!(split(name.as_bytes()), Err(Refusal::Invalid));
        prop_assert_eq!(split(format!("{pad}:x").as_bytes()), Err(Refusal::Invalid));
    }

    #[test]
    fn adding_keeps_the_other_headers(held in prop::collection::vec(header(), 0..8), added in header(), flags in prop::sample::select(vec![0u32, 0x1000_0000, 0x2000_0000, 0x4000_0000, 0x0100_0000, 0x8000_0000])) {
        let mut headers = held.clone();
        let _outcome = apply(&mut headers, added.clone(), flags);
        let others = |list: &[Header]| list.iter().filter(|header| !header.name.eq_ignore_ascii_case(&added.name)).cloned().collect::<Vec<_>>();
        prop_assert_eq!(others(&headers), others(&held));
    }

    #[test]
    fn urls_have_no_space(secure in any::<bool>(), host in "[A-Za-z .]{1,10}", port in any::<u16>(), path in "(/[a-z ]{0,5}){0,4}(\\?[a-z ]{0,5})?") {
        let target = Target { secure, host: host.as_bytes(), port, path: path.as_bytes() };
        let url = target.url();
        let scheme: &[u8] = if secure { b"https://" } else { b"http://" };
        let plain = url.is_ok_and(|url| url.starts_with(scheme) && !url.contains(&b' '));
        prop_assert!(plain);
    }

    #[test]
    fn raw_headers_end_every_line(headers in prop::collection::vec(header(), 0..8)) {
        let text = raw(b"GET", b"/", &headers, b"\r\n");
        prop_assert!(text.starts_with(b"GET / HTTP/1.1\r\n"));
        prop_assert_eq!(text.windows(2).filter(|pair| *pair == b"\r\n").count(), headers.len().saturating_add(1));
    }

    #[test]
    fn a_timeout_set_on_a_handle_is_read_back(value in any::<u32>(), id in prop::sample::select(vec![2u32, 5, 6])) {
        let mut memory: BTreeMap<u32, u8> = (4096..4100).zip(value.to_le_bytes()).collect();
        let mut handles = Handles::default();
        let handle = handles.insert(entry(0));
        prop_assert!(handle.is_ok());
        if let Ok(handle) = handle {
            let guest = Guest::sole(&mut memory);
            let answer = options::set_a(Wire { guest, handles: &mut handles }, (Hinternet(handle), Number(id), Va::new(4096), Number(4)));
            prop_assert!(answer.is_ok_and(|answer| answer.value == 1));
            let timeouts = handles.get(handle).map(|entry| entry.timeouts);
            let read = timeouts.map(|timeouts| match id {
                2 => timeouts.connect,
                5 => timeouts.send,
                _ => timeouts.receive,
            });
            prop_assert_eq!(read, Some(value));
        }
    }
}
