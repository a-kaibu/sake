//! 読めた XML の文書を見て、開くか断るかを決める。

use super::*;

/// `:` で始まる要素の名前があるか (roxmltree は通すが Windows は整形式でないとする)。
pub(super) fn starts_a_name_with_a_colon(text: &str, document: &roxmltree::Document<'_>) -> bool {
    for node in document.descendants() {
        if node.is_element() && text.get(node.range()).and_then(|source| source.get(1..)).is_some_and(|name| name.starts_with(':')) {
            return true;
        }
    }
    false
}

/// 接頭辞に空の名前空間を結ぶ要素があるか (roxmltree は通すが Windows は整形式でないとする)。
pub(super) fn empties_a_prefix(document: &roxmltree::Document<'_>) -> bool {
    for node in document.descendants() {
        for namespace in node.namespaces() {
            if namespace.name().is_some() && namespace.uri().is_empty() {
                return true;
            }
        }
    }
    false
}

/// 文書の最初か最後の節が、xpacket でない処理命令か。
pub(super) fn leads_with_instruction(document: &roxmltree::Document<'_>) -> bool {
    let top = document.root();
    let other = |node: Option<roxmltree::Node<'_, '_>>| node.and_then(|node| node.pi()).is_some_and(|pi| pi.target != "xpacket");
    other(top.first_child()) || other(top.last_child())
}

/// 根 `root` の文書を断る HRESULT。開くなら `None`。
pub(super) fn refusal(text: &str, root: roxmltree::Node<'_, '_>) -> Option<u32> {
    let tag = root.tag_name();
    if tag.namespace() == Some(META) {
        let mut only = None;
        let mut count = 0_u32;
        for child in root.children() {
            if counted(text, child) {
                only = Some(child);
                count = count.saturating_add(1);
            }
        }
        return match only {
            Some(child) if count == 1 => {
                if is_rdf(child) {
                    described(text, child)
                } else if child.is_comment() {
                    Some(NO_INTERFACE)
                } else {
                    Some(BAD_HEADER)
                }
            }
            Some(_) | None => Some(BAD_META),
        };
    }
    if is_rdf(root) { described(text, root) } else { Some(BAD_HEADER) }
}

/// 要素 `node` が rdf:RDF か。
pub(super) fn is_rdf(node: roxmltree::Node<'_, '_>) -> bool {
    let tag = node.tag_name();
    node.is_element() && tag.namespace() == Some(RDF) && tag.name() == "RDF"
}

/// 読み手が節に数える子か。そのまま書いた空白だけの文字は数えない (文字参照と CDATA の空白は数える)。
pub(super) fn counted(text: &str, node: roxmltree::Node<'_, '_>) -> bool {
    !(node.is_text() && text.get(node.range()).is_some_and(|source| source.bytes().all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))))
}

/// rdf:RDF の子が全て要素なら `None`。
pub(super) fn described(text: &str, rdf: roxmltree::Node<'_, '_>) -> Option<u32> {
    for child in rdf.children() {
        if counted(text, child) && !child.is_element() {
            return Some(FAILED);
        }
    }
    None
}

/// XML 宣言の有無。
pub(super) enum Declaration {
    /// 無い。
    None,
    /// 版が 1.0 で、符号化を書かないか読んでいる文字コードの宣言。
    Own,
    /// ほかの版か符号化か、中身の無い宣言。
    Other,
}

/// 宣言の中身 `body` の `name` の値。
pub(super) fn pseudo<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    let after = body.split_once(name)?.1.trim_start().strip_prefix('=')?.trim_start();
    let quote = after.chars().next()?;
    after.get(1..)?.split(quote).next()
}

/// `encoding` で読んだ `text` の始まりの XML 宣言。
pub(super) fn declaration(text: &str, encoding: Encoding) -> Declaration {
    let Some(rest) = text.strip_prefix("<?xml") else { return Declaration::None };
    if !rest.starts_with([' ', '\t', '\r', '\n', '?']) {
        return Declaration::None;
    }
    let Some(body) = rest.split_once("?>").map(|(body, _)| body.trim()).filter(|body| !body.is_empty()) else { return Declaration::Other };
    // UTF-32 の中身は、符号化を書くと開かない。
    let named = match encoding {
        Encoding::Utf8 => Some("utf-8"),
        Encoding::Utf16Le | Encoding::Utf16Be => Some("utf-16"),
        Encoding::Utf32Le | Encoding::Utf32Be => None,
    };
    let version = pseudo(body, "version").is_none_or(|version| version == "1.0");
    let own = pseudo(body, "encoding").is_none_or(|value| named.is_some_and(|named| value.eq_ignore_ascii_case(named)));
    let standalone = pseudo(body, "standalone").is_none_or(|standalone| standalone == "yes" || standalone == "no");
    if version && own && standalone { Declaration::Own } else { Declaration::Other }
}
