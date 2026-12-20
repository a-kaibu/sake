#!/usr/bin/env python3
"""体験版の置き場 (GitHub Packages のコンテナの登録所 ghcr.io) との出し入れ。

CI は体験版を外 (VN Mirror Archive) から取らない。固定した体験版は、展開した中身を tar.zst に固めて
ghcr.io/<owner>/sake-trials:<SHA-256 の頭> に OCI の成果物として置き、docs/trials.tsv にその層の
ダイジェストを書く。CI はそのダイジェストの層だけを取り (中身で照らす)、展開する。

  trial_store.py pack <ディレクトリ> <出力.tar.zst>     展開した中身を名前の順に固める (所有者・時刻を決める)
  trial_store.py push <リポジトリ> <タグ> <tar.zst>     層を置き、タグに成果物の目録を書く。層のダイジェストを出す
  trial_store.py has <リポジトリ> <ダイジェスト>        その層が置き場にあるか (終了コード 0 / 1)
  trial_store.py pull <リポジトリ> <ダイジェスト> <ディレクトリ>   層を取って中身を確かめ、展開する

リポジトリは `owner/sake-trials` の形。認証は環境変数 GITHUB_TOKEN (Actions の packages の権限)。
"""

import base64
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import urllib.error
import urllib.parse
import urllib.request

REGISTRY = "ghcr.io"
# 成果物の種類と層の種類 (OCI image-spec 1.1 の成果物)。
ARTIFACT_TYPE = "application/vnd.sake.trial.v1"
LAYER_TYPE = "application/vnd.sake.trial.layer.v1.tar+zstd"
EMPTY_TYPE = "application/vnd.oci.empty.v1+json"
MANIFEST_TYPE = "application/vnd.oci.image.manifest.v1+json"
EMPTY = b"{}"
CHUNK = 1 << 20


class StoreError(Exception):
    """置き場とのやり取りの失敗。"""


def digest_of(path):
    """ファイルの sha256 のダイジェスト (`sha256:<16 進>`) と大きさ。"""
    hasher = hashlib.sha256()
    size = 0
    with open(path, "rb") as file:
        while block := file.read(CHUNK):
            hasher.update(block)
            size += len(block)
    return "sha256:" + hasher.hexdigest(), size


def pack(directory, out):
    """`directory` の中身を名前の順・所有者 0・権限そのまま・時刻そのままで tar にし、zstd で固める。"""
    tar = ["tar", "--sort=name", "--owner=0", "--group=0", "--numeric-owner", "--format=gnu", "-C", directory, "-cf", "-", "."]
    with open(out, "wb") as sink:
        try:
            producer = subprocess.Popen(tar, stdout=subprocess.PIPE)
            compressor = subprocess.run(["zstd", "-q", "-10", "-T0", "-c"], stdin=producer.stdout, stdout=sink, check=False)
        except FileNotFoundError as missing:
            raise StoreError(f"{missing.filename} が無い (tar と zstd が要る)") from missing
        producer.stdout.close()
        if producer.wait() != 0 or compressor.returncode != 0:
            raise StoreError(f"{directory} を固められない (tar {producer.returncode}、zstd {compressor.returncode})")
    return digest_of(out)


def unpack(archive, directory):
    """tar.zst を `directory` へ展開する。"""
    os.makedirs(directory, exist_ok=True)
    try:
        result = subprocess.run(["tar", "--zstd", "-xf", archive, "-C", directory], check=False)
    except FileNotFoundError as missing:
        raise StoreError(f"{missing.filename} が無い (tar と zstd が要る)") from missing
    if result.returncode != 0:
        raise StoreError(f"{archive} を展開できない (tar {result.returncode})")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    """転送先を自分でたどる (登録所の認証を外の保管場所へ送らない)。"""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


OPENER = urllib.request.build_opener(NoRedirect)


class Registry:
    """一つのリポジトリの登録所の口。"""

    def __init__(self, repository, actions, token=None):
        if repository.count("/") != 1 or repository != repository.lower():
            raise StoreError(f"リポジトリ {repository} は小文字の owner/name の形でない")
        self.repository = repository
        self.actions = actions
        self.secret = token if token is not None else os.environ.get("GITHUB_TOKEN", "")
        self.bearer = None

    def authorize(self):
        """登録所の bearer を GITHUB_TOKEN と引き換える。"""
        scope = f"repository:{self.repository}:{self.actions}"
        url = f"https://{REGISTRY}/token?" + urllib.parse.urlencode({"service": REGISTRY, "scope": scope})
        request = urllib.request.Request(url)
        if self.secret:
            basic = base64.b64encode(f"x-access-token:{self.secret}".encode()).decode()
            request.add_header("Authorization", f"Basic {basic}")
        with OPENER.open(request) as response:
            self.bearer = json.load(response)["token"]

    def request(self, method, path, body=None, headers=None, absolute=None):
        """登録所への一つの要求。転送 (307 など) は認証を付けずにたどる。"""
        if self.bearer is None:
            self.authorize()
        url = absolute or f"https://{REGISTRY}/v2/{self.repository}/{path}"
        request = urllib.request.Request(url, data=body, method=method)
        request.add_header("Authorization", f"Bearer {self.bearer}")
        for name, value in (headers or {}).items():
            request.add_header(name, value)
        try:
            return OPENER.open(request)
        except urllib.error.HTTPError as error:
            if error.code in (301, 302, 303, 307, 308):
                target = urllib.parse.urljoin(url, error.headers["Location"])
                return urllib.request.urlopen(urllib.request.Request(target, method="GET"))
            raise

    def has(self, digest):
        try:
            with self.request("HEAD", f"blobs/{digest}"):
                return True
        except urllib.error.HTTPError as error:
            if error.code == 404:
                return False
            raise

    def upload(self, path, digest, size):
        """層を一度に置く (既にあれば置かない)。"""
        if self.has(digest):
            return
        with self.request("POST", "blobs/uploads/", body=b"", headers={"Content-Length": "0"}) as response:
            location = urllib.parse.urljoin(f"https://{REGISTRY}/", response.headers["Location"])
        separator = "&" if "?" in location else "?"
        target = f"{location}{separator}digest={urllib.parse.quote(digest)}"
        with open(path, "rb") as file:
            with self.request("PUT", "", body=file, headers={"Content-Type": "application/octet-stream", "Content-Length": str(size)}, absolute=target):
                pass

    def upload_bytes(self, data):
        digest = "sha256:" + hashlib.sha256(data).hexdigest()
        if self.has(digest):
            return digest
        with self.request("POST", "blobs/uploads/", body=b"", headers={"Content-Length": "0"}) as response:
            location = urllib.parse.urljoin(f"https://{REGISTRY}/", response.headers["Location"])
        separator = "&" if "?" in location else "?"
        with self.request("PUT", "", body=data, headers={"Content-Type": "application/octet-stream"}, absolute=f"{location}{separator}digest={urllib.parse.quote(digest)}"):
            pass
        return digest

    def put_manifest(self, tag, manifest):
        body = json.dumps(manifest, separators=(",", ":"), sort_keys=True).encode()
        with self.request("PUT", f"manifests/{tag}", body=body, headers={"Content-Type": MANIFEST_TYPE}):
            pass

    def fetch(self, digest, out):
        """層を取って `out` に書き、中身のダイジェストを確かめる (違えば消して拒む)。"""
        hasher = hashlib.sha256()
        with self.request("GET", f"blobs/{digest}") as response, open(out, "wb") as sink:
            while block := response.read(CHUNK):
                hasher.update(block)
                sink.write(block)
        got = "sha256:" + hasher.hexdigest()
        if got != digest:
            os.remove(out)
            raise StoreError(f"取った層のダイジェスト {got} が {digest} と違う")


def manifest(layer_digest, layer_size, tag):
    """層一つの成果物の目録。"""
    return {
        "schemaVersion": 2,
        "mediaType": MANIFEST_TYPE,
        "artifactType": ARTIFACT_TYPE,
        "config": {"mediaType": EMPTY_TYPE, "digest": "sha256:" + hashlib.sha256(EMPTY).hexdigest(), "size": len(EMPTY)},
        "layers": [{"mediaType": LAYER_TYPE, "digest": layer_digest, "size": layer_size, "annotations": {"org.opencontainers.image.title": f"{tag}.tar.zst"}}],
        "annotations": {"org.opencontainers.image.source": "https://github.com/a-kaibu/sake"},
    }


def push(repository, tag, archive):
    digest, size = digest_of(archive)
    registry = Registry(repository, "pull,push")
    registry.upload(archive, digest, size)
    registry.upload_bytes(EMPTY)
    registry.put_manifest(tag, manifest(digest, size, tag))
    return digest


def pull(repository, digest, directory):
    registry = Registry(repository, "pull")
    with tempfile.TemporaryDirectory() as scratch:
        archive = os.path.join(scratch, "trial.tar.zst")
        registry.fetch(digest, archive)
        unpack(archive, directory)


def main(argv):
    if len(argv) >= 1 and argv[0] == "pack" and len(argv) == 3:
        digest, size = pack(argv[1], argv[2])
        print(f"{digest}\t{size}")
    elif len(argv) >= 1 and argv[0] == "push" and len(argv) == 4:
        print(push(argv[1], argv[2], argv[3]))
    elif len(argv) >= 1 and argv[0] == "has" and len(argv) == 3:
        return 0 if Registry(argv[1], "pull").has(argv[2]) else 1
    elif len(argv) >= 1 and argv[0] == "pull" and len(argv) == 4:
        pull(argv[1], argv[2], argv[3])
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except (StoreError, urllib.error.URLError) as error:
        print(f"trial_store: {error}", file=sys.stderr)
        sys.exit(1)
