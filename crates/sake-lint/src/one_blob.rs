//! 規則 `one-blob`: ID3DBlob の IID は win/d3dcompiler/blob.rs だけに書く。
//!
//! ID3DBlob・ID3D10Blob・ID3DXBuffer は同じ IID と同じ方法のオブジェクトで、d3dcompiler_47・d3dx9・d3d10・d3d12 が作る。d3dx9 が自分の
//! 写しを持っていたので、NULL の出力先への照会の答え (guest/asmps10.golden の query.null_out) が d3dx9 の側だけ抜けていた。DLL ごとの写しは
//! 必ず IID を書くので、IID の先頭の語をその一つのファイルの外で探す。

use syn::visit::Visit;

use crate::{Repo, Report, Rule};

/// 規則の当たるディレクトリ。
const WIN: &str = "crates/sake/src/win/";
/// ID3DBlob を実装する唯一のファイル。
const HOME: &str = "crates/sake/src/win/d3dcompiler/blob.rs";
/// IID_ID3DBlob の先頭の語。
const DATA1: u32 = 0x8BA5_FB08;

/// IID の先頭の語を書いた数を集める。
struct Finds {
    found: Vec<usize>,
}

impl<'ast> Visit<'ast> for Finds {
    fn visit_lit_int(&mut self, lit: &'ast syn::LitInt) {
        if lit.base10_parse::<u32>().is_ok_and(|value| value == DATA1) {
            self.found.push(lit.span().start().line);
        }
    }
}

/// IID が一つのファイルにだけある。
fn one_blob(repo: &Repo, report: &mut Report) {
    let mut homes = 0usize;
    for (path, text) in repo.under(WIN, ".rs") {
        let Ok(file) = syn::parse_file(text) else { continue };
        let mut finds = Finds { found: Vec::new() };
        finds.visit_file(&file);
        for line in finds.found {
            if path == HOME {
                homes = homes.saturating_add(1);
            } else {
                report.add(path, line, format!("ID3DBlob の IID を書いている (ID3DBlob は {HOME} の一つだけ。結果のバイト列は needs.rs から blob::put で渡す)"));
            }
        }
    }
    if homes != 1 {
        report.add(HOME, 1, format!("ID3DBlob の IID が {homes} 個ある (一つだけ書く)"));
    }
}

/// 規則 one-blob と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "one-blob",
    kind: crate::Kind::Structure,
    about: "ID3DBlob (ID3DXBuffer) は win/d3dcompiler/blob.rs の一つだけが実装し、他の DLL は needs.rs から blob::put で作る",
    check: one_blob,
    breaks: &[
        |repo| repo.edit("crates/sake/src/win/d3dx9/api.rs", |text| format!("{text}\nconst IID_ID3DXBUFFER: [u8; 16] = guid(0x8BA5_FB08, 0x5195, 0x40E2, [0xAC, 0x58, 0x0D, 0x98, 0x9C, 0x3A, 0x01, 0x02]);\n")),
        |repo| repo.edit("crates/sake/src/win/d3dx9/needs.rs", |text| format!("{text}\nconst DATA1: u32 = 2_342_910_728;\n")),
        |repo| repo.edit(HOME, |text| text.replace("0x8BA5_FB08", "0x8BA5_FB09")),
    ],
};
