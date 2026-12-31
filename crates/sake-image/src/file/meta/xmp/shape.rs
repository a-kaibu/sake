//! 開いた XMP の文書から、値の木を作る。

use std::rc::Rc;

use sake_num::{Absent, OrAbsent as _};

use super::{Block, Item, Kind, Name, Property, Value};

/// RDF の名前空間。
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
/// xml: の名前空間。
const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// 木を作れない訳。
pub(super) enum Refused {
    /// 初めの塊を読むのが失敗する (E_FAIL): 既定の名前空間を宣言する要素がある。
    Failed,
    /// Windows の読み方を測っていない形。
    Unmeasured,
}

/// 初めの塊の値: rdf:RDF の子ごとに、属性の後に要素。
///
/// # 契約
/// - 拒む: 子かその要素が既定の名前空間を宣言すれば `Failed`、測っていない形は `Unmeasured` @test(sake_image::file::meta::tests::xmp::xmp_properties_are_listed_as_windows)
/// - 後: 文書の順の値 @test(sake_image::file::meta::tests::xmp::xmp_properties_are_listed_as_windows)
pub(super) fn root(text: &str, document: &roxmltree::Document<'_>) -> Result<Vec<Item>, Refused> {
    let rdf = document.descendants().find(|node| node.has_tag_name((RDF, "RDF"))).ok_or(Refused::Unmeasured)?;
    let mut items = Vec::new();
    for described in rdf.children().filter(roxmltree::Node::is_element) {
        let mut declared = declares_default(text, described);
        for member in described.children().filter(roxmltree::Node::is_element) {
            declared |= declares_default(text, member);
        }
        if declared {
            return Err(Refused::Failed);
        }
        items.extend(properties(text, described)?);
    }
    Ok(items)
}

/// 要素 `node` の属性と子の要素の値。
fn properties(text: &str, node: roxmltree::Node<'_, '_>) -> Result<Vec<Item>, Refused> {
    let mut items = attributes(node)?;
    for member in node.children().filter(roxmltree::Node::is_element) {
        items.push(Item { name: name(text, member)?, value: value(text, member, false)? });
    }
    Ok(items)
}

/// RDF のもの以外の属性の値。
fn attributes(node: roxmltree::Node<'_, '_>) -> Result<Vec<Item>, Refused> {
    let mut items = Vec::new();
    for attribute in node.attributes().filter(|attribute| attribute.namespace() != Some(RDF)) {
        let name = Name::Property(property(attribute.namespace(), attribute.name())?);
        items.push(Item { name, value: wide(trimmed(attribute.value())) });
    }
    Ok(items)
}

/// 要素の名前。
fn name(text: &str, node: roxmltree::Node<'_, '_>) -> Result<Name, Refused> {
    let tag = node.tag_name();
    // 接頭辞の無い要素が名前空間を持つのは、外で宣言した既定の名前空間を継ぐとき。
    if tag.namespace().is_some() && unprefixed(text, node) {
        return Err(Refused::Unmeasured);
    }
    Ok(Name::Property(property(tag.namespace(), tag.name())?))
}

/// 名前空間 `space` の `local` という名前。並べる名前は一文字が一バイトなので、ASCII でない名前は測っていない。
fn property(space: Option<&str>, local: &str) -> Result<Property, Refused> {
    let uri = space.absent(Absent::NotFound, "");
    if uri.is_ascii() && local.is_ascii() { Ok(Property { uri: uri.to_owned(), local: local.to_owned() }) } else { Err(Refused::Unmeasured) }
}

/// 値の要素 `node` の値。`named` は、xml:lang が名前になった Alt の項目。
fn value(text: &str, node: roxmltree::Node<'_, '_>, named: bool) -> Result<Value, Refused> {
    for inner in node.descendants().skip(1) {
        if inner.is_element() && declares_default(text, inner) {
            return Err(Refused::Unmeasured);
        }
    }
    match node.attribute((RDF, "parseType")) {
        Some("Resource") => return Ok(nested(Kind::XmpStruct, properties(text, node)?)),
        Some("Literal" | "Collection") => return plain(text, node),
        Some(_) => return Err(Refused::Unmeasured),
        None => {}
    }
    let Some(first) = leading(node).filter(roxmltree::Node::is_element) else {
        let empty = !has_elements(node) && !has_text(node);
        if !empty {
            return plain(text, node);
        }
        let language = node.attribute((XML, "lang")).is_some();
        let Kinds { other, unknown } = kinds(node);
        if unknown || named && language && other {
            return Err(Refused::Unmeasured);
        }
        return if other || language && !named { Ok(nested(Kind::XmpStruct, attributes(node)?)) } else { plain(text, node) };
    };
    if let Some(kind) = array_kind(first) {
        return Ok(nested(kind, array(text, first, kind)?));
    }
    if first.has_tag_name((RDF, "Description")) {
        if kinds(node).other {
            return Err(Refused::Unmeasured);
        }
        return Ok(nested(Kind::XmpStruct, properties(text, first)?));
    }
    plain(text, node)
}

/// 種類 `kind` の並び `node` の値。Alt は言語の付いた項目があれば言語の名前、ほかは番目の名前。
fn array(text: &str, node: roxmltree::Node<'_, '_>, kind: Kind) -> Result<Vec<Item>, Refused> {
    for child in node.children() {
        if child.is_text() && !trimmed(child.text().absent(Absent::NotFound, "")).is_empty() {
            return Err(Refused::Unmeasured);
        }
    }
    let mut members = Vec::new();
    let mut spoken = false;
    for member in node.children() {
        if member.is_element() {
            spoken |= member.attribute((XML, "lang")).is_some();
            members.push(member);
        }
    }
    let languages = kind == Kind::XmpAlt && spoken;
    let mut items = Vec::new();
    for (at, member) in (0_u32..).zip(members) {
        let name = match (languages, member.attribute((XML, "lang"))) {
            (false, _) => Name::Index(at),
            (true, None) => Name::Nothing,
            (true, Some(language)) if language.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') => Name::Word(language.to_owned()),
            (true, Some(_)) => return Err(Refused::Unmeasured),
        };
        items.push(Item { name, value: value(text, member, languages)? });
    }
    Ok(items)
}

/// 要素の中の文字を全て続けた文字列。初めと終わりの XML の空白は落とす。CDATA だけの中身は落とさない。
fn plain(text: &str, node: roxmltree::Node<'_, '_>) -> Result<Value, Refused> {
    let elements = has_elements(node);
    let mut joined = String::new();
    for inner in node.descendants() {
        if inner.is_text() {
            let run = inner.text().absent(Absent::NotFound, "");
            // 要素の間に空白のある中身の続け方は測っていない。
            if elements && trimmed(run).is_empty() {
                return Err(Refused::Unmeasured);
            }
            joined.push_str(run);
        }
    }
    let source = text.get(node.range()).ok_or(Refused::Unmeasured)?;
    if !source.contains("<![CDATA[") {
        return Ok(wide(trimmed(&joined)));
    }
    let inside = source.split_once('>').and_then(|(_, after)| after.rsplit_once('<')).map(|(inside, _)| inside).ok_or(Refused::Unmeasured)?;
    let only = inside.starts_with("<![CDATA[") && inside.ends_with("]]>") && inside.matches("<![CDATA[").count() == 1;
    if only || trimmed(&joined) == joined { Ok(wide(&joined)) } else { Err(Refused::Unmeasured) }
}

/// 値の形を決める初めの子: 要素・空白でない文字・注釈・処理命令。
fn leading<'a, 'input>(node: roxmltree::Node<'a, 'input>) -> Option<roxmltree::Node<'a, 'input>> {
    for child in node.children() {
        let written = child.is_text() && !trimmed(child.text().absent(Absent::NotFound, "")).is_empty();
        if child.is_element() || written || child.is_comment() || child.is_pi() {
            return Some(child);
        }
    }
    None
}

/// 中に要素があるか。
fn has_elements(node: roxmltree::Node<'_, '_>) -> bool {
    for inner in node.descendants().skip(1) {
        if inner.is_element() {
            return true;
        }
    }
    false
}

/// 中に空白でない文字があるか。
fn has_text(node: roxmltree::Node<'_, '_>) -> bool {
    for inner in node.descendants() {
        if inner.is_text() && !trimmed(inner.text().absent(Absent::NotFound, "")).is_empty() {
            return true;
        }
    }
    false
}

/// 要素の属性の種類。
struct Kinds {
    /// RDF と xml: のもの以外があるか。
    other: bool,
    /// xml:lang でない xml: のものがあるか。
    unknown: bool,
}

/// 要素 `node` の属性の種類。
fn kinds(node: roxmltree::Node<'_, '_>) -> Kinds {
    let mut kinds = Kinds { other: false, unknown: false };
    for attribute in node.attributes() {
        match attribute.namespace() {
            Some(RDF) => {}
            Some(XML) => kinds.unknown |= attribute.name() != "lang",
            Some(_) | None => kinds.other = true,
        }
    }
    kinds
}

/// 要素が rdf:Seq・Bag・Alt なら、その並びの種類。
fn array_kind(node: roxmltree::Node<'_, '_>) -> Option<Kind> {
    for (local, kind) in [("Seq", Kind::XmpSeq), ("Bag", Kind::XmpBag), ("Alt", Kind::XmpAlt)] {
        if node.has_tag_name((RDF, local)) {
            return Some(kind);
        }
    }
    None
}

/// 初めと終わりの XML の空白を落とした文字列。
fn trimmed(run: &str) -> &str {
    run.trim_matches([' ', '\t', '\r', '\n'])
}

/// UTF-16 の文字列の値。
fn wide(run: &str) -> Value {
    Value::Wide(run.encode_utf16().collect())
}

/// 入れ子の塊の値。
fn nested(kind: Kind, items: Vec<Item>) -> Value {
    Value::Block(Rc::new(Block { kind, items, broken: false, unread: None }))
}

/// 開くタグの、引用の外の部分。
fn tag<'a>(text: &'a str, node: roxmltree::Node<'_, '_>) -> impl Iterator<Item = char> + use<'a> {
    let source = text.get(node.range()).absent(Absent::PastEnd, "");
    let mut quote = None;
    source
        .chars()
        .take_while(move |&letter| {
            let open = quote.is_some() || letter != '>';
            match quote {
                Some(opened) if opened == letter => quote = None,
                None if letter == '"' || letter == '\'' => quote = Some(letter),
                Some(_) | None => {}
            }
            open
        })
}

/// 開くタグに、接頭辞の無い名前が書かれているか。
fn unprefixed(text: &str, node: roxmltree::Node<'_, '_>) -> bool {
    !tag(text, node).take_while(|letter| !letter.is_whitespace() && *letter != '/').any(|letter| letter == ':')
}

/// 開くタグが既定の名前空間 (`xmlns=`) を宣言するか。
fn declares_default(text: &str, node: roxmltree::Node<'_, '_>) -> bool {
    let mut quote = None;
    let outside: String = tag(text, node)
        .filter(|&letter| {
            if let Some(opened) = quote {
                if opened == letter {
                    quote = None;
                }
                return false;
            }
            if letter == '"' || letter == '\'' {
                quote = Some(letter);
            }
            true
        })
        .collect();
    outside.split_whitespace().any(|word| word == "xmlns" || word.starts_with("xmlns="))
}
