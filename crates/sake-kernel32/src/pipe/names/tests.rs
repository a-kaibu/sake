use super::*;
use sake::host::HostPath;
use sake::text::Wtf8;

fn at(text: &str) -> Place {
    place(&text.encode_utf16().collect::<Vec<u16>>()).unwrap()
}

fn pipe(parts: &[&str]) -> Place {
    Place::Pipe(HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect()).folded())
}

#[test]
fn waited_names_read_as_written() {
    let read = |text: &str| waited(&text.encode_utf16().collect::<Vec<u16>>());
    let text = [r"\\.\pipe\SaKe", "//./pipe/sake", r"\\localhost\pipe\sake", r"\\.\pipe\x\..\sake", r"\\.\pipe\sake. ", r"\\.\pipe\a/b", r"\\.\pipe\", r"\\localhost\pipe\", r"\\?\pipe\sake", r"\\.\pipe", r"\\.\sake\two", r"C:\pipe\sake", ""];
    let named = |joined: &str| Waited::Pipe(HostPath::new(joined.split('|').map(Wtf8::from).collect()).folded());
    let expected = [named("sake"), named("sake"), named("sake"), named("x|..|sake"), named("sake. "), named("a|b"), Waited::Nameless, Waited::Nameless, Waited::Elsewhere, Waited::Elsewhere, Waited::Elsewhere, Waited::Elsewhere, Waited::Elsewhere];
    assert_eq!(text.map(read), expected);
}

#[test]
fn pipe_names_read_like_windows() {
    for text in [r"\\.\pipe\sake", r"\\.\PIPE\SAKE", "//./pipe/sake", r"\\?\pipe\sake", r"\\.\pipe\sake. ", r"\\.\pipe\a\..\sake"] {
        assert_eq!(at(text), pipe(&["sake"]), "{text}");
    }
    let folded: [(&str, &[&str]); 6] = [(r"\\.\pipe\SaKe/TwO", &["sake", "two"]), (r"\\.\pipe\a\.\\sake", &["a", "sake"]), (r"\\.\pipe\sake\", &["sake", ""]), (r"\\?\pipe\sake/two", &["sake/two"]), (r"\\?\pipe\sake. ", &["sake. "]), (r"\\?\pipe\a\..\sake", &["a", "..", "sake"])];
    for (text, parts) in folded {
        assert_eq!(at(text), pipe(parts), "{text}");
    }
    assert!(matches!(at(r"\\localhost\pipe\sake"), Place::Host(_)));
    for (text, tail) in [(r"\\.\pipe", false), (r"\\.\pipe\", true)] {
        assert_eq!(at(text), Place::Root(tail), "{text}");
    }
    assert_eq!(at(r"\\.\sake\two"), Place::Device(true));
    assert_eq!(at(r"\\.\pipes\sake"), Place::Device(true));
    assert_eq!(at(r"\\.\sake"), Place::Device(false));
    for text in ["sake.pipe", r"C:\sake", r"\sake", r"\\other\pipe\sake", r"\\", ""] {
        assert_eq!(at(text), Place::Elsewhere, "{text}");
    }
    for text in [r"\\.\C:\sake", r"\\.\pipe\a.\sake"] {
        assert!(place(&text.encode_utf16().collect::<Vec<u16>>()).is_err(), "{text}");
    }
}
