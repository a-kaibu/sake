//! COM の仮想関数の表 (crates/sake/src/win/{ddraw,d3d8,d3d9,dxgi,d3d11}/vtables.rs とその下) の約束:
//!
//! - 方法の並びは、SDK の宣言の順を写したゲストのヘッダ (guest/ddraw.h の関数の表、guest/d3d8.h・guest/d3d9.h・guest/dxgi.h・guest/d3d11.h・
//!   guest/wmi.h・guest/wasapi.h の番号の列挙。どちらも後の注記がインターフェイスの名前) と同じ。並びがずれると、ゲストの呼んだ方法と違う方法が動く。
//! - 表の各行の名前の前半 (`インターフェイス::`) は、その表のインターフェイスの名前。
//! - 表はどれも crates/sake/src/win/ole32/com.rs の INTERFACES にある (無ければ境界の入口を作れない)。

use crate::{Repo, Report};

/// 仮想関数の表。
pub(crate) const VTABLES_RS: &str = "crates/sake/src/win/ddraw/vtables.rs";
/// インターフェイスの一覧。
pub(crate) const COM_RS: &str = "crates/sake/src/win/ole32/com.rs";
/// 互換層。
const WIN_DIR: &str = "crates/sake/src/win/";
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
/// DXGI の仮想関数の表。
const DXGI_VTABLES_RS: &str = "crates/sake/src/win/dxgi/vtables.rs";
/// DXGI のゲストのヘッダ。
const DXGI_H: &str = "guest/dxgi.h";
/// Direct3D 11 の仮想関数の表。
const D3D11_VTABLES_RS: &str = "crates/sake/src/win/d3d11/vtables.rs";
/// 直ちの文脈の仮想関数の表。
const D3D11_CONTEXT_RS: &str = "crates/sake/src/win/d3d11/vtables/context.rs";
/// Direct3D 11 のゲストのヘッダ。
const D3D11_H: &str = "guest/d3d11.h";
/// WMI の仮想関数の表。
const WMI_VTABLES_RS: &str = "crates/sake/src/win/ole32/wmi/vtables.rs";
/// WMI のゲストのヘッダ。
const WMI_H: &str = "guest/wmi.h";
/// 音の終端と WASAPI の仮想関数の表。
const WASAPI_VTABLES_RS: &str = "crates/sake/src/win/winmm/wasapi/vtables.rs";
/// WASAPI のゲストのヘッダ。
const WASAPI_H: &str = "guest/wasapi.h";
/// Direct2D の表。
const D2D1_VTABLES_RS: &str = "crates/sake/src/win/d2d1/vtables.rs";
/// Direct2D の描画先と、描画先の作る物の表。
const D2D1_TARGETS_RS: &str = "crates/sake/src/win/d2d1/vtables/targets.rs";
/// Direct2D のゲストのヘッダ。
const D2D_H: &str = "guest/d2d.h";
/// 表とヘッダの組: (表のファイル、一覧での表の道、ヘッダ)。
const PAIRS: [(&[&str], &str, &str); 8] = [
    (&[VTABLES_RS], "&crate::win::ddraw::vtables::", DDRAW_H),
    (&[D3D8_VTABLES_RS], "&crate::win::d3d8::vtables::", D3D8_H),
    (&[D3D9_VTABLES_RS], "&crate::win::d3d9::vtables::", D3D9_H),
    (&[DXGI_VTABLES_RS], "&crate::win::dxgi::vtables::", DXGI_H),
    (&[D3D11_VTABLES_RS, D3D11_CONTEXT_RS], "&crate::win::d3d11::vtables::", D3D11_H),
    (&[WMI_VTABLES_RS], "&crate::win::ole32::wmi::vtables::", WMI_H),
    (&[WASAPI_VTABLES_RS], "&crate::win::winmm::wasapi::vtables::", WASAPI_H),
    (&[D2D1_VTABLES_RS, D2D1_TARGETS_RS], "&crate::win::d2d1::vtables::", D2D_H),
];
/// 番号の列挙の最初の名前の終わり (前が、その列挙の名前の頭)。
const FIRST: &str = "QUERY_INTERFACE,";

/// 比べるための名前 (小文字、下線なし)。
fn normal(name: &str) -> String {
    name.chars().filter(|c| *c != '_').map(|c| c.to_ascii_lowercase()).collect()
}

/// Rust の表: (ファイル、静的な項目の名前、インターフェイスの名前、行の番号と方法の名前の列)。
struct Table {
    file: &'static str,
    item: String,
    name: String,
    line: usize,
    slots: Vec<(usize, String)>,
}

fn tables(file: &'static str, text: &str) -> Vec<Table> {
    let mut found: Vec<Table> = Vec::new();
    for (at, line) in text.lines().enumerate() {
        let line_no = at.saturating_add(1);
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub static ")
            && let Some((item, kind)) = rest.split_once(':')
            && kind.trim_start().starts_with("Interface")
        {
            found.push(Table { file, item: item.trim().to_owned(), name: String::new(), line: line_no, slots: Vec::new() });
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
    for (files, path, header) in PAIRS {
        pair(repo, report, files, path, header);
    }
    listed_everywhere(repo, report);
}

/// ヘッダと組にしない DLL も含めて、互換層のどのファイルの表も一覧にある。一覧に無い表のオブジェクトは、作る時に初めて止まる
/// (PR #280 で main を取り込んだときに、Direct3D 12 の 12 個の表が一覧から落ちた)。
fn listed_everywhere(repo: &Repo, report: &mut Report) {
    let listed = repo.text(COM_RS);
    // 一覧の長さを型に書くと、表を足す PR どうしがいつも同じ行でぶつかる。
    if !listed.contains("INTERFACES: &[&Interface] = &[") {
        report.add(COM_RS, 1, "INTERFACES は長さを書かないスライスにする");
    }
    for (path, text) in repo.under(WIN_DIR, ".rs") {
        for (at, line) in text.lines().enumerate() {
            if let Some((left, kind)) = line.split_once(": ")
                && let Some((_, item)) = left.split_once("static ")
                && kind.starts_with("Interface = ")
                && !listed.contains(&format!("::{item},"))
            {
                report.add(path, at.saturating_add(1), format!("{item} が com.rs の INTERFACES に無い"));
            }
        }
    }
}

/// 一つの表とヘッダの組を確かめる。
fn pair(repo: &Repo, report: &mut Report, files: &[&'static str], path: &str, header_h: &str) {
    let mut all = Vec::new();
    for file in files {
        let found = tables(file, repo.text(file));
        if found.is_empty() {
            report.add(file, 1, "仮想関数の表を読めない");
        }
        all.extend(found);
    }
    let listed = repo.text(COM_RS);
    for table in &all {
        if !listed.contains(&format!("{path}{},", table.item)) {
            report.add(COM_RS, 1, format!("{} が INTERFACES に無い", table.item));
        }
        for (line, full) in &table.slots {
            if full.split_once("::").is_none_or(|(interface, _)| interface != table.name) {
                report.add(table.file, *line, format!("{full} は {} の表にある", table.name));
            }
        }
    }
    let declared = header(repo.text(header_h));
    if declared.is_empty() {
        report.add(header_h, 1, "仮想関数の表 (注記つき) を読めない");
    }
    for (interface, methods) in declared {
        let Some(table) = all.iter().find(|table| table.name == interface) else {
            report.add(header_h, 1, format!("{interface} の表が {} に無い", files.join("・")));
            continue;
        };
        if methods.len() > table.slots.len() {
            report.add(table.file, table.line, format!("{interface} の表がヘッダの {} 個より短い", methods.len()));
        }
        for (at, (method, (line, full))) in methods.iter().zip(&table.slots).enumerate() {
            let ours = normal(full.split_once("::").map_or(full.as_str(), |(_, method)| method));
            if ours != *method {
                report.add(table.file, *line, format!("{interface} の {at} 番目はヘッダでは {method}、表では {full}"));
            }
        }
    }
}

/// 自己試験: 二つの方法の並びを入れ替える。
pub(crate) fn swapped(repo: &mut Repo) {
    repo.edit(VTABLES_RS, |text| {
        text.replacen(
            "        Slot::Api(api!(Ddraw, \"IDirectDrawSurface7::Lock\", typed lock)),\n        Slot::Api(api!(Ddraw, \"IDirectDrawSurface7::ReleaseDC\", typed release_dc)),\n",
            "        Slot::Api(api!(Ddraw, \"IDirectDrawSurface7::ReleaseDC\", typed release_dc)),\n        Slot::Api(api!(Ddraw, \"IDirectDrawSurface7::Lock\", typed lock)),\n",
            1,
        )
    });
}

/// ゲストと受け渡す DirectDraw の構造体。
const DESC_RS: &str = "crates/sake/src/win/ddraw/desc.rs";
/// DirectDraw の互換層。
const DDRAW_DIR: &str = "crates/sake/src/win/ddraw/";
/// 構造体の中の位置を数で書いて読む道 (DDSCAPS2 の caps2 を 4 バイトずれた所で見た誤りの元)。
const OFFSETS: [&str; 3] = ["fn word_at(", "word_at(&", "_at(desc, "];
/// desc.rs の大きさの表明 (ddraw.h の sizeof)。
const SIZES: &str = "const _: () = assert!(DESC_LEN == 124 && FORMAT_LEN == 32 && FX_LEN == 100";

/// DirectDraw の構造体は desc.rs の型 (欄を宣言の順に読み書きする) だけで読み書きし、位置を数で書かない。
fn ddraw_layout(repo: &Repo, report: &mut Report) {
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
fn offset_reader(repo: &mut Repo) {
    repo.append("crates/sake/src/win/ddraw/api.rs", &["pub(super) fn word", "_at(bytes: &[u8], at: usize) -> u32 { 0 }"].concat());
}

/// 規則 ddraw-layout と、それが検出しなければならない壊し方。
pub(crate) const DDRAW_LAYOUT_RULE: crate::Rule = crate::Rule {
    id: "ddraw-layout", kind: crate::Kind::Structure,
    about: "DirectDraw の構造体は desc.rs の型で欄を宣言の順に読み書きし、位置を数で書かない (大きさは sizeof と照合する)",
    check: ddraw_layout,
    breaks: &[
        offset_reader,
        |repo| repo.append("crates/sake/src/win/ddraw/api.rs", &["const DESC", "_CAPS: usize = 104;"].concat()),
        |repo| repo.edit(DESC_RS, |text| text.replace("DESC_LEN == 124 && ", "")),
    ],
};

/// 規則 com-vtables と、それが検出しなければならない壊し方。
/// 二つの名前を入れ替えた表。行の種類 (実装したか) に依らないので、関数を実装しても壊し方が残る。
fn exchanged(text: &str, first: &str, second: &str) -> String {
    text.split(first).map(|part| part.replace(second, first)).collect::<Vec<_>>().join(second)
}

pub(crate) const VTABLES_RULE: crate::Rule = crate::Rule {
    id: "com-vtables", kind: crate::Kind::Ledger,
    about: "COM の仮想関数の表は SDK の順 (guest/ddraw.h・guest/d3d8.h・guest/d3d9.h・guest/dxgi.h・guest/d3d11.h・guest/wmi.h・guest/wasapi.h・guest/d2d.h) と同じ並びで、行の名前は表のインターフェイスのもので、互換層のどの表も com.rs の一覧にある",
    check: com_vtables,
    breaks: &[
        swapped,
        |repo| repo.edit(VTABLES_RS, |text| text.replacen("\"IDirectDrawSurface7::Flip\"", "\"IDirectDraw7::Flip\"", 1)),
        |repo| repo.edit(COM_RS, |text| text.replacen("INTERFACES: &[&Interface] = &[", "INTERFACES: [&Interface; 1] = [", 1)),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::ddraw::vtables::IDIRECTDRAWCLIPPER,\n", "", 1)),
        |repo| repo.edit(DDRAW_H, |text| text.replacen("METHOD(get_caps, DD *self", "METHOD(get_kaps, DD *self", 1)),
        |repo| repo.edit(VTABLES_RS, |text| text.replacen("        Slot::Api(api!(Ddraw, \"IDirectDrawClipper::SetClipList\", typed set_clip_list)),\n", "", 1)),
        |repo| repo.edit(DXGI_VTABLES_RS, |text| {
            text.replacen("        Slot::Missing(\"IDXGIFactory2::CreateSwapChain\"),\n        Slot::Missing(\"IDXGIFactory2::CreateSoftwareAdapter\"),\n", "        Slot::Missing(\"IDXGIFactory2::CreateSoftwareAdapter\"),\n        Slot::Missing(\"IDXGIFactory2::CreateSwapChain\"),\n", 1)
        }),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::dxgi::vtables::IDXGISWAPCHAIN3,\n", "", 1)),
        |repo| repo.edit(DXGI_H, |text| text.replacen("    SWAP_CHAIN3_GET_BUFFER,\n", "", 1)),
        |repo| repo.edit(D3D11_CONTEXT_RS, |text| text.replacen("        Slot::Missing(\"ID3D11DeviceContext2::Draw\"),\n", "", 1)),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::d3d11::vtables::ID3D11QUERY,\n", "", 1)),
        |repo| repo.edit(D3D11_H, |text| text.replacen("    CONTEXT2_DRAW,\n", "", 1)),
        |repo| repo.edit(WMI_VTABLES_RS, |text| text.replacen("\"IEnumWbemClassObject::Reset\"", "\"IEnumWbemClassObject::Next\"", 1)),
        |repo| repo.edit(WMI_H, |text| text.replacen("    ROWS_RESET,\n", "", 1)),
        |repo| repo.edit(WASAPI_VTABLES_RS, |text| text.replacen("\"IAudioClient::Stop\"", "\"IAudioClient::Start\"", 1)),
        |repo| repo.edit(WASAPI_H, |text| text.replacen("    CLIENT_STOP,\n", "", 1)),
        |repo| repo.edit(D3D8_VTABLES_RS, |text| exchanged(text, "\"IDirect3DDevice8::DrawRectPatch\"", "\"IDirect3DDevice8::DrawTriPatch\"")),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::d3d8::vtables::IDIRECT3DSWAPCHAIN8,\n", "", 1)),
        |repo| repo.edit(D3D8_H, |text| text.replacen("    TEXTURE8_LOCK_RECT,\n", "", 1)),
        |repo| repo.edit(D3D9_VTABLES_RS, |text| exchanged(text, "\"IDirect3DDevice9::SetGammaRamp\"", "\"IDirect3DDevice9::GetGammaRamp\"")),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::d3d9::vtables::IDIRECT3DSTATEBLOCK9,\n", "", 1)),
        |repo| repo.edit(D3D9_H, |text| text.replacen("    TEXTURE9_LOCK_RECT,\n", "", 1)),
        |repo| repo.edit(D2D1_VTABLES_RS, |text| {
            text.replacen("        Slot::Api(api!(D2d1, \"ID2D1StrokeStyle1::GetMiterLimit\", typed get_miter_limit)),\n        Slot::Api(api!(D2d1, \"ID2D1StrokeStyle1::GetLineJoin\", typed get_line_join)),\n", "        Slot::Api(api!(D2d1, \"ID2D1StrokeStyle1::GetLineJoin\", typed get_line_join)),\n        Slot::Api(api!(D2d1, \"ID2D1StrokeStyle1::GetMiterLimit\", typed get_miter_limit)),\n", 1)
        }),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::d2d1::vtables::ID2D1GEOMETRYSINK,\n", "", 1)),
        |repo| repo.edit(D2D_H, |text| text.replacen("    SINK_END_FIGURE,\n", "", 1)),
        |repo| repo.edit(COM_RS, |text| text.replacen("    &crate::win::d3d12::vtables::ID3D12DEVICE,\n", "", 1)),
    ],
};
