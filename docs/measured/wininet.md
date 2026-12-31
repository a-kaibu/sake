# wininet の実測

Windows (CI の Windows の runner) で測った規則。記録は `guest/crackurl*.golden`。

## InternetCrackUrl

- スキームは最初の `:` の前の全部で、文字は問わない。`:` が無ければ 12006。名前の大文字小文字は問わない。空なら番号 0。
- `ftp`・`gopher`・`http`・`https`・`file`・`res` は `//` とその後が要る。`mailto`・`socks`・`javascript`・`vbscript` と空のスキームは `//` の無いホストで、`//` の後があれば 12006。他は `//` があればホスト、無ければ道。
- 権限部は `/`・`?`・`#` まで。利用者は最初の `@` の前を最初の `:` で分ける (二つ目の `:` は 12005)。ホストの二つ目の `:`、`[` の後の `]` の無いもの、数でないか 65535 を超えるポートは 12005。空のホストは http・https・ftp だけ 12005。
- ホスト・利用者・合言葉・ポートの `%XX` は、呼んだ側の URL の中で戻して書き換える (A の関数で、フラグが無いとき。12005 になるときも、そこまでの分は書き換わる)。戻せない `%` と戻した 0 は 12005。
- 付け足しを求めなければ (長さ 0)、道は `?` と `#` から先を含む。
- `ICU_DECODE` は写した道と付け足しをその場で戻し、長さは戻す前のまま。`ICU_ESCAPE` は道と付け足しを戻してから分ける。`file:` の道は戻した後ろに残った字までもう一度戻る。フラグがあるときは、書けるバッファが一つも無ければ 87。ポインタは関数の中の写しを指す。
- 他のビットは 87。
- バッファに入らなければ要る長さ (終わりの 0 を含む) を返して 122。`file:` の道は長さを変えない。長さのあるバッファの頭には先に 0 を書く。
- W の関数は UTF-8 にして同じ規則を通す。A の関数に文字の数の 4 倍のバッファを渡したのと同じで、一つでも入らなければ何も書かずに 122。入れば番号とポートを書き、順に UTF-16 にして、入らない所で頭から文字の数だけ書いて止める。長さ 0 のバッファは長さだけを返す。UTF-8 でないバイトは一文字ずつにして、最後のエラーは 1113 (呼び出しは成功)。

## 再現しない形

`dwUrlLength` がスキームの `:` より手前で切る値か 0xffffffff のとき、Windows は URL の外のメモリを読んで答えを作る。sake は URL の 0 までを読む。

## HTTP の要求と返事のバイト (Windows Server 2025、127.0.0.1 の平文)

- 送る順は、要求の行、呼んだ側のヘッダー、User-Agent、Host、Content-Length、Connection: Keep-Alive、Cache-Control: no-cache、Cookie。
- Content-Length は本文が空でも、GET と HEAD 以外は付ける。道の空白は %20 にする。呼んだ側の `Connection: close` は `Connection: Close` になる。
- RELOAD の無い要求は、前に取った返事をキャッシュから返す (何も送らない)。
- Set-Cookie は覚えて、合う要求に `Cookie:` で付ける (下の「Cookie」)。
- 返事は HTTP/ で始まらなければ HTTP/0.9 (200、全体が本文)。100 Continue は読み飛ばす。`:` の無い行と空白で始まる行と名前の空の行は捨てる。
- chunked は Content-Length より優先する。チャンクの大きさが読めなければ HttpSendRequest が 12004。何も受け取らずに閉じられると一度だけ送り直して 12152。
- 相手がいなければ 12029。/ で始まらない道には `/` を足す。
- 引けない名前 (空白のある名前と、IPv6 の番地しか無く IPv6 の道も無い名前を含む) は HttpSendRequest と InternetOpenUrl が 12007。空の区切り (`a..b`) のある名前は 123。
- 同じ要求のハンドルで送り直すと、INTERNET_FLAG_KEEP_CONNECTION が無ければ `Connection: Keep-Alive` が最後に付く。
- 名前の大文字小文字が違っても接続は使い回し、Host は呼んだ側の字のまま、URL は小文字にする。末尾の `.` のある名前は別の相手になる。
- 接続は相手と InternetOpen のハンドルごとに使い回す。返事の後ろに余りのバイトが届いた接続 (本文の付いた HEAD への返事など) と、閉じるまでが本文の返事の接続は使い回さない。
- InternetQueryDataAvailable は最後のエラーを変えない。チャンクの返事の初めの呼び出しだけは 0 にする。HttpSendRequest と InternetReadFile は成功で 0 にする。

## HTTPS (INTERNET_FLAG_SECURE)

- 要求のバイトは平文と同じ。ポートの 0 は INTERNET_FLAG_SECURE でも 80 で、443 は URL と `Host` に書かない。
- 信じられない発行元は 12045、期限の外は 12037、名前の違う証明書は 12038、返事をせずに閉じる相手と届かない相手は 12029、TLS でない返事をする相手は 12157。
- INTERNET_OPTION_SECURITY_FLAGS の問い合わせは、要求の指定に、TLS の返事を受けていれば 0x20000001 を足した値。
- 指定は InternetSetOption で足すだけで、0 を渡しても消えない。残るのは 0x13380 のビット (失効 0x80、発行元 0x100、用途 0x200、名前 0x1000、期限 0x2000、0x10000) だけ。要求でないハンドル (NULL を含む) と 4 でない大きさは FALSE で、GetLastError は 203。
- HttpOpenRequest の INTERNET_FLAG_IGNORE_CERT_CN_INVALID と _DATE_INVALID は、送った後の指定に足される。
- サーバーの用途でない証明書は 12169。複数の誤りは発行元 (12045)、用途 (12169)、期限 (12037)、名前 (12038) の順で初めの一つが返り、無視の指定は自分の検査だけを外す。
- `http:` と `https:` の間のリダイレクトは、INTERNET_FLAG_IGNORE_REDIRECT_TO_HTTPS や _HTTP が無くてもたどる。

## InternetOpenUrl (guest/httpopenurl.golden)

- InternetConnect と HttpOpenRequest (GET) と HttpSendRequest を続けてした要求のハンドル (種類 13) を返す。親は作った接続で、要求を閉じると接続も閉じる。
- 要求の道は `?` と `#` から後ろも含み、`.` と `..` を解き、空白は `%20` にする。ASCII の外のバイトはそのまま送る (W の関数は UTF-8)。末尾の空白は除く。
- 利用者と合言葉のある URL も、401 が返るまで `Authorization` は付けない (覚えのある道は「認証」のとおり)。
- 親が NULL は 6、接続と要求のハンドルは 12018、非同期の InternetOpen は 997。URL が NULL か空は 87。先頭の空白、`\`、`//` の無い URL、`gopher:`・`mailto:` と知らないスキームは 12006、空の相手と 65535 を超えるポートは 12005。

## リダイレクト (guest/httpredirect.golden)

- 300・301・302・303・307・308 と `Location` があると、GET と HEAD はそのまま、全ての方法の 303 (HEAD も) と POST の 300・301・302 は本文と `Content-Type` を落とした GET でたどる。他は 12168 で、URL は行き先に変わり、返事の状態と `Location` は問い合わせられる。
- `Location` が無いと 12150。10 回を超えてたどると 12156。ポートが 65535 を超えると 12005。`ftp:` と相手の名前が空の `http://` はたどらずに返事にする。
- 相対の行き先は、問い合わせを除いた今の道から解く。空は `/`、`?` だけなら今の道に付け、`#` から後ろは捨て、空白は `%20` にする。
- たどる要求の末尾には `Connection: Keep-Alive` を足す。相手が変わると `Host` は `Cache-Control` の後ろに回る。

## Cookie (guest/wininetcookie.golden)

- INTERNET_FLAG_NO_COOKIES の無い要求は、呼んだ側の `Cookie` ヘッダーを捨てて保管庫の Cookie を最後に付ける。返事の `Set-Cookie` は書き、次の要求と移った先の要求に付ける。NO_COOKIES の要求は呼んだ側のヘッダーのまま送り、返事を書かない。
- 行は最初の `;` の前が名前と値 (`=` が無ければ名前の無い値)。前後の空白とタブは除く。`InternetSetCookie` の名前の引数は `名前=データ` につないで同じように読む。長さが 5117 を超えると 122。
- 属性は後のものが勝つ。`max-age` は `-` と数だけで 32 ビットに収まり `-0` でないもの (0 以下は消す) で、`expires` より勝つ。`expires` は InternetTimeToSystemTime で読み、今より前は消し、読めないか FILETIME にできなければ期限の無い Cookie。
- `domain` は先頭の `.` を 1 つ除く。ホストがその下になく、空、公の接尾辞 (Public Suffix List、`*.kobe.jp` の `kobe.jp` も) なら 87。IPv4 の番地は同じ番地だけ。`domain` の無い Cookie もホストの下の名前へ送る。
- `path` の無い Cookie は URL の道のディレクトリ (終わりの `/` まで)。空は `/`、`/` で始まらなければ 87、`?` と `#` から先は除く。要求の道のディレクトリがパスで始まれば送る。
- 束は (ドメイン, パス) ごとで、初めて作った順に並び、空になっても場所を保つ。返す順はパスの長い束が先、同じ長さは束の順、束の中は作った順。
- 一つのドメインは 180 個まで。超えると一番前に書いたものを捨てる。
- 期限の無い Cookie は作ったプロセスだけ、期限のある Cookie は全てのプロセスが読む。
- https でない要求は `secure` の Cookie を送らない。`HttpOnly` は `InternetGetCookie` に出ず (`InternetGetCookieEx` の 0x2000 で出る)、`InternetSetCookie` は 4317、旗 0x2000 の無い `InternetSetCookieEx` は 5。HttpOnly の Cookie は旗の無い書き込みで変わらない。
- `InternetGetCookie` は名前の引数を見ない。大きさの無いと 87、無ければ 259 で大きさ 0、足りなければ 122 で要るバイト数。成功の大きさは終わりの 0 を含む単位の数。W は渡す大きさを単位の数で読む。
- URL は `http` と `https`。`:` が無いかホストが無いと 12006、ホストに `\` があると 12005、他のスキームは 87。`file:` は書けて読めない。

## InternetTimeToSystemTime (guest/wininetcookie.golden)

- 数の並びと英字の並びを 8 個まで語にする。英字は頭の文字で曜日・月・`GMT` を決め、どれでもなければ失敗して出力に触れない。
- 2 番目の語が英字なら曜日・月・日・時・分・秒・年、数なら曜日・日・月・年・時・分・秒。欄は 16 ビットに切り、無ければ 0。年は 80 未満が 2000 台、80 から 99 が 1900 台。
- 語が 2 個より少なければ今の日時、4 個より少なければ時・分・秒は今の値。日 31、時 23、分と秒 59 を超えると欄は書くが失敗。文字列か出力が NULL、予約が 0 でなければ 87。成功は最後のエラーを変えない。

## 認証 (guest/wininetauth.golden)

Windows Server 2025、127.0.0.1 の平文。代理は使わない。

### 問いと方式

- 使える Digest があれば、並びに関わらず Basic より先に選ぶ。
- 一つのヘッダーの初めの語が方式で、大文字小文字は区別しない。`Foo x, Basic realm="cb"` は Foo と読み、Basic は見ない。
- 知らない方式と `algorithm=SHA-256` の Digest は答えず、401 をそのまま返す。407 (代理を使っていないとき) もそのまま返す。
- NTLM と Negotiate は、利用者と合言葉が無ければ 401 をそのまま返す。

### 送る値

- Basic は `名前:合言葉` の base64。
- Digest の欄は `username,realm,nonce,uri,cnonce,nc,algorithm,response,qop,opaque` の順。`uri` は要求の行の道。`cnonce` と `nc` は qop があるときだけ、`algorithm` は問いに書かれたときだけ、書かれた字で付ける。
- `Authorization` は `Cookie` の後ろに付ける。付けるときは呼んだ側の `Authorization` を送らない。
- 送り直しは、他の送り直しと同じく `Connection: Keep-Alive` を足す。
- 送った見出しの問い合わせ (HTTP_QUERY_FLAG_REQUEST_HEADERS) に、こちらで付けた `Authorization` は出ない。

### 利用者と合言葉

- InternetConnect と InternetOpenUrl の URL と InternetSetOption (28・29) で設定する。名前と合言葉の両方が揃わなければ使わない。要求のハンドルの値が接続のものより先。
- 設定してから一度使うまでは、覚えより先に使う。使った後は覚えに従う。
- 要求のハンドルの InternetQueryOption は、要求に設定していない欄は接続の値を答える。

### 覚え

- プロセスで一つ。InternetOpen をまたいで使う。相手 (名前とポート)・方式・realm ごとに、最後に送った利用者と合言葉を持つ。通らなかった値も残る。
- 401 に、送ったのと同じ利用者と合言葉しか無ければ送り直さない。Digest の `stale=true` で nonce が変わったときは同じ値で送り直す。
- 通った要求 (401 でない返事。404 や 302 も含む) の道のディレクトリの下の要求には、401 を待たずに付ける。大文字小文字は区別する。`/a` は `/a/` の下ではない。
- 通ったことのある領域は、401 を受けた道のディレクトリにも付くようになる。一度も通らない領域はどの道にも付かない。
- 移った先の要求には、移る前の要求の認証を引き継がない。
- Digest は同じ nonce の間、同じ cnonce で `nc` を進める。
- INTERNET_FLAG_NO_AUTH の要求には付けず、401 にも答えない。

cnonce の値は実機では呼ぶたびに違う。sake は通し番号の MD5 で、実行ごとに同じ値になる。

