//! 出ているパネルを開き、一覧を入れ、部品を押す。

use super::{Asking, Browser, BrowserParts, CANCEL, Entry, Filing, Item, OK, Purpose, Request};
use crate::foundation::string;
use crate::appkit::views::{Caret, Child, Ink, Kind, Look, Opening, Pressed, Refused, Screen, Style, Toggle, Wiring};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn button(title: &str) -> Kind {
    Kind::Button { title: units(title), wiring: Wiring::default(), bezel: 0, toggle: Toggle::Two(false), look: Look::Push }
}

/// `directory` の下の `name` の道。
fn join(directory: &[u8], name: &[u8]) -> Vec<u8> {
    let slash: &[u8] = if directory.ends_with(b"/") { b"" } else { b"/" };
    [directory, slash, name].concat()
}

/// `directory` の上のディレクトリ。根には無い。
fn parent(directory: &[u8]) -> Option<Vec<u8>> {
    let cut = directory.iter().rposition(|&byte| byte == b'/')?;
    let above = directory.get(..cut.max(1))?;
    (above != directory).then(|| above.to_vec())
}

/// 名前の拡張子。
fn extension(name: &[u8]) -> Option<&[u8]> {
    let dot = name.iter().rposition(|&byte| byte == b'.')?;
    // (先頭の点は拡張子でない)
    if dot == 0 {
        return None;
    }
    name.get(dot.saturating_add(1)..)
}

/// `name` の拡張子が `types` のどれか (大文字と小文字は区別しない)。`types` が空なら何でも。
fn allowed(types: &[Vec<u8>], name: &[u8]) -> bool {
    types.is_empty() || extension(name).is_some_and(|found| types.iter().any(|kind| kind.eq_ignore_ascii_case(found)))
}

impl Screen {
    /// `filing` のパネルを、部品 `parts` で出す。一覧は [`Screen::list`] で入れる。
    ///
    /// # 契約
    /// - 後: 題と決めるボタンは種類の名前で、保存のパネルは名前の欄が入力先 @test(sake-mac-core appkit::views::filing::tests::a_save_panel_saves_the_typed_name)
    pub fn open_browser(&mut self, parts: BrowserParts, filing: Filing) {
        let BrowserParts { window, content, naming, buttons: [up, cancel, accept] } = parts;
        let purpose = filing.purpose;
        self.open(Opening { window, content, style: 3 });
        if let Some(found) = self.windows.get_mut(&window) {
            found.title = units(purpose.title());
        }
        if let Some([caption, field]) = naming {
            self.place(caption, Kind::label(units("Save As:")));
            self.place(field, Kind::Field { value: filing.name.clone(), caret: Caret::after_setting(&filing.name), style: Style { editable: true, ..Style::LABEL }, ink: Ink::default() });
            self.add(Child { parent: content, child: caption });
            self.add(Child { parent: content, child: field });
        }
        for (at, title) in [(up, "Enclosing Folder"), (cancel, "Cancel"), (accept, purpose.title())] {
            self.place(at, button(title));
            self.add(Child { parent: content, child: at });
        }
        if let Some([_, field]) = naming {
            self.focus_field(field);
        }
        let list = self.number();
        self.browser = Some(Browser { parts, filing, directory: Vec::new(), list, items: Vec::new(), asking: None, request: None });
        self.show(window);
    }

    /// 出ているパネルの一覧を、ディレクトリ `directory` の `entries` にする。隠しファイルは出さない。
    ///
    /// # 契約
    /// - 後: 点で始まる名前の無い、名前の順の一覧で、何も選んでいない @test(sake-mac-core appkit::views::filing::tests::a_listing_hides_dot_files_and_sorts)
    pub fn list(&mut self, directory: Vec<u8>, mut entries: Vec<Entry>) {
        entries.retain(|entry| !entry.name.starts_with(b"."));
        entries.sort_by_key(|entry| entry.name.to_ascii_lowercase());
        let mut items = Vec::new();
        for entry in entries {
            items.push(Item { serial: self.number(), entry, picked: false });
        }
        if let Some(browser) = self.browser.as_mut() {
            (browser.directory, browser.items) = (directory, items);
        }
    }

    /// ホストがすることを取り出す。
    pub const fn take_request(&mut self) -> Option<Request> {
        match self.browser.as_mut() {
            Some(browser) => browser.request.take(),
            None => None,
        }
    }

    /// 置き換えるかの問いを、部品 `asking` で出す。
    ///
    /// # 契約
    /// - 後: 問いの間は、そのボタンだけを押せる @test(sake-mac-core appkit::views::filing::tests::saving_over_a_file_asks_first)
    pub fn ask_replace(&mut self, asking: Asking) {
        let Asking([text, cancel, replace]) = asking;
        let Some(browser) = self.browser.as_ref() else { return };
        let content = browser.parts.content;
        let question = [units("\u{201C}"), self.typed_name(), units("\u{201D} already exists. Do you want to replace it?")].concat();
        for (at, kind) in [(text, Kind::label(question)), (cancel, button("Cancel")), (replace, button("Replace"))] {
            self.place(at, kind);
            self.add(Child { parent: content, child: at });
        }
        if let Some(browser) = self.browser.as_mut() {
            browser.asking = Some(asking);
        }
    }

    /// パネルを閉じる。返すのは手放す部品の番地。
    ///
    /// # 契約
    /// - 後: パネルの窓と部品は無い @test(sake-mac-core appkit::views::filing::tests::a_save_panel_saves_the_typed_name)
    pub fn dismiss_browser(&mut self) -> Vec<u64> {
        let Some(browser) = self.browser.take() else { return Vec::new() };
        let BrowserParts { window, content, .. } = browser.parts;
        let mut removed = self.views.get(&content).map(|view| view.subviews.clone()).into_iter().flatten().collect::<Vec<_>>();
        removed.push(content);
        if self.focus.is_some_and(|focus| removed.contains(&focus)) {
            self.focus = None;
        }
        for at in &removed {
            self.views.remove(at);
        }
        self.windows.remove(&window);
        removed
    }

    /// 名前の欄の中身。
    #[must_use]
    pub fn typed_name(&self) -> Vec<u16> {
        let field = self.browser.as_ref().and_then(|browser| browser.parts.naming).map(|[_, field]| field);
        match field.and_then(|at| self.views.get(&at)).map(|view| &view.kind) {
            Some(Kind::Field { value, .. }) => value.clone(),
            Some(_) | None => self.browser.as_ref().map(|browser| browser.filing.name.clone()).into_iter().flatten().collect(),
        }
    }

    /// 部品 `at` がパネルの中にある (パネルが出ていなければ、どれも中)。
    pub(in crate::appkit::views) fn within_modal(&self, at: u64) -> bool {
        self.browser.as_ref().is_none_or(|browser| self.holds(browser.parts.content, at))
    }

    /// パネルが出ている間の、番号 `serial` を押すこと。パネルの名前の欄は `None` で、普通の欄として扱う。
    pub(in crate::appkit::views) fn press_browser(&mut self, serial: u32) -> Option<Result<Pressed, Refused>> {
        let browser = self.browser.as_ref()?;
        let found = self.views.iter().find(|(_, view)| view.serial == serial).map(|(&at, _)| at);
        if let Some(Asking([_, cancel, replace])) = browser.asking {
            return Some(match found {
                Some(at) if at == cancel => Ok(self.keep()),
                Some(at) if at == replace => Ok(self.replace()),
                Some(_) | None => Err(Refused::BehindModal),
            });
        }
        if let Some(index) = browser.items.iter().position(|item| item.serial == serial) {
            return Some(self.press_item(index));
        }
        let [up, cancel, accept] = browser.parts.buttons;
        let field = browser.parts.naming.map(|[_, field]| field);
        match found {
            Some(at) if at == up => Some(match parent(&browser.directory) {
                Some(above) => Ok(self.request(Request::Enter(above))),
                None => Err(Refused::Disabled),
            }),
            Some(at) if at == cancel => Some(Ok(self.request(Request::Done { response: CANCEL, chosen: Vec::new() }))),
            Some(at) if at == accept => Some(self.accept()),
            Some(at) if Some(at) == field => None,
            Some(_) | None => Some(Err(Refused::BehindModal)),
        }
    }

    fn request(&mut self, request: Request) -> Pressed {
        if let Some(browser) = self.browser.as_mut() {
            browser.request = Some(request);
        }
        Pressed::Nothing
    }

    /// 一覧の `index` 番目を押す。ディレクトリは選べれば選び、選んだものをもう一度押すか選べなければ中に入る。
    fn press_item(&mut self, index: usize) -> Result<Pressed, Refused> {
        let browser = self.browser.as_ref().ok_or(Refused::NotPressable)?;
        let item = browser.items.get(index).ok_or(Refused::NotPressable)?;
        let (choosing, purpose) = (browser.filing.choosing, browser.filing.purpose);
        let chooses = matches!(purpose, Purpose::Open) && if item.entry.directory { choosing.directories && !item.picked } else { choosing.files && allowed(&browser.filing.types, &item.entry.name) };
        if chooses {
            let multiple = choosing.multiple;
            if let Some(browser) = self.browser.as_mut() {
                for (at, other) in browser.items.iter_mut().enumerate() {
                    // (複数を選べるときは、押すたびに付け外しする)
                    if at == index {
                        other.picked = !multiple || !other.picked;
                    } else if !multiple {
                        other.picked = false;
                    }
                }
            }
            return Ok(Pressed::Nothing);
        }
        if item.entry.directory {
            let into = join(&browser.directory, &item.entry.name);
            return Ok(self.request(Request::Enter(into)));
        }
        // (保存のパネルでは、同じ種類のファイルを押すと名前の欄がその名前になる)
        match (purpose, browser.parts.naming) {
            (Purpose::Save, Some([_, field])) if allowed(&browser.filing.types, &item.entry.name) => {
                let name = String::from_utf8_lossy(&item.entry.name).encode_utf16().collect();
                self.assign(field, name);
                Ok(Pressed::Nothing)
            }
            (Purpose::Open | Purpose::Save, _) => Err(Refused::Disabled),
        }
    }

    /// 決めるボタンを押す。
    fn accept(&mut self) -> Result<Pressed, Refused> {
        let browser = self.browser.as_ref().ok_or(Refused::NotPressable)?;
        match browser.filing.purpose {
            Purpose::Open => {
                let mut chosen = Vec::new();
                for item in &browser.items {
                    if item.picked {
                        chosen.push(join(&browser.directory, &item.entry.name));
                    }
                }
                if chosen.is_empty() {
                    // (何も選ばないでディレクトリを選ぶパネルを決めると、開いているディレクトリ)
                    if !browser.filing.choosing.directories {
                        return Err(Refused::Disabled);
                    }
                    chosen.push(browser.directory.clone());
                }
                Ok(self.request(Request::Done { response: OK, chosen }))
            }
            Purpose::Save => {
                let (path, exists) = self.saving()?;
                Ok(self.request(if exists { Request::Ask } else { Request::Done { response: OK, chosen: vec![path] } }))
            }
        }
    }

    /// 保存のパネルが決める道と、そこに既にファイルがあるか。
    fn saving(&self) -> Result<(Vec<u8>, bool), Refused> {
        let browser = self.browser.as_ref().ok_or(Refused::NotPressable)?;
        let mut name = string::utf8(&self.typed_name()).ok_or(Refused::Unmeasured)?;
        if name.is_empty() {
            return Err(Refused::Disabled);
        }
        // (`/` のある名前、点で始まる名前は実機の扱いを測っていない)
        if name.contains(&b'/') || name.starts_with(b".") {
            return Err(Refused::Unmeasured);
        }
        if !allowed(&browser.filing.types, &name) {
            // (別の拡張子の付いた名前は、実機の扱いを測っていない)
            if extension(&name).is_some() {
                return Err(Refused::Unmeasured);
            }
            if let Some(first) = browser.filing.types.first() {
                name.push(b'.');
                name.extend_from_slice(first);
            }
        }
        // (APFS の初めの形は大文字と小文字を区別しない)
        let there = browser.items.iter().find(|item| item.entry.name.eq_ignore_ascii_case(&name));
        if there.is_some_and(|item| item.entry.directory) {
            return Err(Refused::Unmeasured);
        }
        Ok((join(&browser.directory, &name), there.is_some()))
    }

    /// 置き換えの問いを消す。
    fn keep(&mut self) -> Pressed {
        let Some(Asking(parts)) = self.browser.as_mut().and_then(|browser| browser.asking.take()) else { return Pressed::Nothing };
        let content = self.browser.as_ref().map(|browser| browser.parts.content);
        if let Some(view) = content.and_then(|content| self.views.get_mut(&content)) {
            view.subviews.retain(|below| !parts.contains(below));
        }
        for at in parts {
            self.views.remove(&at);
        }
        Pressed::Nothing
    }

    /// 置き換える。
    fn replace(&mut self) -> Pressed {
        let path = self.saving().map(|(path, _)| path);
        self.keep();
        match path {
            Ok(path) => self.request(Request::Done { response: OK, chosen: vec![path] }),
            Err(_) => Pressed::Nothing,
        }
    }
}
