# version (ファイルの版の情報) の測定

## GetFileVersionInfoW・VerQueryValueW (verinfow.golden、808 日本語版、2026-12-20)

- GetFileVersionInfoSizeW は資源の長さの 2 倍 + 4 (0x138 → 0x274)。
- 全ての大きさの入れ物への GetFileVersionInfoW は GetFileVersionInfoA と全く同じバイトを書く (資源をそのまま写し、資源の長さの位置に "FE2X"、残りは触らない)。成功は最後のエラーを 0 にする。
- 資源の長さ - 1 (0x137) の入れ物への GetFileVersionInfoW は TRUE と最後のエラー 0 を返し、先頭の wLength を 0x98 (StringFileInfo の長さと同じ値) に縮める。縮め方の規則は測りきっていないので sake は止める (64 バイトの入れ物への GetFileVersionInfoA は何も書かずに FALSE と ERROR_INSUFFICIENT_BUFFER、guest/krkrpaths.golden)。
- VerQueryValueW は道筋を大文字と小文字を区別せずに辿る。"\" は VS_FIXEDFILEINFO の位置 (0x28) と長さ 0x34、"\VarFileInfo\Translation" は値の位置と長さ 4、文字の値は木の中の UTF-16 の値そのものの位置と、終わりの 0 を含む文字数 ("1.2.3.4" → 8、"sake" → 5)。入れ物には何も書かない。成功は最後のエラーを 0。
- 無い道筋は FALSE と ERROR_RESOURCE_TYPE_NOT_FOUND (0x715)、長さの出力に 0。
## GetFileVersionInfoA・W の縮めた入れ物 (このマシンで掃引を測定、2026-02 — 構造コピー機は深井戸)

verinfow プローブに大きさの掃引を足して測った (資源の len = 0x138・全ての大きさ full = 0x274)。
確定した規則:

- size < 92: 何も書かずに FALSE と ERROR_INSUFFICIENT_BUFFER (0x7a) — A と W で同じ
- 92 <= size < 96: 部分的に書いて FALSE と ERROR_INVALID_DATA (0xd)
- size >= 96: TRUE と最後のエラー 0
- 根の wLength は min(len, (size - 4) / 2 を 4 の倍数に切り下げたもの) に書き換わる
  (96→44・100→48・128→60・311→152・316→156・624→308・628→312・644→312 で式どおり)
- A と W の入れ物は全ての大きさで全く同じバイト (samea=1 を全 16 件で確認)

深井戸 — 写る長さと内容は単純な式で説明できない:

- size 96/100/128 で写る長さは**一定の 92** (wlen は 44/48/60 と育つのに)。92 はルート節の
  見出し (6) + キー "VS_VERSION_INFO" (32) + 4 の倍数への揃え + VS_FIXEDFILEINFO (52) の
  構造的な終端 — Windows は木を節ごとに構造的に写すコピー機を持つと思われる
- 写る内容は資源の木のバイトそのもので、印 FE2X は縮めた入れ物には**書かれない**
  (size 96 の位置 44-91 は完全な写しと厳密一致 — 印なら上書きされるはず)。
  参照実装 (kzwork) の「tree[0..shown] + 印を shown に書く」はこの規則と合わない —
  参照の membad の fvsz 系列は wlen/error の表面だけで内容は見ていなかった
- size 311 (len-1) では 156 バイト・316 では 160・624 では 312 (=len)・628 では 316 (=len+4、
  印つき) 写る。節の境界で切れる構造コピーと考えると辻褄が合うが、規則の確定には
  version.dll (ユーザモード — win32k より遥かに容易) の逆アセンブリか、節の構造を変えた
  資源での系統的掃引が要る

掃引の生データ (A 版。W 版は全て samea=1 で同一。dirt = 0xCC でないバイトの数・last = その最後の位置):

    64:   ok=0 error=0x7a wlen=- dirt=0 last=-
    91:   ok=0 error=0x7a wlen=- dirt=0 last=-
    92:   ok=0 error=0xd  wlen=0x2c dirt=0x30 last=0x2f
    93:   ok=0 error=0xd  wlen=0x2c dirt=0x30 last=0x2f
    95:   ok=0 error=0xd  wlen=0x2c dirt=0x30 last=0x2f
    96:   ok=1 error=0    wlen=0x2c dirt=0x5c last=0x5b
    100:  ok=1 error=0    wlen=0x30 dirt=0x5c last=0x5b
    128:  ok=1 error=0    wlen=0x3c dirt=0x5c last=0x5b
    311:  ok=1 error=0    wlen=0x98 dirt=0x9c last=0x9b   (len-1)
    312:  ok=1 error=0    wlen=0x98 dirt=0x9c last=0x9b   (len)
    314:  ok=1 error=0    wlen=0x98 dirt=0x9c last=0x9b   (len+2)
    316:  ok=1 error=0    wlen=0x9c dirt=0xa0 last=0x9f   (len+4)
    624:  ok=1 error=0    wlen=0x134 dirt=0x138 last=0x137 (full-4)
    627:  ok=1 error=0    wlen=0x134 dirt=0x138 last=0x137 (full-1)
    628:  ok=1 error=0    wlen=0x138 dirt=0x13c last=0x13b (full)
    644:  ok=1 error=0    wlen=0x138 dirt=0x13c last=0x13b (full+16)

size 96 の入れ物と完全な写しの hex (位置 44-95) — 92 まで厳密一致、印は無い:

    96:   00000100020001000400030006000500080007003f000000000000000400040001000000000000000000000000000000 cccccccc
    full: 00000100020001000400030006000500080007003f000000000000000400040001000000000000000000000000000000 96000000
