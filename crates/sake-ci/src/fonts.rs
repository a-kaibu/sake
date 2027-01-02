//! 機械のフォント (日本語版 Windows の C:\Windows\Fonts のファイル。[`MACHINE_FONTS`]) を target/fonts に置く。
//!
//! 取り寄せた書庫と中のファイルの SHA-256 が決めた値と違えば、置かずに止まる。

use std::fs;
use std::io::{Seek as _, SeekFrom, Write as _};
use std::path::Path;
use std::process::Command;

use sake_guestbuild::fonts::{FOLDER, MACHINE_FONTS};
use sake_guestbuild::tool::{at, fresh, output, remove};
use sha2::{Digest as _, Sha256};

/// Microsoft の配布元の書庫と、フォントの取り出し方。
struct Archive {
    url: &'static str,
    sum: [u8; 32],
    /// 書庫の中の書庫。
    inner: Option<&'static str>,
    /// 書庫の中のフォントの置き場。
    folder: &'static str,
    /// 取り出すフォントの名前の終わり。
    kind: &'static str,
}

/// 日本語の補助フォント (Windows 11 24H2 の Language.Fonts.Jpan)。
const OUTLINES: Archive = Archive {
    url: "http://dl.delivery.mp.microsoft.com/filestreamingservice/files/b5fb27f5-98b9-45a0-ab13-76b7104c9bc4/public/Microsoft-Windows-LanguageFeatures-Fonts-Jpan-Package~31bf3856ad364e35~amd64~~_0d7d4f813bd170b05318a1deea2e988fbf83c294.cab",
    sum: [
        0x5b, 0x67, 0x6a, 0xed, 0xbd, 0xf5, 0x02, 0x77, 0xab, 0x09, 0x2a, 0x59, 0xc4, 0x7e, 0xd9, 0x7b,
        0xa2, 0xda, 0x08, 0x5c, 0xf2, 0xfe, 0x67, 0x9d, 0xa6, 0x25, 0xbf, 0x18, 0xc0, 0xa3, 0x10, 0x3c,
    ],
    inner: None,
    folder: "",
    kind: ".ttc",
};
/// 点の文字のフォント: Windows PE のアドオン (Windows 11 の ADK) の winpe.wim。書庫は 300 MB ある。
const DOTS: Archive = Archive {
    url: "https://download.microsoft.com/download/17ac4263-5816-4f1b-8131-87c4d5a3331f/adkwinpeaddons/Installers/8686aa39453398c3a04c1edaac29ca7a.cab",
    sum: [
        0x8d, 0x05, 0xc6, 0x77, 0xd1, 0x51, 0x40, 0x0f, 0x8b, 0x96, 0x78, 0x1c, 0x1e, 0x6f, 0xcf, 0xe8,
        0x73, 0x5f, 0x71, 0xfc, 0xc5, 0xbd, 0xa4, 0xaf, 0xea, 0x08, 0x6a, 0xa1, 0xe1, 0xb0, 0xb7, 0xa1,
    ],
    inner: Some("fil5f72e8ecdc1570b7c59ebb89c3be8355"),
    folder: "Windows/Fonts/",
    kind: ".fon",
};

/// 大きな WIM の中のフォントを、要る所だけ取り寄せて取り出す。
struct Sliced {
    url: &'static str,
    /// WIM の長さ。
    len: u64,
    /// 取り寄せる所: URL の中の位置、WIM の中の位置、長さ。
    parts: &'static [(u64, u64, u64)],
    /// WIM の中のフォントの置き場。
    folder: &'static str,
    names: &'static [&'static str],
}

/// 欧米のメッセージの書体 (Segoe UI)・ダイアログの書体 (Microsoft Sans Serif、en-US の "MS Shell Dlg")・アプリが名指しする Verdana と Times New Roman (と、それぞれの太字・斜体などの書体)・欧米の版の DirectWrite が日本語の字に選ぶ Yu Gothic UI (YuGothM.ttc と太字の YuGothB.ttc)。Windows PE には無いので、CI の Windows と同じ版の Windows Server 2025 の評価版の
/// ISO の sources/install.wim から取る。取り寄せるのは WIM の見出し・索引・ファイルの表と、このフォントの所だけ (約 49 MB)。
const WESTERN: Sliced = Sliced {
    url: "https://software-static.download.prss.microsoft.com/dbazure/888969d5-f34g-4e03-ac9d-1f9786c66749/26100.1742.240906-0331.ge_release_svc_refresh_SERVER_EVAL_x64FRE_en-us.iso",
    len: 5_189_163_060,
    parts: &[
        (575_049_728, 0, 208),
        (1_137_446_637, 562_396_909, 525_980),
        (3_736_904_407, 3_161_854_679, 4_075_796),
        (5_652_713_663, 5_077_663_935, 6_981_652),
        (5_693_688_522, 5_118_638_794, 4_083_388),
        (5_753_453_478, 5_178_403_750, 6_968_242),
        (5_760_421_720, 5_185_371_992, 3_778_850),
        (5_764_200_570, 5_189_150_842, 12_218),
        (4_043_832_712, 3_468_782_984, 483_022),
        (1_144_807_143, 569_757_415, 138_814),
        (1_221_402_060, 646_352_332, 8_278_992),
        (1_132_681_873, 557_632_145, 810_714),
        (1_136_975_003, 561_925_275, 471_634),
        (1_137_972_617, 562_922_889, 1_581_690),
        (1_144_669_721, 569_619_993, 128_768),
        (1_144_956_213, 569_906_485, 281_548),
        (4_051_238_616, 3_476_188_888, 196_430),
        (4_052_147_656, 3_477_097_928, 531_550),
        (4_054_877_744, 3_479_828_016, 279_080),
        (4_148_792_320, 3_573_742_592, 8_442_656),
        (1_142_305_171, 567_255_443, 647_226),
        (1_144_010_167, 568_960_439, 639_330),
        (1_146_732_583, 571_682_855, 562_414),
        (1_141_787_525, 566_737_797, 517_646),
    ],
    folder: "4/Windows/Fonts/",
    names: &[
        "segoeui.ttf",
        "micross.ttf",
        "verdana.ttf",
        "YuGothM.ttc",
        "segoeuib.ttf",
        "segoeuii.ttf",
        "segoeuiz.ttf",
        "seguisb.ttf",
        "seguisbi.ttf",
        "segoeuil.ttf",
        "seguili.ttf",
        "segoeuisl.ttf",
        "seguisli.ttf",
        "seguibl.ttf",
        "seguibli.ttf",
        "verdanab.ttf",
        "verdanai.ttf",
        "verdanaz.ttf",
        "YuGothB.ttc",
        "times.ttf",
        "timesbd.ttf",
        "timesi.ttf",
        "timesbi.ttf",
    ],
};

/// 取り寄せる curl。`--retry` だけでは、途中で切れた転送 (exit 18) をやり直さず、main の run が落ちた (2027-01-02)。
fn download() -> Command {
    let mut curl = Command::new("curl");
    curl.args(["-fsSL", "--retry", "4", "--retry-all-errors"]);
    curl
}

/// `url` の `at` からの `len` バイト。
fn range(url: &str, at: u64, len: u64, to: &Path) -> Result<Vec<u8>, String> {
    let last = at.checked_add(len).and_then(|end| end.checked_sub(1)).ok_or_else(|| format!("範囲が大きすぎる ({url} の {at} から {len} バイト)"))?;
    output(download().arg("--max-filesize").arg(len.to_string()).args(["-r"]).arg(format!("{at}-{last}")).arg("-o").arg(to).arg(url))?;
    let got = fs::read(to).map_err(self::at(to))?;
    if u64::try_from(got.len()) != Ok(len) {
        return Err(format!("取り寄せた範囲の長さが違う ({url} の {at} から {len} バイトを求めて {} バイト)", got.len()));
    }
    Ok(got)
}

/// `fonts` (名前と SHA-256) のうち `folder` に揃っていないものがあれば、作業の置き場に `fetch` で取り出し、SHA-256 を確かめて置く。
fn install(fonts: &[(&str, &[u8; 32])], folder: &Path, fetch: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    if fonts.iter().map(|(name, sum)| is(&folder.join(name), sum)).collect::<Result<Vec<_>, _>>()?.into_iter().all(|kept| kept) {
        return Ok(());
    }
    let work = folder.join(format!("part-{}", std::process::id()));
    fresh(&work)?;
    fetch(&work)?;
    for &(name, sum) in fonts {
        let made = work.join(name);
        if !is(&made, sum)? {
            return Err(format!("取り出した {name} の SHA-256 が違う"));
        }
        fs::rename(&made, folder.join(name)).map_err(at(&made))?;
    }
    remove(&work)
}

/// `sliced` のフォントが `folder` に無ければ、WIM を要る所だけ埋めた疎なファイルにして取り出す。
fn slice(sliced: &Sliced, folder: &Path) -> Result<(), String> {
    let fonts = sliced
        .names
        .iter()
        .map(|&name| MACHINE_FONTS.iter().find(|(known, ..)| *known == name).map(|(.., sum)| (name, sum)).ok_or_else(|| format!("{name} の SHA-256 が決まっていない")))
        .collect::<Result<Vec<_>, _>>()?;
    install(&fonts, folder, |work| {
        let wim = work.join("install.wim");
        let mut file = fs::File::create(&wim).map_err(at(&wim))?;
        file.set_len(sliced.len).map_err(at(&wim))?;
        for &(from, to, len) in sliced.parts {
            let part = range(sliced.url, from, len, &work.join("part"))?;
            file.seek(SeekFrom::Start(to)).map_err(at(&wim))?;
            file.write_all(&part).map_err(at(&wim))?;
        }
        drop(file);
        extract(&wim, &fonts.iter().map(|(name, _)| format!("{}{name}", sliced.folder)).collect::<Vec<_>>(), work)
    })
}

/// ファイル `path` の SHA-256 が `sum` か (無ければ偽)。
fn is(path: &Path, sum: &[u8; 32]) -> Result<bool, String> {
    if !path.is_file() {
        return Ok(false);
    }
    Ok(Sha256::digest(fs::read(path).map_err(at(path))?).as_slice() == sum)
}

/// 7z で `archive` から `names` を `to` に取り出す (置き場の名前は捨てる)。
fn extract(archive: &Path, names: &[String], to: &Path) -> Result<(), String> {
    output(Command::new("7z").args(["e", "-y", "-r"]).arg(format!("-o{}", to.display())).arg(archive).args(names)).map(drop)
}

/// `archive` のフォントのうち、`folder` に揃っていないものがあれば、取り寄せて置く。
fn place(archive: &Archive, folder: &Path) -> Result<(), String> {
    let fonts: Vec<(&str, &[u8; 32])> = MACHINE_FONTS.iter().filter(|(name, ..)| name.ends_with(archive.kind) && !WESTERN.names.contains(name)).map(|(name, _, sum)| (*name, sum)).collect();
    install(&fonts, folder, |work| {
        let mut from = work.join("archive.cab");
        output(download().arg("-o").arg(&from).arg(archive.url))?;
        if !is(&from, &archive.sum)? {
            return Err(format!("取り寄せた書庫の SHA-256 が違う ({})", archive.url));
        }
        if let Some(inner) = archive.inner {
            extract(&from, &[inner.to_owned()], work)?;
            from = work.join(inner);
        }
        extract(&from, &fonts.iter().map(|(name, _)| format!("{}{name}", archive.folder)).collect::<Vec<_>>(), work)
    })
}

/// 機械のフォントを揃える。Windows は点の文字のフォントと Segoe UI・Microsoft Sans Serif を元から持つので、`outlines` なら日本語の補助フォントだけ。
pub fn placed(outlines: bool) -> Result<bool, String> {
    let folder = Path::new(FOLDER);
    fs::create_dir_all(folder).map_err(at(folder))?;
    place(&OUTLINES, folder)?;
    if !outlines {
        place(&DOTS, folder)?;
        slice(&WESTERN, folder)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn a_cut_transfer_is_fetched_again() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/font", server.local_addr().unwrap());
        std::thread::spawn(move || {
            // 一度目は長さの途中で切り、二度目は全てを返す。
            for body in ["ha", "half"] {
                let (mut peer, _) = server.accept().unwrap();
                let _ = peer.read(&mut [0; 4096]).unwrap();
                write!(peer, "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\n{body}").unwrap();
            }
        });
        let got = download().env("no_proxy", "127.0.0.1").arg(url).output().unwrap();
        assert!(got.status.success(), "{}", String::from_utf8_lossy(&got.stderr));
        assert!(got.stdout.ends_with(b"half"));
    }
}
