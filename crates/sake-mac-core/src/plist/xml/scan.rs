//! XML の読み進め: 要素の始まりと終わり、文字の中身。宣言・`DOCTYPE`・注釈は読み飛ばす。

use sake_num::{Absent, OrAbsent as _};

use super::Broken;

/// 開いた要素。
pub(super) struct Tag {
    pub(super) name: String,
    /// `<name/>` の形。
    empty: bool,
}

/// まだ読んでいない残り。
pub(super) struct Scan<'a>(&'a str);

impl<'a> Scan<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self(text.strip_prefix('\u{feff}').absent(Absent::NotFound, text))
    }

    /// `end` まで (`end` も) 読み飛ばし、その前を返す。
    fn until(&mut self, end: &str) -> Result<&'a str, Broken> {
        let (before, after) = self.0.split_once(end).ok_or(Broken::Short)?;
        self.0 = after;
        Ok(before)
    }

    fn eat(&mut self, start: &str) -> bool {
        match self.0.strip_prefix(start) {
            Some(rest) => {
                self.0 = rest;
                true
            }
            None => false,
        }
    }

    /// 空白、宣言、`DOCTYPE`、注釈を読み飛ばす。
    fn skip(&mut self) -> Result<(), Broken> {
        loop {
            self.0 = self.0.trim_start();
            if self.eat("<?") {
                self.until("?>")?;
            } else if self.eat("<!--") {
                self.until("-->")?;
            } else if self.eat("<!DOCTYPE") {
                self.until(">")?;
            } else {
                return Ok(());
            }
        }
    }

    /// 次の始まりの札。残りが無ければ `None`。
    pub(super) fn open(&mut self) -> Result<Option<Tag>, Broken> {
        self.skip()?;
        if self.0.is_empty() {
            return Ok(None);
        }
        if !self.eat("<") || self.0.starts_with('/') {
            return Err(Broken::Shape);
        }
        let inside = self.until(">")?;
        let (inside, empty) = match inside.strip_suffix('/') {
            Some(rest) => (rest, true),
            None => (inside, false),
        };
        // (属性は `plist` の版だけで、値に関わらない)
        let name = inside.split_whitespace().next().ok_or(Broken::Shape)?;
        Ok(Some(Tag { name: name.to_owned(), empty }))
    }

    /// `parent` の終わりの札を読めば真。
    fn closing(&mut self, parent: &Tag) -> Result<bool, Broken> {
        self.skip()?;
        let Some(rest) = self.0.strip_prefix("</").and_then(|rest| rest.strip_prefix(parent.name.as_str())) else { return Ok(false) };
        self.0 = rest.trim_start().strip_prefix('>').ok_or(Broken::Shape)?;
        Ok(true)
    }

    /// `parent` の次の子。終わりの札を読めば `None`。
    pub(super) fn child(&mut self, parent: &Tag) -> Result<Option<Tag>, Broken> {
        if parent.empty || self.closing(parent)? {
            return Ok(None);
        }
        self.open()?.map(Some).ok_or(Broken::Short)
    }

    /// `parent` の終わりの札を読む。
    pub(super) fn end(&mut self, parent: &Tag) -> Result<(), Broken> {
        if parent.empty || self.closing(parent)? { Ok(()) } else { Err(Broken::Shape) }
    }

    /// 中身の無い要素を終える。
    pub(super) fn empty(&mut self, tag: &Tag) -> Result<(), Broken> {
        self.end(tag)
    }

    /// 要素の文字の中身。参照と `CDATA` を解き、終わりの札を読む。
    pub(super) fn text(&mut self, tag: &Tag) -> Result<String, Broken> {
        let mut out = String::new();
        if tag.empty {
            return Ok(out);
        }
        loop {
            let at = self.0.find(['<', '&']).ok_or(Broken::Short)?;
            let (plain, rest) = self.0.split_at_checked(at).ok_or(Broken::Short)?;
            out.push_str(plain);
            self.0 = rest;
            if self.eat("&") {
                let name = self.until(";")?;
                out.push(reference(name)?);
            } else if self.eat("<!--") {
                self.until("-->")?;
            } else if self.eat("<![CDATA[") {
                out.push_str(self.until("]]>")?);
            } else if self.eat("</") {
                let name = self.until(">")?;
                return if name.trim_end() == tag.name { Ok(out) } else { Err(Broken::Shape) };
            } else {
                return Err(Broken::Shape);
            }
        }
    }

    /// 残りは空白と注釈だけ。
    pub(super) fn finish(&mut self) -> Result<(), Broken> {
        self.skip()?;
        if self.0.is_empty() { Ok(()) } else { Err(Broken::Shape) }
    }
}

/// `&name;` の文字。
fn reference(name: &str) -> Result<char, Broken> {
    let code = match name {
        "lt" => return Ok('<'),
        "gt" => return Ok('>'),
        "amp" => return Ok('&'),
        "apos" => return Ok('\''),
        "quot" => return Ok('"'),
        _ => match name.strip_prefix("#x") {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => name.strip_prefix('#').ok_or(Broken::Shape)?.parse(),
        },
    };
    code.ok().and_then(char::from_u32).ok_or(Broken::Shape)
}
