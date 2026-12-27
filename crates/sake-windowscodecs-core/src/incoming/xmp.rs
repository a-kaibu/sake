//! XMP の APP1 の中身に、Windows の読み手がどう答えるか。
//!
//! Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。開くのは UTF-8 の整形式の XML で、
//! 根が adobe:ns:meta/ の要素 (中は rdf:RDF 一つだけ) か rdf:RDF のもの。開かないものは、理由ごとの HRESULT で断る。
//! 断る前の読みの順は、中身の形ごとに違う。

use sake_save::Save;

#[cfg(test)]
mod tests;

/// 中身の全体を読む前に読む大きさの上限。
pub(super) const PEEK: u32 = 76;
/// 中身を読むときの一回目の大きさの上限。残りは二回目にまとめて読む。Windows は 8200 バイトほどまではこの区切りで読み、
/// それより長いと XML の中身に応じた区切りになる (こちらは二回目にまとめて読む。読む範囲と画素は同じ)。
pub(super) const FIRST_PART: u32 = 4092;
/// この大きさ以下の中身は、根が違うときに位置を一度多く聞く。
const SHORT: usize = 4;

/// XMP の読み手の断り。
pub const INVALID: u32 = 0x8007_0057;
/// 根が違う。
pub const BAD_HEADER: u32 = 0x8898_2f63;
/// x:xmpmeta の中の形が違う。
pub const BAD_META: u32 = 0x8898_2f8f;
/// rdf:RDF の中に要素でないものがある。
pub const FAILED: u32 = 0x8000_4005;
/// x:xmpmeta の中がコメントだけ。
pub const NO_INTERFACE: u32 = 0x8000_4002;

/// RDF の名前空間。
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
/// x:xmpmeta の名前空間。
const META: &str = "adobe:ns:meta/";

/// 断るまでの中身の読みの順。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Shape {
    /// 中身が空。読まずに位置を何度も聞く。
    #[save(1)]
    Nothing,
    /// 開くときと同じ、全体を一度読む順。
    #[save(2)]
    Once,
    /// 全体を一度読み、位置を一度多く聞く。
    #[save(3)]
    Short,
    /// 整形式でない中身の、全体を何度も読む順。
    #[save(4)]
    Broken,
    /// UTF-16 の中身の、全体を続けて読む順。
    #[save(5)]
    Wide,
}

/// 開けない中身の読みの順と HRESULT。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Fault {
    /// 読みの順。
    #[save(1)]
    pub shape: Shape,
    /// 読んだ後の HRESULT。
    #[save(2)]
    pub failure: u32,
}

/// XMP の中身 `packet` を持つ APP1 の塊を Windows が開くなら `None`、開かないならその答え。
///
/// # 契約
/// - 後: 測った中身の HRESULT は Windows と同じ @test(sake_windowscodecs_core::incoming::xmp::tests::every_measured_packet_answers_like_windows)
#[must_use]
pub fn fault(packet: &[u8]) -> Option<Fault> {
    let broken = Some(Fault { shape: Shape::Broken, failure: INVALID });
    if packet.is_empty() {
        return Some(Fault { shape: Shape::Nothing, failure: INVALID });
    }
    if packet.starts_with(&[0xff, 0xfe]) || packet.starts_with(&[0xfe, 0xff]) {
        return Some(Fault { shape: Shape::Wide, failure: INVALID });
    }
    let text = match packet.split_last() {
        Some((0, rest)) => rest,
        Some(_) | None => packet,
    };
    let Ok(text) = core::str::from_utf8(text) else { return broken };
    if text.starts_with('\u{feff}') || text.contains('\0') {
        return broken;
    }
    let Ok(document) = roxmltree::Document::parse(text) else { return broken };
    if empties_a_prefix(&document) {
        return broken;
    }
    let declared = match declaration(text) {
        Declaration::None => false,
        Declaration::Utf8 => true,
        Declaration::Other => return broken,
    };
    let failure = if declared || leads_with_instruction(&document) { Some(BAD_HEADER) } else { refusal(text, document.root_element()) };
    failure.map(|failure| Fault { shape: if failure == BAD_HEADER && packet.len() <= SHORT { Shape::Short } else { Shape::Once }, failure })
}

/// XML 宣言の有無。
enum Declaration {
    /// 宣言が無い。
    None,
    /// 符号化を書かないか UTF-8 の宣言。
    Utf8,
    /// ほかの符号化か、中身の無い宣言。
    Other,
}

/// `text` の始まりの XML 宣言。
fn declaration(text: &str) -> Declaration {
    let Some(rest) = text.strip_prefix("<?xml") else { return Declaration::None };
    if !rest.starts_with([' ', '\t', '\r', '\n', '?']) {
        return Declaration::None;
    }
    let body = rest.split_once("?>").map(|(body, _)| body);
    match body.map(str::trim) {
        None | Some("") => Declaration::Other,
        Some(body) => match body.split_once("encoding") {
            None => Declaration::Utf8,
            Some((_, after)) => {
                let value = after.trim_start().strip_prefix('=').map(str::trim_start);
                let named = value.and_then(|value| value.get(1..6));
                if named.is_some_and(|named| named.eq_ignore_ascii_case("utf-8")) { Declaration::Utf8 } else { Declaration::Other }
            }
        },
    }
}

/// 接頭辞に空の名前空間を結ぶ要素があるか (roxmltree は通すが Windows は整形式でないとする)。
fn empties_a_prefix(document: &roxmltree::Document<'_>) -> bool {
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
fn leads_with_instruction(document: &roxmltree::Document<'_>) -> bool {
    let top = document.root();
    let other = |node: Option<roxmltree::Node<'_, '_>>| node.and_then(|node| node.pi()).is_some_and(|pi| pi.target != "xpacket");
    other(top.first_child()) || other(top.last_child())
}

/// 根 `root` の文書を断る HRESULT。開くなら `None`。
fn refusal(text: &str, root: roxmltree::Node<'_, '_>) -> Option<u32> {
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
fn is_rdf(node: roxmltree::Node<'_, '_>) -> bool {
    let tag = node.tag_name();
    node.is_element() && tag.namespace() == Some(RDF) && tag.name() == "RDF"
}

/// 読み手が節に数える子か。そのまま書いた空白だけの文字は数えない (文字参照と CDATA の空白は数える)。
fn counted(text: &str, node: roxmltree::Node<'_, '_>) -> bool {
    !(node.is_text() && text.get(node.range()).is_some_and(|source| source.bytes().all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))))
}

/// rdf:RDF の子が全て要素なら `None`。
fn described(text: &str, rdf: roxmltree::Node<'_, '_>) -> Option<u32> {
    for child in rdf.children() {
        if counted(text, child) && !child.is_element() {
            return Some(FAILED);
        }
    }
    None
}
