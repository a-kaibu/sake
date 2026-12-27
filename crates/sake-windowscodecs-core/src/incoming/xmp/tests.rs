use proptest::prelude::*;

use super::opens;

const RDF: &str = "xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"";

/// `inner` を rdf:Description に持つ x:xmpmeta。
fn packet(inner: &str) -> String {
    format!("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF {RDF}><rdf:Description rdf:about=\"\">{inner}</rdf:Description></rdf:RDF></x:xmpmeta>")
}

#[test]
fn packets_windows_opens() {
    let dc = "xmlns:dc=\"http://purl.org/dc/elements/1.1/\"";
    let full = packet(&format!("<!-- c --><dc:title {dc}><rdf:Alt><rdf:li xml:lang=\"x-default\">a &amp; b</rdf:li></rdf:Alt></dc:title><dc:creator {dc}><rdf:Seq><rdf:li><![CDATA[z]]></rdf:li></rdf:Seq></dc:creator>"));
    for text in [
        packet(""),
        format!("  \r\n{}", packet("")),
        format!("<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>{}<?xpacket end=\"w\"?>", packet("")),
        format!("<rdf:RDF {RDF}/>"),
        format!("<rdf:RDF {RDF}><rdf:Description rdf:about=\"\"/></rdf:RDF>"),
        format!("{}\0", packet("")),
        full,
    ] {
        assert!(opens(text.as_bytes()), "{text:?}");
    }
}

#[test]
fn long_and_deeply_nested_packets_are_answered() {
    let long = format!("{}{}", packet(""), " ".repeat(60000));
    assert!(opens(long.as_bytes()));
    let dc = "xmlns:dc=\"http://purl.org/dc/elements/1.1/\"";
    let deep = packet(&format!("<dc:a {dc}>{}{}</dc:a>", "<dc:b>".repeat(5000), "</dc:b>".repeat(5000)));
    assert!(opens(deep.as_bytes()));
}

#[test]
fn other_packets_are_refused() {
    let whole = packet("");
    let mut utf16 = vec![0xff, 0xfe];
    utf16.extend(whole.encode_utf16().flat_map(u16::to_le_bytes));
    for text in [
        String::new(),
        "not xml at all".to_owned(),
        "<a><b></a>".to_owned(),
        "<a/>".to_owned(),
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>".to_owned(),
        format!("\u{feff}{whole}"),
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>{whole}"),
        format!("{whole}\0\0"),
        format!("{whole}zzz"),
        format!("{whole}<y/>"),
        format!("{whole}{whole}"),
        whole.replace("</rdf:RDF>", "</rdf:RDX>"),
        packet("<q:a>1</q:a>"),
        packet("&nope;"),
        format!("<rdf:RDF {RDF}><rdf:li/></rdf:RDF>"),
        whole.replace("rdf:about=\"\"", "rdf:ID=\"a\" rdf:ID=\"b\""),
    ] {
        assert!(!opens(text.as_bytes()), "{text:?}");
    }
    assert!(!opens(&utf16));
}

proptest! {
    #[test]
    fn any_bytes_are_answered(bytes in proptest::collection::vec(any::<u8>(), 0..200)) {
        let answer = opens(&bytes);
        prop_assert!(!answer || bytes.contains(&b'<'));
    }
}
