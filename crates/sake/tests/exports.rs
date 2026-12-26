//! Windows 実機の DLL の export の名前 (guest/exports.golden と、後から測った guest/exports*.golden。[`GOLDENS`]) と、互換層の関数の表を突き合わせる。
//! 表に置く関数は、実機の同じ DLL が export する名前でなければならない (実機に無い名前を互換層が作らない)。

use sake::win::api::{Dll, ORDINALS, Widths};
use sake_testkit as kit;
use sake_ordered::{BTreeMap, BTreeSet};

/// export の名前の golden (一行に一つ)。
const GOLDENS: &[(&str, &[u8])] = &[
    ("guest/exports.golden", kit::EXPORTS_GOLDEN),
    ("guest/exportsd3d12.golden", kit::EXPORTSD3D12_GOLDEN),
    ("guest/exportsd3dc.golden", kit::EXPORTSD3DC_GOLDEN),
    ("guest/exportsav.golden", kit::EXPORTSAV_GOLDEN),
    ("guest/exportsdev.golden", kit::EXPORTSDEV_GOLDEN),
    ("guest/exportsd3d8.golden", kit::EXPORTSD3D8_GOLDEN),
    ("guest/exportsd3dx.golden", kit::EXPORTSD3DX_GOLDEN),
    ("guest/exportsd2d.golden", kit::EXPORTSD2D_GOLDEN),
    ("guest/exportsdi.golden", kit::EXPORTSDI_GOLDEN),
    ("guest/exportsdw.golden", kit::EXPORTSDW_GOLDEN),
    ("guest/exportsdx43.golden", kit::EXPORTSDX43_GOLDEN),
    ("guest/exportsetc.golden", kit::EXPORTSETC_GOLDEN),
    ("guest/exportsgl.golden", kit::EXPORTSGL_GOLDEN),
    ("guest/exportsnet.golden", kit::EXPORTSNET_GOLDEN),
    ("guest/exportssfc.golden", kit::EXPORTSSFC_GOLDEN),
    ("guest/exportsux.golden", kit::EXPORTSUX_GOLDEN),
    ("guest/exportsvfw.golden", kit::EXPORTSVFW_GOLDEN),
    ("guest/exportswic.golden", kit::EXPORTSWIC_GOLDEN),
    ("guest/exportsxaudio.golden", kit::EXPORTSXAUDIO_GOLDEN),
    ("guest/exportsxinput.golden", kit::EXPORTSXINPUT_GOLDEN),
];

/// golden を DLL ごとの名前の集まりに分ける。
fn exported() -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let mut by_dll = BTreeMap::new();
    for (path, golden) in GOLDENS {
        let text = std::str::from_utf8(golden).map_err(|error| format!("{path} が UTF-8 でない: {error}"))?;
        add_dlls(&mut by_dll, text)?;
    }
    Ok(by_dll)
}

/// DLL の行 `line` の後ろに書かれた名前の数 (names= の 16 進数)。
fn declared(line: &str) -> Result<usize, String> {
    let digits = line.rsplit_once(" names=0x").ok_or_else(|| format!("DLL の行に names= が無い: {line}"))?.1;
    usize::from_str_radix(digits, 16).map_err(|error| format!("DLL の行の names= が数でない: {line}: {error}"))
}

/// golden の文 `text` の DLL ごとの名前を `by_dll` に足す。DLL の行の数だけ名前の行が続かなければ、測った出力が欠けている。
fn add_dlls(by_dll: &mut BTreeMap<String, BTreeSet<String>>, text: &str) -> Result<(), String> {
    let mut current: Option<String> = None;
    let lines: Vec<&str> = text.split("\r\n").collect();
    for (at, line) in lines.iter().enumerate().filter(|(_, line)| line.contains(".dll ") && !line.starts_with(' ')) {
        let (written, listed) = (declared(line)?, lines.iter().skip(at).skip(1).take_while(|name| name.starts_with(' ')).count());
        if written != listed {
            return Err(format!("{line} の後の名前が {listed} 個で names= の {written} と合わない"));
        }
    }
    for line in lines {
        if let Some(name) = line.strip_prefix(' ') {
            let dll = current.clone().ok_or_else(|| format!("golden の名前 {name} が DLL の行より前にある"))?;
            by_dll.entry(dll).or_default().insert(name.to_owned());
        } else if let Some((dll, _)) = line.split_once(' ') {
            current = Some(dll.to_owned());
        }
    }
    Ok(())
}

#[test]
fn every_table_function_is_exported_by_windows() -> Result<(), String> {
    let by_dll = exported()?;
    if let Some(missing) = ["kernel32.dll", "uxtheme.dll", "msvfw32.dll", "sfc.dll", "ws2_32.dll", "xinput1_4.dll", "d3d12.dll", "d3dcompiler_47.dll", "d3dx9_35.dll", "d2d1.dll", "opengl32.dll"].into_iter().find(|dll| !by_dll.contains_key(*dll)) {
        return Err(format!("golden に {missing} が無い"));
    }
    for &dll in Dll::ALL {
        let Some(names) = by_dll.get(&format!("{}.dll", dll.name())) else { continue };
        for table in sake_windows::SHELF.tables(dll) {
            // x64 の DLL だけの関数は、x64 の export と突き合わせる (tests/x64exports.rs)。
            for api in table.iter().filter(|api| api.widths != Widths::Wide) {
                // 名前の無い序数の関数の名前は、互換層の中だけのもの (序数は crates/sake/tests/ordinals.rs が確かめる)。
                let nameless = ORDINALS.iter().any(|(owner, _, name)| *owner == dll && *name == api.name);
                if names.contains(api.name) == nameless {
                    return Err(format!("{}.dll の {} は Windows の export に無い", dll.name(), api.name));
                }
            }
        }
    }
    Ok(())
}

/// 名前の行が一つ欠けた golden は受け付けない。
#[test]
fn a_shortened_export_list_is_refused() -> Result<(), String> {
    add_dlls(&mut BTreeMap::new(), "a.dll functions=0x00000002 names=0x00000002\r\n One\r\n Two\r\n")?;
    match add_dlls(&mut BTreeMap::new(), "a.dll functions=0x00000002 names=0x00000002\r\n One\r\n") {
        Ok(()) => Err("欠けた名前の表を受け付けた".to_owned()),
        Err(_) => Ok(()),
    }
}
