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
- GET でない要求には `Cache-Control: no-cache` を付ける。覚えた返事から返す要求は何も送らない (下の「キャッシュ」)。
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
- 知らない方式は答えず、401 をそのまま返す。`algorithm=SHA-256` の Digest だけのときは、認証を付けずに一度送り直してから 401 を返す。407 (代理を使っていないとき) もそのまま返す。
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

### 接続

- 401 を待たずに付けた認証が断られ、401 を呼んだ側へ返すと、その接続は要求のハンドルが持つ。次の要求は別の接続を使い、ハンドルを閉じると接続も閉じる。
- 401 に答えて送り直した後の 401 や、認証を付けていない 401 の接続は使い回す。
- 401 を受けた要求のハンドルは問いを覚える。その後で利用者と合言葉を設定して送り直すと、401 を待たずに付ける。

## キャッシュ (guest/wininetcache.golden)

InternetOpen・プロセス・名乗りをまたいで一つ。鍵は URL で、相手の名前だけ大文字小文字を区別しない。道と問い合わせと `#` の後ろは区別する。

### 覚える返事

- GET への状態 200 の返事だけ。201・203・204・206・300・404・410 は覚えない。
- `Cache-Control: no-store` と `Vary: *` は覚えない。証明書の名前の誤りを無視した HTTPS の返事も覚えない。INTERNET_FLAG_NO_CACHE_WRITE は覚えを作らず消さない。
- 本文の終わりまで読んだ返事だけ。InternetReadFile が 0 を返すか InternetQueryDataAvailable が 0 を答えた時に覚える。ちょうど長さだけ読んで閉じた返事、読まずに閉じた返事、途中で切れた返事は覚えない。
- 本文を送る POST・PUT・DELETE は、その URL の覚えを捨てる。本文の無い要求と HEAD は捨てない。
- GET への 200・404・410 の返事は前の覚えを捨てる (RELOAD の返事を読み切らなくても前の覚えは残らない)。500 と 203 は前の覚えを残す。

### 新しさ

- `no-cache` と `max-age=0` はいつも古い。次に `max-age` (`Age` と `Date` の経過を引く)、次に `Expires` (読めなければ古い)。`s-maxage` と `Pragma` は使わない。
- どれも無く `Last-Modified` があれば、(Date − Last-Modified) の 1 割の間は新しい。先の日付は古い。
- 何も無ければ、受けたプロセスの間だけ新しい。
- 古い返事は、`Last-Modified` があれば `If-Modified-Since`、`ETag` があれば `If-None-Match` (順は If-Modified-Since が先、どちらも Cookie の前) を付けて問い直し、どちらも無ければ取り直す。

### 返す返事

- 状態 200。捨てるヘッダーは Server、Accept-Ranges、Cache-Control、Connection、Proxy-Connection、Set-Cookie、Via、Date、Age。
- 期限があれば `Expires:` を、`Last-Modified` があれば次に `Last-Modified:` を、日時の形を整えて後ろに付ける。`no-cache` と `max-age=0` の期限は受けた時の 1 時間前。
- 304 は本文の無い返事として受け、ヘッダーを覚えに重ねる。`Content-` で始まるもの、ETag、Keep-Alive、Proxy-Authenticate、Upgrade、WWW-Authenticate、X-Frame-Options、X-Content-Type-Options と、捨てるヘッダー、Expires、Last-Modified は前のまま。他は同じ名前を除いて後ろに足す。
- INTERNET_OPTION_REQUEST_FLAGS は、覚えから返せば 1、覚えを作れない要求 (GET でない、NO_CACHE_WRITE、no-store、206) は 0x40、覚えが無い FROM_CACHE は 8。

### 旗と呼んだ側のヘッダー

- FROM_CACHE は古くても返し、覚えが無ければ HttpSendRequest が 2 で失敗する (読むと 0 バイト)。
- RELOAD は引かずに取る。RESYNCHRONIZE はいつも問い直す。HYPERLINK は、期限も `Last-Modified` も無いか古ければ問い直す。
- 呼んだ側の `If-Modified-Since`・`If-None-Match`・`Range` がある要求は覚えを引かない (304 は本文の無い返事として渡す)。`If-Unmodified-Since` と `Cache-Control` は引くのを変えない。

## 状態の知らせ (guest/wininetstatus.golden)

同期のハンドルの InternetSetStatusCallback。手続きは呼んだスレッドで、関数の中で順に呼ばれる。引数の文字は ANSI で長さは終わりの 0 を含むバイト数。W の手続きには、引く名前 (10) と移り先の URL (110) だけを UTF-16 で渡し、長さは終わりの 0 を除く文字の数。

- 手続きを置くと前の手続き (無ければ 0) を返して最後のエラーを 0 にし、無いハンドルは -1 と ERROR_INVALID_HANDLE。子のハンドルは作ったときの親の手続きを写し、後で親に置いても変わらない。
- 呼び出し側の値が 0 のハンドルは知らせを受けない。HANDLE_CREATED (60) は親のハンドルに、作ったハンドルの値 (0 なら親の値) で呼ぶ。InternetOpenUrl の作る接続は見えず、要求だけを InternetOpen のハンドルに知らせる。
- 送信: DETECTING_PROXY (80)、付ける Cookie があれば 320 (`[数, 0, 0]`)、名前をプロセスで初めて引くときは 10・11 (番地の文字も同じ)、新しい接続は 20・21、30、31 (送ったバイト数)、受け取るたびに 40・41 (バイト数、閉じられたら 0)、覚えた Cookie があれば 321 (`[期限の無い数, 期限のある数, 合計, 0, 0, 0, 0]`)。
- `localhost` は 11 に `[::1]` を知らせ、`[::1]` への 20 の後で 127.0.0.1 へつなぐ。
- 覚えた返事で答えるときは 327 (`[1, 0, 0, 0]`、NO_COOKIES の要求には呼ばない) だけ。リダイレクトは 110 (移り先の URL) の後に次の送信の知らせが続く。認証の送り直しは 80 から繰り返す。
- 相手が閉じた (または閉じることになる) 接続は 50・51。
- InternetCloseHandle は、子を作った順に、親より先に HANDLE_CLOSING (70、閉じるハンドル)。

## 非同期の送受信 (guest/wininetasync.golden)

InternetOpen に INTERNET_FLAG_ASYNC を置いたセッションの下のハンドル。

- InternetConnect と HttpOpenRequest はその場で返る。
- HttpSendRequest と InternetOpenUrl は FALSE (NULL) と 997 (ERROR_IO_PENDING) を返し、知らせは別のスレッドで呼ぶ。
- InternetReadFile と InternetQueryDataAvailable は、すぐ読めれば TRUE。通信を待つときは呼んだスレッドで 40 を呼んで FALSE と 997。読むのは、頼んだ大きさか本文の終わりまで待つ。
- 終わりは 100 (INTERNET_STATUS_REQUEST_COMPLETE)。中身は INTERNET_ASYNC_RESULT (戻り値は番地の幅、誤りは DWORD)。長さは 32 ビットで 8、x64 で 16。送りと読みは戻り値 1 と誤り 0、InternetQueryDataAvailable の誤りの欄は読めるバイト数、InternetOpenUrl の戻り値は作ったハンドル、失敗は戻り値 0 と誤り。
- 呼び出し側の値が 0 か手続きが無ければ、何も呼ばずに操作は進む。
- 操作を待っているハンドルを閉じると、接続を閉じて (50・51)、戻り値 0 と 12017 の 100、70 の順に別のスレッドで呼ぶ。
- InternetOpenUrl の知らせはハンドルを作った知らせ (60) も別のスレッドで呼ぶ。100 は InternetOpen のハンドルに呼び出し側の値で知らせ、失敗なら要求の 70 の後。

## InternetCanonicalizeUrl (guest/canonurl.golden)

規則は `sake_wininet_core::canon`。旗は ICU_NO_ENCODE・ICU_NO_META・ICU_ENCODE_SPACES_ONLY・ICU_BROWSER_MODE・ICU_ENCODE_PERCENT・ICU_ESCAPE の組み合わせを扱う。

- ICU_BROWSER_MODE と ICU_ESCAPE は、この関数の答えを変えない。
- ICU_DECODE を含む呼び出しと、ASCII でない字を含む W の呼び出しは止まる。
- 長さは字の数 (W も同じ)。成功では終わりの 0 を含まない。入れ物が足りなければ 122 と、終わりの 0 を含む要る数。長さに 0 を渡すと 87。
- 共有の道のホストに `#` があると、ホストの後の `\` は全て `/` になる。
