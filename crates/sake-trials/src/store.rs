//! 体験版の置き場 (GitHub Packages の登録所の ghcr.io/a-kaibu/sake-trials) との出し入れ。
//!
//! CI は体験版を外 (VN Mirror Archive) から取らない。展開した中身を tar.zst に固めて OCI の成果物として置き、docs/trials.tsv にその層の
//! ダイジェストを書く。使う側はそのダイジェストの層だけを取り、中身で照らして展開する。認証は環境変数 GITHUB_TOKEN。

use std::fs::{self, File};
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use sake_guestbuild::tool::{at, fresh, output, write};

const REGISTRY: &str = "https://ghcr.io";
const REPOSITORY: &str = "a-kaibu/sake-trials";
const MANIFEST_TYPE: &str = "application/vnd.oci.image.manifest.v1+json";
/// 成果物に設定が無いことを表す、決まった中身 (OCI image-spec 1.1)。
const EMPTY: &str = "{}";

/// ファイルのダイジェスト (`sha256:<16 進>`) と大きさ。
fn digest(path: &Path) -> Result<(String, u64), String> {
    let mut file = File::open(path).map_err(at(path))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let count = file.read(&mut buffer).map_err(at(path))?;
        match buffer.get(..count) {
            Some(bytes) if !bytes.is_empty() => hasher.update(bytes),
            _ => break,
        }
    }
    let hex: Vec<String> = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    Ok((format!("sha256:{}", hex.concat()), file.metadata().map_err(at(path))?.len()))
}

/// 層一つの成果物の目録。
fn manifest(sha: &str, layer: &str, size: u64) -> Value {
    let empty: Vec<String> = Sha256::digest(EMPTY).iter().map(|byte| format!("{byte:02x}")).collect();
    json!({
        "schemaVersion": 2,
        "mediaType": MANIFEST_TYPE,
        "artifactType": "application/vnd.sake.trial.v1",
        "config": { "mediaType": "application/vnd.oci.empty.v1+json", "digest": format!("sha256:{}", empty.concat()), "size": EMPTY.len() },
        "layers": [{ "mediaType": "application/vnd.sake.trial.layer.v1.tar+zstd", "digest": layer, "size": size, "annotations": { "org.opencontainers.image.title": format!("{sha}.tar.zst") } }],
        "annotations": { "org.opencontainers.image.source": "https://github.com/a-kaibu/sake" },
    })
}

/// 置き場の口。
pub struct Store {
    /// curl の設定 (認証)。引数に書くと他の処理から見えるので、標準入力で渡す。
    authority: String,
}

impl Store {
    /// `actions` (pull か pull,push) のできる口を開く。
    pub fn open(actions: &str) -> Result<Self, String> {
        let user = std::env::var("GITHUB_TOKEN").map_or_else(|_| String::new(), |token| format!("user = \"x-access-token:{token}\"\n"));
        let answer = Self { authority: user }.curl(&["-f"], &format!("{REGISTRY}/token?service=ghcr.io&scope=repository:{REPOSITORY}:{actions}"))?;
        let answer: Value = serde_json::from_slice(&answer).map_err(|error| format!("登録所の鍵の答えを読めない: {error}"))?;
        let token = answer.get("token").and_then(Value::as_str).ok_or("登録所が鍵を返さない")?;
        Ok(Self { authority: format!("header = \"Authorization: Bearer {token}\"\n") })
    }

    /// curl で `url` を求め、標準出力を返す。転送先が別の所なら、curl は認証を送らない。
    fn curl(&self, args: &[&str], url: &str) -> Result<Vec<u8>, String> {
        let failed = |error: std::io::Error| format!("curl を動かせない: {error}");
        let mut child = Command::new("curl").args(["-sSL", "--retry", "3", "-K", "-"]).args(args).arg(url).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(failed)?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(self.authority.as_bytes()).map_err(failed)?;
        }
        let output = child.wait_with_output().map_err(failed)?;
        if output.status.success() { Ok(output.stdout) } else { Err(format!("{url} を求められない (curl {})", output.status)) }
    }

    fn blob(layer: &str) -> String {
        format!("{REGISTRY}/v2/{REPOSITORY}/blobs/{layer}")
    }

    /// 層が置き場にあるか。
    pub fn has(&self, layer: &str) -> Result<bool, String> {
        let status = self.curl(&["-I", "-o", if cfg!(windows) { "NUL" } else { "/dev/null" }, "-w", "%{http_code}"], &Self::blob(layer))?;
        match status.as_slice() {
            b"200" => Ok(true),
            b"404" => Ok(false),
            other => Err(format!("{layer} があるか分からない (HTTP {})", String::from_utf8_lossy(other))),
        }
    }

    /// 層を取って `dir` へ展開する。`scratch` は途中のファイルの置き場。
    pub fn pull(&self, layer: &str, scratch: &Path, dir: &Path) -> Result<(), String> {
        let archive = scratch.join("trial.tar.zst");
        let name = archive.to_str().ok_or("置き場の道筋が UTF-8 でない")?;
        self.curl(&["-f", "-o", name], &Self::blob(layer))?;
        let unpacked = check(&archive, layer).and_then(|()| unpack(&archive, dir));
        fs::remove_file(&archive).map_err(at(&archive))?;
        unpacked
    }

    /// ファイルを一つの塊として置き、ダイジェストと大きさを返す (既にあれば置かない)。
    fn upload(&self, path: &Path) -> Result<(String, u64), String> {
        let (layer, size) = digest(path)?;
        if !self.has(&layer)? {
            let place = self.curl(&["-f", "-X", "POST", "-H", "Content-Length: 0", "-o", "/dev/null", "-w", "%header{location}"], &format!("{REGISTRY}/v2/{REPOSITORY}/blobs/uploads/"))?;
            let place = String::from_utf8(place).map_err(|_| "登録所の返した置き先を読めない")?;
            let place = if place.starts_with('/') { format!("{REGISTRY}{place}") } else { place };
            let mark = if place.contains('?') { '&' } else { '?' };
            self.put(path, "application/octet-stream", &format!("{place}{mark}digest={layer}"))?;
        }
        Ok((layer, size))
    }

    fn put(&self, path: &Path, kind: &str, url: &str) -> Result<(), String> {
        let name = path.to_str().ok_or("置き場の道筋が UTF-8 でない")?;
        self.curl(&["-f", "-T", name, "-H", &format!("Content-Type: {kind}")], url).map(drop)
    }

    /// `dir` の中身を固めてタグ `sha` で置き、層のダイジェストを返す。
    pub fn push(&self, sha: &str, dir: &Path, scratch: &Path) -> Result<String, String> {
        let (archive, empty, listing) = (scratch.join(format!("{sha}.tar.zst")), scratch.join("empty.json"), scratch.join("manifest.json"));
        pack(dir, &archive)?;
        let (layer, size) = self.upload(&archive)?;
        write(&empty, EMPTY)?;
        self.upload(&empty)?;
        write(&listing, &manifest(sha, &layer, size).to_string())?;
        self.put(&listing, MANIFEST_TYPE, &format!("{REGISTRY}/v2/{REPOSITORY}/manifests/{sha}"))?;
        fs::remove_file(&archive).map_err(at(&archive))?;
        Ok(layer)
    }
}

/// ファイルのダイジェストが `layer` か。
fn check(archive: &Path, layer: &str) -> Result<(), String> {
    let (got, _) = digest(archive)?;
    if got == layer { Ok(()) } else { Err(format!("取った層のダイジェスト {got} が {layer} と違う")) }
}

/// `dir` の中身を名前の順に、所有者を 0 にして固める。同じ中身は同じダイジェストになる。
fn pack(dir: &Path, archive: &Path) -> Result<(), String> {
    output(Command::new("tar").args(["--sort=name", "--owner=0", "--group=0", "--numeric-owner", "--format=gnu", "-I", "zstd -q -10 -T0", "-C"]).arg(dir).arg("-cf").arg(archive).arg(".")).map(drop)
}

/// 固めた層を、空の `dir` へ展開する。名前は UTF-8。
fn unpack(archive: &Path, dir: &Path) -> Result<(), String> {
    fresh(dir)?;
    let file = File::open(archive).map_err(at(archive))?;
    let plain = ruzstd::decoding::StreamingDecoder::new(std::io::BufReader::new(file)).map_err(|error| format!("{}: {error}", archive.display()))?;
    tar::Archive::new(plain).unpack(dir).map_err(at(archive))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{check, digest, manifest, unpack};

    /// `pack` と同じ形の層を、道具 (tar と zstd) を使わずに作る。
    fn layer(path: &std::path::Path) {
        let mut tar = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_size(3);
        header.set_mtime(1_000_000_000);
        header.set_mode(0o644);
        tar.append_data(&mut header, "体験版/data/a.arc", &b"arc"[..]).unwrap();
        let plain = tar.into_inner().unwrap();
        fs::write(path, ruzstd::encoding::compress_to_vec(plain.as_slice(), ruzstd::encoding::CompressionLevel::Fastest)).unwrap();
    }

    #[test]
    fn a_layer_is_checked_and_unpacked_with_its_names_and_times() {
        let dir = sake_harness::Scratch::new("trials-store").unwrap();
        let (archive, out) = (dir.path().join("a.tar.zst"), dir.path().join("out"));
        layer(&archive);
        let (own, size) = digest(&archive).unwrap();
        assert!(own.starts_with("sha256:") && own.len() == 71 && size > 0);
        assert!(check(&archive, &own).is_ok() && check(&archive, "sha256:00").is_err());
        unpack(&archive, &out).unwrap();
        let file = out.join("体験版/data/a.arc");
        assert_eq!(fs::read(&file).unwrap(), b"arc");
        assert_eq!(fs::metadata(&file).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(), 1_000_000_000);
    }

    #[test]
    fn the_manifest_names_one_layer_and_no_configuration() {
        let manifest = manifest("abc", "sha256:00", 123);
        assert_eq!(manifest["config"]["digest"], "sha256:44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a");
        assert_eq!((&manifest["layers"][0]["digest"], &manifest["layers"][0]["size"]), (&"sha256:00".into(), &123.into()));
        assert_eq!(manifest["layers"].as_array().unwrap().len(), 1);
    }
}
