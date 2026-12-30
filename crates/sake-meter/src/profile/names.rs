//! 番地から、モジュールと関数の名前。

use super::*;

/// ゲストのイメージと関数の名前。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// 基底から、(名前, バイト数)。
    modules: BTreeMap<u32, (String, u32)>,
    /// アドレスから名前。
    symbols: BTreeMap<u32, String>,
}

impl Names {
    /// イメージを覚える。
    ///
    /// # 契約
    /// - 後: 番地 `at` にあるイメージの名前と大きさを覚える (同じ基底なら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    #[flux_rs::spec(fn(&mut Names, &str, Range<u32>))]
    pub fn module(&mut self, name: &str, at: Range<u32>) {
        self.modules.insert(at.start, (name.to_owned(), at.end.saturating_sub(at.start)));
    }

    /// 関数の名前を覚える。
    ///
    /// # 契約
    /// - 後: アドレス `addr` の名前を覚える (同じアドレスなら置き換える) @test(guest_frames_are_named_by_module_and_symbol)
    #[flux_rs::spec(fn(&mut Names, u32, &str))]
    pub fn symbol(&mut self, addr: u32, name: &str) {
        self.symbols.insert(addr, name.to_owned());
    }

    /// アドレスを含むイメージの中の位置 (`名前+0x位置`)。どのイメージにも無ければ `0x番地`。
    ///
    /// # 契約
    /// - 後: `addr` を含むイメージがあれば `名前+0x位置`、無ければ `0x番地` @test(guest_frames_are_named_by_module_and_symbol)
    #[must_use]
    pub fn place(&self, addr: u64) -> String {
        let known = u32::try_from(addr).ok().and_then(|addr| self.modules.range(..=addr).next_back().map(|(base, named)| (addr.wrapping_sub(*base), named)));
        match known {
            Some((at, (name, size))) if at < *size => format!("{name}+{at:#x}"),
            Some(_) | None => format!("{addr:#010x}"),
        }
    }

    /// 枠の名前 (種類の印と名前)。
    ///
    /// # 契約
    /// - 後: 種類の印 (`[段]`・`[API]`・`[入口]`・`[kome]`・`[ゲスト]`・`[参照実行]`) と名前。ゲストの関数は export の名前があれば `イメージ!名前`、無ければイメージの中の位置 @test(frame_names_are_distinct_and_read_back) @test(guest_frames_are_named_by_module_and_symbol)
    #[must_use]
    pub fn label(&self, frame: Frame) -> String {
        let name = match frame {
            Frame::Phase(phase) => format!("[段] {}", phase.name()),
            Frame::Api { module, name } => format!("[API] {module}!{name}"),
            Frame::Gate(gate) => format!("[入口] {}", gate.name()),
            Frame::Kome(op) => format!("[kome] {}", op.name()),
            Frame::Guest(Guest::Entry(addr)) => match self.symbols.get(&addr) {
                Some(symbol) => {
                    let module = self.modules.range(..=addr).next_back().map(|(_, (name, _))| name.as_str()).absent(Absent::NotFound, "?");
                    format!("[ゲスト] {module}!{symbol}")
                }
                None => format!("[ゲスト] {}", self.place(addr.into())),
            },
            Frame::Guest(Guest::Called(ret)) => format!("[ゲスト] ?({} から間接)", self.place(ret.into())),
            Frame::Guest(Guest::Page(page)) => format!("[ゲスト] 頁 {}", self.place(page.into())),
            Frame::Fallback(why) => format!("[参照実行] {}", why.name()),
        };
        clean(&name)
    }
}
