//! COM の仮想関数の表 (crates/sake/src/win の ddraw・d3d8・d3d9 の vtables.rs) の約束:
//!
//! - 方法の並びは、SDK の宣言の順を写したゲストのヘッダ (guest/ddraw.h の関数の表、guest/d3d8.h と
//!   guest/d3d9.h の番号の列挙。どちらも後の注記がインターフェイスの名前) と同じ。並びがずれると、ゲストの呼んだ方法と違う方法が動く。
//! - 表の各行の名前の前半 (`インターフェイス::`) は、その表のインターフェイスの名前。
//! - 表はどれも crates/sake/src/win/ole32/com.rs の INTERFACES にある (無ければ境界の入口を作れない)。

use crate::{Repo, Report};

/// 仮想関数の表。
pub(crate) const VTABLES_RS: &str = "crates/sake/src/win/ddraw/vtables.rs";
/// インターフェイスの一覧。
pub(crate) const COM_RS: &str = "crates/sake/src/win/ole32/com.rs";
/// ゲストのヘッダ。
pub(crate) const DDRAW_H: &str = "guest/ddraw.h";
/// Direct3D 8 の仮想関数の表。
const D3D8_VTABLES_RS: &str = "crates/sake/src/win/d3d8/vtables.rs";
/// Direct3D 8 のゲストのヘッダ。
const D3D8_H: &str = "guest/d3d8.h";
/// Direct3D 9 の仮想関数の表。
const D3D9_VTABLES_RS: &str = "crates/sake/src/win/d3d9/vtables.rs";
/// Direct3D 9 のゲストのヘッダ。
const D3D9_H: &str = "guest/d3d9.h";
/// Direct2D の表。
const D2D1_VTABLES_RS: &str = "crates/sake/src/win/d2d1/vtables.rs";
/// Direct2D の描画先と、描画先の作る物の表。
const D2D1_TARGETS_RS: &str = "crates/sake/src/win/d2d1/vtables/targets.rs";
/// Direct2D のゲストのヘッダ。
const D2D_H: &str = "guest/d2d.h";
/// 表のファイルの並びとヘッダの組: ((表、一覧での表の道) の並び、ヘッダ)。
const PAIRS: [(&[(&str, &str)], &str); 4] = [
    (&[(VTABLES_RS, "&crate::win::ddraw::vtables::")], DDRAW_H),
    (&[(D3D8_VTABLES_RS, "&crate::win::d3d8::vtables::")], D3D8_H),
    (&[(D3D9_VTABLES_RS, "&crate::win::d3d9::vtables::")], D3D9_H),
    (&[(D2D1_VTABLES_RS, "&crate::win::d2d1::vtables::"), (D2D1_TARGETS_RS, "&crate::win::d2d1::vtables::targets::")], D2D_H),
];
/// 番号の列挙の最初の名前の終わり (前が、その列挙の名前の頭)。
const FIRST: &str = "QUERY_INTERFACE,";

/// 比べるための名前 (小文字、下線なし)。
fn normal(name: &str) -> String {
    name.chars().filter(|c| *c != '_').map(|c| c.to_ascii_lowercase()).collect()
}

/// Rust の表: (静的な項目の名前、インターフェイスの名前、行の番号と方法の名前の列)。
struct Table {
    item: String,
    name: String,
    line: usize,
    slots: Vec<(usize, String)>,
}

fn tables(text: &str) -> Vec<Table> {
    let mut found: Vec<Table> = Vec::new();
    for (at, line) in text.lines().enumerate() {
        let line_no = at.saturating_add(1);
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub static ")
            && let Some((item, kind)) = rest.split_once(':')
            && kind.trim_start().starts_with("Interface")
        {
            found.push(Table { item: item.trim().to_owned(), name: String::new(), line: line_no, slots: Vec::new() });
        } else if let Some(table) = found.last_mut() {
            if let Some(name) = trimmed.strip_prefix("name: \"").and_then(|rest| rest.strip_suffix("\",")) {
                name.clone_into(&mut table.name);
            } else if trimmed.starts_with("Slot::")
                && let Some(full) = trimmed.split('"').skip(1).step_by(2).find(|part| part.contains("::"))
            {
                table.slots.push((line_no, full.to_owned()));
            }
        }
    }
    found
}

/// ヘッダの表: インターフェイスの名前から、方法の名前の列へ。関数の表 (`METHOD(..)`) と、番号の列挙 (最初の名前の頭を
/// 全ての名前から取る) を読む。
fn header(text: &str) -> Vec<(String, Vec<String>)> {
    let mut found = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut head = "";
    for line in text.lines().map(str::trim) {
        if line == "typedef struct {" || line == "enum {" {
            current.clear();
            head = "";
        } else if let Some(first) = line.strip_suffix(FIRST) {
            head = first;
            current.push("queryinterface".to_owned());
        } else if !head.is_empty()
            && let Some(method) = line.strip_suffix(',')
        {
            // 頭の違う名前はそのまま残し、表と違う名前として見つける。
            current.push(normal(method.strip_prefix(head).unwrap_or(method)));
        } else if line.starts_with("UNKNOWN(") {
            current.extend(["queryinterface", "addref", "release"].map(str::to_owned));
        } else if let Some(rest) = line.strip_prefix("METHOD(") {
            current.push(normal(rest.split(',').next().unwrap_or("")));
        } else if line.starts_with('}')
            && let Some(interface) = line.split("/* ").nth(1).and_then(|rest| rest.strip_suffix(" */"))
        {
            found.push((interface.to_owned(), std::mem::take(&mut current)));
        }
    }
    found
}

/// 仮想関数の表はゲストのヘッダと同じ並びで、名前の前半は表のインターフェイスで、全て一覧にある。
pub(crate) fn com_vtables(repo: &Repo, report: &mut Report) {
    for (files, header) in PAIRS {
        pair(repo, report, files, header);
    }
}

/// 一つのファイルの表を読み、名前の前半と、全ての表が一覧にあることを確かめる。
fn listed_tables(repo: &Repo, report: &mut Report, vtables: &str, path: &str) -> Vec<Table> {
    let tables = tables(repo.text(vtables));
    if tables.is_empty() {
        report.add(vtables, 1, "仮想関数の表を読めない");
    }
    let listed = repo.text(COM_RS);
    for table in &tables {
        if !listed.contains(&format!("{path}{},", table.item)) {
            report.add(COM_RS, 1, format!("{} が INTERFACES に無い", table.item));
        }
        for (line, full) in &table.slots {
            if full.split_once("::").is_none_or(|(interface, _)| interface != table.name) {
                report.add(vtables, *line, format!("{full} は {} の表にある", table.name));
            }
        }
    }
    tables
}

/// 一組の表のファイルとヘッダを確かめる。
fn pair(repo: &Repo, report: &mut Report, files: &[(&str, &str)], header_h: &str) {
    let mut tables: Vec<(&str, Table)> = Vec::new();
    for (vtables, path) in files {
        tables.extend(listed_tables(repo, report, vtables, path).into_iter().map(|table| (*vtables, table)));
    }
    let declared = header(repo.text(header_h));
    if declared.is_empty() {
        report.add(header_h, 1, "仮想関数の表 (注記つき) を読めない");
    }
    for (interface, methods) in declared {
        let Some((vtables, table)) = tables.iter().find(|(_, table)| table.name == interface) else {
            report.add(header_h, 1, format!("{interface} の表が Rust の表のファイルに無い"));
            continue;
        };
        if methods.len() > table.slots.len() {
            report.add(vtables, table.line, format!("{interface} の表がヘッダの {} 個より短い", methods.len()));
        }
        for (at, (method, (line, full))) in methods.iter().zip(&table.slots).enumerate() {
            let ours = normal(full.split_once("::").map_or(full.as_str(), |(_, method)| method));
            if ours != *method {
                report.add(vtables, *line, format!("{interface} の {at} 番目はヘッダでは {method}、表では {full}"));
            }
        }
    }
}

/// 自己試験: 二つの方法の並びを入れ替える。
pub(crate) fn swapped(repo: &mut Repo) {
    repo.edit(VTABLES_RS, |text| {
        text.replacen(
            "        Slot::Api(api!(Ddraw, \"IDirectDrawSurface7::Lock\", lock)),\n        Slot::Api(api!(Ddraw, \"IDirectDrawSurface7::ReleaseDC\", release_dc)),\n",
            "        Slot::Api(api!(Ddraw, \"IDirectDrawSurface7::ReleaseDC\", release_dc)),\n        Slot::Api(api!(Ddraw, \"IDirectDrawSurface7::Lock\", lock)),\n",
            1,
        )
    });
}

/// ゲストと受け渡す DirectDraw の構造体。
pub(crate) const DESC_RS: &str = "crates/sake/src/win/ddraw/desc.rs";
/// DirectDraw の互換層。
const DDRAW_DIR: &str = "crates/sake/src/win/ddraw/";
/// 構造体の中の位置を数で書いて読む道 (DDSCAPS2 の caps2 を 4 バイトずれた所で見た誤りの元)。
const OFFSETS: [&str; 3] = ["fn word_at(", "word_at(&", "_at(desc, "];
/// desc.rs の大きさの表明 (ddraw.h の sizeof)。
const SIZES: &str = "const _: () = assert!(DESC_LEN == 124 && FORMAT_LEN == 32 && FX_LEN == 100";

/// DirectDraw の構造体は desc.rs の型 (欄を宣言の順に読み書きする) だけで読み書きし、位置を数で書かない。
pub fn ddraw_layout(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(DDRAW_DIR, ".rs") {
        if path == DESC_RS {
            continue;
        }
        for (at, line) in text.lines().enumerate() {
            if OFFSETS.iter().any(|offset| line.contains(offset)) || (line.contains("const DESC_") && !line.contains("use ")) {
                report.add(path, at.saturating_add(1), "構造体の欄を位置の数で読んでいる。desc.rs の型 (Layout) で読む");
            }
        }
    }
    if !repo.text(DESC_RS).contains(SIZES) {
        report.add(DESC_RS, 1, "構造体の大きさを ddraw.h の sizeof と照合する const の表明が無い");
    }
}

/// 自己試験: 位置の数で語を読む関数を戻す。
pub(crate) fn offset_reader(repo: &mut Repo) {
    repo.append("crates/sake/src/win/ddraw/api.rs", &["pub(super) fn word", "_at(bytes: &[u8], at: usize) -> u32 { 0 }"].concat());
}

/// 規則 com-vtables と、それが検出しなければならない壊し方。
pub(crate) const VTABLES_RULE: crate::Rule = crate::Rule {
    id: "com-vtables", kind: crate::Kind::Ledger,
    about: "COM の仮想関数の表は SDK の順 (guest/ddraw.h・guest/d3d8.h・guest/d3d9.h・guest/d2d.h) と同じ並びで、行の名前は表のインターフェイスのもので、全て com.rs の一覧にある",
    check: com_vtables,
    breaks: &[
        swapped,
        |repo| repo.edit(VTABLES_RS, |text| text.replacen("\"IDirectDrawSurface7::Flip\"", "\"IDirectDraw7::Flip\"", 1)),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::ddraw::vtables::IDIRECTDRAWCLIPPER,\n", "", 1)),
        |repo| repo.edit(DDRAW_H, |text| text.replacen("METHOD(get_caps, DD *self", "METHOD(get_kaps, DD *self", 1)),
        |repo| repo.edit(VTABLES_RS, |text| text.replacen("        Slot::Api(api!(Ddraw, \"IDirectDrawClipper::SetClipList\", set_clip_list)),\n", "", 1)),
        |repo| repo.edit(D3D8_VTABLES_RS, |text| {
            text.replacen("        Slot::Missing(\"IDirect3DDevice8::DrawRectPatch\"),\n        Slot::Missing(\"IDirect3DDevice8::DrawTriPatch\"),\n", "        Slot::Missing(\"IDirect3DDevice8::DrawTriPatch\"),\n        Slot::Missing(\"IDirect3DDevice8::DrawRectPatch\"),\n", 1)
        }),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::d3d8::vtables::IDIRECT3DSWAPCHAIN8,\n", "", 1)),
        |repo| repo.edit(D3D8_H, |text| text.replacen("    TEXTURE8_LOCK_RECT,\n", "", 1)),
        |repo| repo.edit(D3D9_VTABLES_RS, |text| {
            text.replacen("        Slot::Missing(\"IDirect3DDevice9::SetDialogBoxMode\"),\n        Slot::Missing(\"IDirect3DDevice9::SetGammaRamp\"),\n", "        Slot::Missing(\"IDirect3DDevice9::SetGammaRamp\"),\n        Slot::Missing(\"IDirect3DDevice9::SetDialogBoxMode\"),\n", 1)
        }),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::d3d9::vtables::IDIRECT3DSTATEBLOCK9,\n", "", 1)),
        |repo| repo.edit(D3D9_H, |text| text.replacen("    TEXTURE9_LOCK_RECT,\n", "", 1)),
        |repo| repo.edit(D2D1_VTABLES_RS, |text| {
            text.replacen("        Slot::Api(api!(D2d1, \"ID2D1StrokeStyle1::GetMiterLimit\", get_miter_limit)),\n        Slot::Api(api!(D2d1, \"ID2D1StrokeStyle1::GetLineJoin\", get_line_join)),\n", "        Slot::Api(api!(D2d1, \"ID2D1StrokeStyle1::GetLineJoin\", get_line_join)),\n        Slot::Api(api!(D2d1, \"ID2D1StrokeStyle1::GetMiterLimit\", get_miter_limit)),\n", 1)
        }),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::d2d1::vtables::ID2D1GEOMETRYSINK,\n", "", 1)),
        |repo| repo.edit(D2D_H, |text| text.replacen("    SINK_END_FIGURE,\n", "", 1)),
        // 分けたファイルの表も、並びと名前と一覧を見る。
        |repo| repo.edit(D2D1_TARGETS_RS, |text| text.replacen("\"ID2D1Bitmap::CopyFromBitmap\"", "\"ID2D1Bitmap::CopyFromMemory\"", 1)),
        |repo| repo.edit(D2D1_TARGETS_RS, |text| text.replacen("\"ID2D1Device::GetFactory\"", "\"ID2D1Bitmap::GetFactory\"", 1)),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::d2d1::vtables::targets::ID2D1DEVICE,\n", "", 1)),
        |repo| repo.edit(D2D_H, |text| text.replacen("    TARGET_FLUSH,\n", "", 1)),
    ],
};
