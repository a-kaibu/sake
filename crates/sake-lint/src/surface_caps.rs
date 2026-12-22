//! 規則 `surface-caps`: DirectDraw の面の性質 (DDSCAPS) の値は、`Surface::caps` と、場所と種類の型 (`ddraw/memory.rs`) だけが作る。
//!
//! 体験版 9ecf で、`IDirectDrawSurface7::GetCaps` は決まった二つの値 (テクスチャなら 0x1000、他は 0x10004040) のどちらかを書き、システムメモリの面も
//! ビデオメモリだと答えていた。Windows 実機 (guest/ddtexmem.golden) では GetSurfaceDesc と同じ性質になる。ここは、面のメモリの場所の旗を
//! まとめて書いた 16 進の数 (DDSCAPS_VIDEOMEMORY と、DDSCAPS_LOCALVIDMEM か DDSCAPS_NONLOCALVIDMEM) を win/ddraw/ の他の所で探す。

use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 規則の当たるディレクトリ。
const DDRAW: &str = "crates/sake/src/win/ddraw/";

/// 面の場所の旗: DDSCAPS_VIDEOMEMORY と、その詳しい場所 (LOCALVIDMEM・NONLOCALVIDMEM)。
const VIDEO: u32 = 0x4000;
const PLACES: u32 = 0x3000_0000;
/// 場所の旗と下の 16 ビット (種類・VISIBLE など) の他にも旗の立つ数は、面の性質でない (GUID・DDCAPS・HRESULT)。
const FLAGS: u32 = PLACES | 0x0000_FFFF;

/// 場所の旗をまとめて書いた数を集める。
struct Finds {
    found: Vec<usize>,
}

impl<'ast> Visit<'ast> for Finds {
    fn visit_lit_int(&mut self, lit: &'ast syn::LitInt) {
        let hex = lit.to_string().to_ascii_lowercase().starts_with("0x");
        let caps = lit.base10_parse::<u32>().is_ok_and(|value| value & VIDEO != 0 && value & PLACES != 0 && value & !FLAGS == 0);
        if hex && caps {
            self.found.push(lit.span().start().line);
        }
    }
}

/// 面の性質の値を、面の状態からでなく数で書かない。
fn surface_caps(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(DDRAW, ".rs") {
        let Ok(file) = syn::parse_file(text) else { continue };
        let mut finds = Finds { found: Vec::new() };
        finds.visit_file(&file);
        for line in finds.found {
            report.add(path, line, "面のメモリの場所 (DDSCAPS) を数で書いている (Surface::caps か memory::Memory::caps を使う)");
        }
    }
}

/// 規則 surface-caps と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "surface-caps",
    kind: crate::Kind::Structure,
    about: "DirectDraw の面の性質は Surface::caps と memory.rs の型だけが作る (決まった数を答えると、システムメモリの面までビデオメモリだと答える)",
    check: surface_caps,
    breaks: &[
        |repo| repo.edit("crates/sake/src/win/ddraw/surface.rs", |text| text.replacen("[caps, caps2, caps3, caps4].get(", "[0x1000_4040, caps2, caps3, caps4].get(", 1)),
        |repo| repo.edit("crates/sake/src/win/ddraw/surface.rs", |text| text.replacen("[caps, caps2, caps3, caps4].get(", "[if caps & 0x1000 != 0 { 0x2000_5000u32 } else { caps }, caps2, caps3, caps4].get(", 1)),
    ],
};
