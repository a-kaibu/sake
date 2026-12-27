//! XMP の APP1 の中身に、Windows の読み手がどう答えるか。
//!
//! Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。UTF-8、UTF-16、UTF-32 の順に
//! 整形式の XML として読み、読めた文書の根が adobe:ns:meta/ の要素 (中は rdf:RDF 一つだけ) か rdf:RDF なら開く。
//! xpacket の包みの BOM がある中身は、その文字コードでだけ読む。開かないものは、理由ごとの HRESULT で断る。読むたびの位置の問い合わせの数は、試した文字コードごとの誤りで決まる。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use self::decode::{Decoded, Encoding};

mod decode;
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

/// xpacket の BOM を見る大きさ。`<?xpacket begin="` と U+FEFF は UTF-32 で 72 バイト。
const MARK_BYTES: usize = 72;
/// BOM の中身と、0 の多い中身の読みの順。全体を続けて 5 回読む。
const WIDE: [u8; 5] = [0; 5];

/// XMP の中身の読みと答え。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Reading {
    /// 全体を読むごとに、その後で位置だけを聞く回数。空の中身は読まないので空。
    #[save(1)]
    pub passes: Vec<u8>,
    /// 開けないときの HRESULT。開くなら `None`。
    #[save(2)]
    pub failure: Option<u32>,
}

/// XMP の中身 `packet` を持つ APP1 の塊を Windows がどう読み、何と答えるか。
///
/// # 契約
/// - 後: 測った中身の HRESULT と読みの順は Windows と同じ @test(sake_windowscodecs_core::incoming::xmp::tests::every_measured_packet_answers_like_windows) @test(sake_windowscodecs_core::incoming::xmp::tests::every_measured_refusal_reads_like_windows) @test(sake_windowscodecs_core::incoming::xmp::tests::every_measured_document_is_read_like_windows)
#[must_use]
pub fn read(packet: &[u8]) -> Reading {
    let refused = |passes: &[u8]| Reading { passes: passes.to_vec(), failure: Some(INVALID) };
    if packet.is_empty() {
        return refused(&[]);
    }
    if packet.starts_with(&[0xff, 0xfe]) || packet.starts_with(&[0xfe, 0xff]) {
        return refused(&WIDE);
    }
    let marked = marked(packet);
    let order: &[Encoding] = match &marked {
        Some(one) => core::slice::from_ref(one),
        None => &decode::ORDER,
    };
    let mut passes = Vec::new();
    for &encoding in order {
        let extra = u8::from(asks_once_more(encoding, packet.len()));
        match attempt(packet, encoding) {
            Ok(failure) => {
                passes.push(extra.saturating_add(1));
                return Reading { passes, failure };
            }
            Err(needs_end) => passes.push(extra.saturating_add(u8::from(needs_end))),
        }
    }
    match after_zeros(packet).filter(|_| marked.is_none()) {
        Some(zeros) => refused(&zeros),
        None => refused(&passes),
    }
}

/// xpacket の包みの BOM で決まる文字コード。中身の初めが `<?xpacket begin=` と引用符と U+FEFF のものは、その文字コード
/// でだけ読む。上の桁が先の UTF-32 は、こうは決まらない。
fn marked(packet: &[u8]) -> Option<Encoding> {
    let head = packet.get(..MARK_BYTES).absent(Absent::PastEnd, packet);
    [Encoding::Utf8, Encoding::Utf16Le, Encoding::Utf16Be, Encoding::Utf32Le].into_iter().find(|&encoding| {
        let text = decode::decode(head, encoding).text;
        text.strip_prefix("<?xpacket begin=").is_some_and(|value| value.starts_with("\"\u{feff}") || value.starts_with("'\u{feff}"))
    })
}

/// 大きさ `len` の小さな中身で、`encoding` で読んだ後に位置を一度多く聞くか。
fn asks_once_more(encoding: Encoding, len: usize) -> bool {
    match encoding {
        Encoding::Utf8 => len <= SHORT,
        Encoding::Utf16Le | Encoding::Utf16Be => (2..=SHORT.saturating_add(1)).contains(&len),
        Encoding::Utf32Le | Encoding::Utf32Be => false,
    }
}

/// `packet` を `encoding` で読む。整形式で読めれば、開くか断るかの答え。読めなければ、誤りが終わりまで読んで分かるものか。
fn attempt(packet: &[u8], encoding: Encoding) -> Result<Option<u32>, bool> {
    let Decoded { mut text, cut } = decode::decode(packet, encoding);
    if cut.is_none() && text.ends_with('\0') {
        text.pop();
    }
    let text = text.as_str();
    // 読めない所があれば、その前の誤りが先。前が終わりまで読むものなら、字が切れたかで決まる。
    let found = |needs_end: bool| Err(needs_end && cut.absent(Absent::NotFound, true));
    if text.starts_with('\u{feff}') {
        return found(!text.trim_start_matches('\u{feff}').contains(['<', '>']));
    }
    // XML の字でない値があれば、そこで断る (上の桁が先の中身の BOM を下の桁が先に読むと U+FFFE になる)。
    if text.contains(['\u{fffe}', '\u{ffff}']) {
        return found(false);
    }
    if text.contains('\0') {
        return found(matches!(encoding, Encoding::Utf16Le | Encoding::Utf16Be) && ends_at_a_nul(text));
    }
    let document = match roxmltree::Document::parse(text) {
        Ok(document) => document,
        Err(error) => return found(needs_the_end(text, &error)),
    };
    if let Some(cut) = cut {
        return Err(cut);
    }
    if empties_a_prefix(&document) || starts_a_name_with_a_colon(text, &document) {
        return Err(false);
    }
    let declared = match declaration(text, encoding) {
        Declaration::None => false,
        Declaration::Own => true,
        Declaration::Other => return Err(false),
    };
    Ok(if declared || leads_with_instruction(&document) { Some(BAD_HEADER) } else { refusal(text, document.root_element()) })
}

/// 0 の字を持つ UTF-16 の文字 `text` を、終わりまで読むか。0 の字が終わりに続くだけのものと、初めの 0 の次が
/// 0 でもタグでもないもの (上の桁が先の UTF-32 の中身を下の桁が先に読んだもの)。
fn ends_at_a_nul(text: &str) -> bool {
    !text.trim_end_matches('\0').contains('\0') || text.strip_prefix('\0').is_some_and(|rest| rest.starts_with(|next| next > ' ' && next != '<'))
}

/// 0 のバイトの多い開けない中身の読みの順。そうでなければ `None`。
fn after_zeros(packet: &[u8]) -> Option<[u8; 5]> {
    let mut tail = 0_usize;
    for &byte in packet {
        tail = if byte == 0 { tail.saturating_add(1) } else { 0 };
    }
    // 終わりの前に 0 が 2 つ続く中身 (UTF-32) は、文字コードごとの誤りのとおり。
    if tail < 2 || packet.get(..packet.len().saturating_sub(tail)).is_some_and(|front| front.windows(2).any(|two| two == [0, 0])) {
        return None;
    }
    let len = packet.len();
    let start = len.saturating_sub(tail);
    if start <= 2 {
        return Some(match (start, len) {
            (0, 2) | (1 | 2, 3) => [1, 2, 1, 2, 1],
            (0, 3) => [1, 2, 1, 1, 1],
            (0, 4) => [1; 5],
            (0, 5) => [0, 1, 1, 1, 0],
            (1 | 2, 4) => [1, 2, 1, 2, 0],
            (1 | 2, 5) => [0, 2, 1, 1, 0],
            (1 | 2, 6..=9) => [0, 0, 1, 0, 0],
            _ => WIDE,
        });
    }
    let plain = |encoding| u8::from(asks_once_more(encoding, len));
    let tiny = u8::from(len <= 3);
    let [first, second, fourth] = [plain(Encoding::Utf8), plain(Encoding::Utf16Le).saturating_add(1), plain(Encoding::Utf16Be).saturating_add(1)];
    // 前が奇数の大きさなら、0 の一つは前の字の組に入る。
    Some(match tail.saturating_sub(usize::from(!start.is_multiple_of(2))) {
        0..=2 => [first, second, tiny, fourth, tiny],
        3 => [first, second, tiny, fourth.saturating_sub(1), tiny],
        _ => WIDE,
    })
}

/// `text` の誤り `error` が、終わりまで読まないと分からないものか (閉じていない字句や、根の後ろの文字)。
fn needs_the_end(text: &str, error: &roxmltree::Error) -> bool {
    use roxmltree::Error;
    let at = offset(text, error.pos());
    let rest = text.get(at..).absent(Absent::PastEnd, "");
    if text.starts_with("<?xml") && !text.contains("?>") {
        return true;
    }
    match error {
        Error::NoRootNode | Error::UnclosedRootNode | Error::UnexpectedEndOfStream | Error::InvalidString(..) => true,
        Error::UnknownToken(_) => match rest.strip_prefix('<') {
            Some(markup) => !markup.contains(['<', '>']) && (markup.starts_with(['/', '!', '?']) || !markup.contains([' ', '/', '\t', '\r', '\n', '=', '"', '\''])),
            None => !rest.contains('<') && !rest.contains("]]>") && rest.starts_with(|first| first >= ' '),
        },
        Error::MalformedEntityReference(_) => !rest.contains([';', '<']),
        Error::InvalidName(_) => {
            let token = text.get(..at).and_then(|before| before.rfind('<')).and_then(|start| text.get(start..)).absent(Absent::NotFound, "");
            let name = rest.split([' ', '\t', '\r', '\n', '/', '>', '=']).next().absent(Absent::Empty, "");
            rest.is_empty() || (token.starts_with("<!") || token.starts_with("</")) && !token.contains('>') || name.ends_with(':') && ends_the_text(text, at)
        }
        Error::UnknownNamespace(..) | Error::DuplicatedAttribute(..) | Error::DuplicatedNamespace(..) | Error::UnknownEntityReference(..) => ends_the_text(text, at),
        Error::DtdDetected => !text.contains('>'),
        Error::InvalidXmlPrefixUri(_)
        | Error::UnexpectedXmlUri(_)
        | Error::UnexpectedXmlnsUri(_)
        | Error::InvalidElementNamePrefix(_)
        | Error::UnexpectedCloseTag(..)
        | Error::UnexpectedEntityCloseTag(_)
        | Error::EntityReferenceLoop(_)
        | Error::InvalidAttributeValue(_)
        | Error::UnexpectedDeclaration(_)
        | Error::NodesLimitReached
        | Error::AttributesLimitReached
        | Error::NamespacesLimitReached
        | Error::NonXmlChar(..)
        | Error::InvalidChar(..)
        | Error::InvalidChar2(..)
        | Error::InvalidExternalID(_)
        | Error::EntityResolver(..)
        | Error::InvalidComment(_)
        | Error::InvalidCharacterData(_) => false,
    }
}

/// `at` を含むタグ (タグの外なら参照の `;` まで) が `text` の終わりで閉じるか。
fn ends_the_text(text: &str, at: usize) -> bool {
    let start = text.get(..at).and_then(|before| before.rfind('<'));
    let tag = start.and_then(|start| tag_end(text, start)).filter(|&end| end >= at);
    let end = tag.or_else(|| text.get(at..).and_then(|rest| rest.find(';')).map(|found| at.saturating_add(found)));
    end.is_some_and(|end| end.checked_add(1) == Some(text.len()))
}

/// `start` で始まるタグの、引用の外の初めの `>` の位置。
fn tag_end(text: &str, start: usize) -> Option<usize> {
    let mut quote = None;
    for (at, letter) in text.char_indices() {
        if at < start {
            continue;
        }
        match quote {
            Some(open) if letter == open => quote = None,
            None if letter == '>' => return Some(at),
            None if letter == '"' || letter == '\'' => quote = Some(letter),
            Some(_) | None => {}
        }
    }
    None
}

/// 行と桁 (どちらも 1 から、桁は文字の数) の位置の、先頭からのバイト数。
fn offset(text: &str, position: roxmltree::TextPos) -> usize {
    let mut row = 1_u32;
    let mut column = 1_u32;
    for (at, letter) in text.char_indices() {
        if row == position.row && column == position.col {
            return at;
        }
        if letter == '\n' {
            row = row.saturating_add(1);
            column = 1;
        } else {
            column = column.saturating_add(1);
        }
    }
    text.len()
}

/// XML 宣言の有無。
enum Declaration {
    /// 無い。
    None,
    /// 版が 1.0 で、符号化を書かないか読んでいる文字コードの宣言。
    Own,
    /// ほかの版か符号化か、中身の無い宣言。
    Other,
}

/// 宣言の中身 `body` の `name` の値。
fn pseudo<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    let after = body.split_once(name)?.1.trim_start().strip_prefix('=')?.trim_start();
    let quote = after.chars().next()?;
    after.get(1..)?.split(quote).next()
}

/// `encoding` で読んだ `text` の始まりの XML 宣言。
fn declaration(text: &str, encoding: Encoding) -> Declaration {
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

/// `:` で始まる要素の名前があるか (roxmltree は通すが Windows は整形式でないとする)。
fn starts_a_name_with_a_colon(text: &str, document: &roxmltree::Document<'_>) -> bool {
    for node in document.descendants() {
        if node.is_element() && text.get(node.range()).and_then(|source| source.get(1..)).is_some_and(|name| name.starts_with(':')) {
            return true;
        }
    }
    false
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
