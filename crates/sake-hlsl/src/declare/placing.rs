//! 置き場所の指定と詰め方。
use super::*;

impl Compiler {
    /// `packoffset` の成分が型 `kind` に合うかを確かめ、4 バイトの単位の位置を返す。
    ///
    /// # 契約
    /// - 後: `packoffset` の成分が型 `kind` に合うかを確かめ、4 バイトの単位の位置を返す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Offset, &Type) -> u32)]
    pub(crate) fn packed(&mut self, own: &Offset, kind: &Type) -> u32 {
        let fits = own.part.is_some_and(|part| {
            let count = kind.as_number().and_then(|number| match number.shape {
                Shape::One => Some(1),
                Shape::Vector(count) => Some(u32::from(count)),
                Shape::Matrix(..) => None,
            });
            count.map(|count| part.saturating_add(count) <= 4).absent(Absent::Omitted, part == 0)
        });
        if !fits {
            let text = format!("register or offset bind {} not valid", String::from_utf8_lossy(&own.text));
            self.homeless(own.place, "X3530", text);
        }
        own.number.saturating_mul(4).saturating_add(own.part.absent(Absent::Omitted, 0))
    }

    /// 場所に合わない指定と型を確かめる。
    ///
    /// # 契約
    /// - 後: 場所に合わない指定と型を確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u8], &Head, &Type, Place) -> bool)]
    pub(super) fn fits_place(&mut self, name: &[u8], head: &Head, kind: &Type, place: Place) -> bool {
        let usage = head.usage;
        let quoted = [b"'", name, b"': "].concat();
        if self.within.is_some() {
            for (word, code, text) in [(Word::Uniform, "X3047", "uniform"), (Word::Extern, "X3006", "extern")] {
                if usage.has(word) {
                    self.wrong(place, code, &[&quoted, format!("local variables cannot be declared '{text}'").as_bytes()]);
                    return false;
                }
            }
            return true;
        }
        for (word, text) in [(Word::Uniform, "uniform"), (Word::Extern, "extern")] {
            if usage.has(Word::Static) && usage.has(word) {
                self.wrong(place, "X3007", &[&quoted, format!("{text} global variables cannot be declared 'static'").as_bytes()]);
                return false;
            }
        }
        for (word, code, text) in [(Word::Volatile, "X3008", "volatile"), (Word::Inline, "X3055", "inline")] {
            if usage.has(word) {
                self.wrong(place, code, &[&quoted, format!("global variables cannot be declared '{text}'").as_bytes()]);
                return false;
            }
        }
        let inner = kind.innermost().clone();
        let fixed = matches!(inner.kind, Kind::Text)
            || inner.as_object().is_some_and(|object| {
                object.class.effect()
                    || object.class.stream()
                    || matches!(object.class, crate::kinds::Class::Blend | crate::kinds::Class::Depth)
                    || matches!(object.class, crate::kinds::Class::Raster | crate::kinds::Class::StateBlock)
            });
        if usage.has(Word::Static) && fixed {
            let text = format!("variables of type '{inner}' cannot be declared 'static'");
            self.wrong(place, "X3007", &[&quoted, text.as_bytes()]);
            return false;
        }
        if usage.has(Word::Static) {
            return true;
        }
        if inner.as_object().is_some_and(|object| object.class.stream()) {
            self.later(place, "X3514", format!("stream object '{}' cannot be declared in the global scope", String::from_utf8_lossy(name)));
        }
        if inner.as_number().is_some_and(|number| number.scalar == Scalar::Half) {
            let text = "To treat this variable as a float, use the backwards compatibility flag.";
            let name = String::from_utf8_lossy(name);
            let text = format!("'{name}': global variables cannot use the 'half' type in {}. {text}", self.profile);
            self.later(place, "X3650", text);
        }
        true
    }

    /// 名前の後ろの `: 意味` を全部読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 名前の後ろの `: 意味` を全部読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self) -> Result<Marks, Halt>)]
    pub(crate) fn marks(&mut self) -> Result<Marks, Halt> {
        let mut marks = Marks::default();
        while self.read.at(b":")? {
            let colon = self.read.read_on()?.place;
            let token = self.read.glance(0)?;
            let text = self.read.text(&token).to_vec();
            match text.as_slice() {
                b"register" => self.register(&mut marks)?,
                b"packoffset" => self.offset(colon, &mut marks)?,
                _ => {
                    self.declarator()?;
                    marks.semantic = Some(Semantic::read(text, span(colon, self.read.last)).ok_or(Halt::Cut(Cut::Refused(Refusal::LargeNumber)))?);
                }
            }
            marks.place = Some(span(marks.place.absent(Absent::Omitted, colon), self.read.last));
        }
        Ok(marks)
    }
}
