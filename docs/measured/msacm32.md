# msacm32 を Windows 実機で測った規則

## ADPCM の復号 (guest/acmadpcm.golden)

- 計算は 32 ビットで回り込み、標本を 16 ビットに収める。Microsoft ADPCM の歩幅は 16 より小さくならない
- 頭が壊れた (IMA の歩幅の番号が 88 より大きい、Microsoft の係数の番号が 6 より大きい) ブロックがあると、答えは MMSYSERR_NOERROR のままで、
  元は全て使い、書いた数は 0。それより前のブロックの標本は出力先に書かれている
- 足りない最後のブロックは、IMA は捨て (使った数には入る)、Microsoft は頭があれば復号する。ACM_STREAMCONVERTF_BLOCKALIGN なら使った数にも入らない
- 出力先が足りなければ、IMA は一フレーム、Microsoft は一つの標本の単位で切る
- ACM_STREAMOPENF_NONREALTIME の無い流れで、IMA は一秒の標本 (チャンネルの数と周波数の積) が 88200 を越えれば ACMERR_NOTPOSSIBLE。Microsoft に上限は無い (guest/acmrates.golden)
- IMA の nAvgBytesPerSec はどの値でも開ける。cbSize・wBitsPerSample・フレームの数・係数が標準と違えば ACMERR_NOTPOSSIBLE
- acmStreamPrepareHeader と acmStreamConvert は最後のエラーを 0 にする (PCM どうしの変換は変えない)

## Microsoft ADPCM の圧縮 (guest/acmpack.golden・guest/acmmode.golden)

- ACM_STREAMOPENF_NONREALTIME の無い流れは、いつも係数の番号 1 と始めの歩幅 128 を使う。IMA ADPCM の答えは旗で変わらない
- ACM_STREAMOPENF_NONREALTIME の流れは、チャンネルごとに全ての係数でブロックを圧縮し、標本との差の二乗の和が最も小さいもの (同じなら番号の
  小さいもの) を使う。始めの歩幅は、三つ目から五つ目の標本と見込みの差の大きさの和の 1/12 (16 より小さければ 16)。無い標本は 0 として見る
- ブロックの残りが一フレームだけなら、二つ目のフレームを 0 にして頭だけを書く。ACM_STREAMCONVERTF_BLOCKALIGN で一ブロックに満たなければ何も使わない

## PCM どうしの変換 (guest/acmpcm.golden)

- 標本は 16 ビットの高さで扱う。8 ビットは (値 - 128) の 256 倍で、戻すときは上の 8 ビット。端数を丸めない
- 二つのチャンネルを一つにするときは足して 16 ビットに収める (半分にしない)。一つを二つにするときは同じ値を並べる
- 周波数は間を補わず、フレームを繰り返すか飛ばす。誤差の始めは大きい方の周波数の半分 (切り捨て) で、変換の度に始めに戻る
- 使うのは一フレームの単位だけ。出力先が足りなければ、出力先のフレームの数 × 元の周波数 ÷ 先の周波数 (切り捨て) のフレームだけを使う
- acmStreamSize はどちらの向きもフレームの数を切り上げる。0 バイトは MMSYSERR_INVALPARAM、一フレームに満たなければ ACMERR_NOTPOSSIBLE

## アプリが足した駆動部 (guest/acmuser.golden、CI の Windows)

- 足すと手続きに届く順は DRV_LOAD、DRV_ENABLE、DRV_OPEN (二つ目の引数は 0)、ACMDM_DRIVER_DETAILS、形式の種類ごとの ACMDM_FORMATTAG_DETAILS。
  DRV_LOAD か DRV_OPEN に 0 を答えると MMSYSERR_NODRIVER。全てのプロセスへ足すと、他の駆動部へ ACMDM_DRIVER_NOTIFY が届く
- 説明した数の形式の種類を答えない駆動部を足すと、Windows では呼び手のプロセスが異常終了する
- 15 より大きい旗は、出力先を変えずに MMSYSERR_INVALFLAG。同じ手続きを同じ範囲へ二度足すと MMSYSERR_ERROR
- 開いたままの駆動部を外すと MMSYSERR_ALLOCATED。外すと DRV_CLOSE、DRV_DISABLE、DRV_FREE が届く
- 駆動部を外せたときの最後のエラーは、Windows でも実行ごとに変わる (手続きの残した値のままか 0。同じゲストを同じ機械で六回測って、三つ目の駆動部は 0 が四回)。NULL のウィンドウへの知らせを足すときも 0 か 0x36B7。guest/acmuser.c はこの二つの値を書かない
- 駆動部を決めない acmFormatTagDetails は、その種類を扱う並びの終わりの駆動部に聞く。最も大きいものは、大きさの同じ中の初め
- 駆動部を決めない acmFormatSuggest は、求めた種類の大きさを並びの終わりの駆動部に聞いてから、並びの順に ACMDM_FORMAT_SUGGEST を送る
- 流れの知らせは、開いた駆動部の dwDriverId を渡す。頭の dwReservedDriver の後ろに、流れのハンドルと、用意したときの元と先を覚える
- 大きさを変えたまま下ろすと、頭の大きさは用意したときの値に戻り、答えは MMSYSERR_INVALPARAM。Windows の駆動部の流れでも同じ
- 並びは、このプロセスだけの駆動部 (fdwSupport に LOCAL) が新しい順、Windows の駆動部、全てのプロセスの駆動部。全てのプロセスの駆動部が二つあれば、acmDriverEnum と
  acmMetrics の優先の順位の問いのたびに入れ替わり、全ての駆動部へ ACMDM_DRIVER_NOTIFY が届く
- 全てのプロセスの駆動部を三つ足すか、二つあるときに外すと、Windows では呼び手のプロセスが異常終了する
- 流れを開く相手は、元と先が同じ種類なら ACMDRIVERDETAILS_SUPPORTF_CONVERTER、違えば SUPPORTF_CODEC の駆動部。駆動部を決めなければ、PCM でない側
  (どちらも PCM でなければ元) の種類の説明を聞き、その fdwSupport にも同じ旗があるものだけを開く。決めた駆動部には種類を確かめずに ACMDM_STREAM_OPEN を送る
- DRV_OPEN の pszAliasName は、acmDriverAdd に渡したモジュールの完全な名前の小文字
- プロセスが終わるときに残った駆動部には、並びの順に DRV_CLOSE、DRV_DISABLE、DRV_FREE が届く。全てのプロセスの駆動部が二つあれば、その二つには届かない

## 形式の勧め (guest/acmedge.golden・guest/acmadmin.golden・guest/acmleft.golden)

- 駆動部を決めなければ、PCM の変換が初めに答え、それが勧めなければ、写す先に形式の最も大きいもの (50 バイト) が入るときだけ全ての駆動部に列挙の順に
  (終わりの PCM の変換にももう一度) 聞く
- 駆動部は、種類・チャンネル・周波数・ビット数の順に、決めた欄を比べ、決めていない欄を写す先へ書く。違う欄で断っても、それまでに書いた欄は残る。
  駆動部を決めなければ、断った駆動部の書いた欄が重なる (guest/acmleft.golden)
- msadp32.acm は、圧縮を断るときは何も書かず、伸張は、チャンネルと周波数が合ってから書く
- l3codeca.acm は PCM の元をいつも断り、種類とビット数 (0) だけを書く。msg711.acm は 8 ビットの元を、msgsm32.acm は二つのチャンネルの元を、何も書かずに断る
- 種類を決めれば、元と求めた形式の両方を扱う駆動部だけに聞く。無ければ MMSYSERR_NODRIVER
- G.711 は A-law を、GSM 6.10 は一つのチャンネルだけを勧める。周波数はどれも元と同じ
- 決まりの無い旗 (0x00100000) は、msadp32.acm の他の全ての駆動部が MMSYSERR_NOTSUPPORTED で断る。msadp32.acm は見ない

## 形式の種類 (guest/acmadmin.golden・guest/acmedge.golden)

- 駆動部を決めずに PCM を聞くと PCM の変換が答えるが、最も大きいもの (ACM_FORMATTAGDETAILSF_LARGESTSIZE) は、同じ大きさなので初めの IMA の駆動部が答える
- 扱う駆動部の無い形式の最も大きいものは、fdwSupport が 0 の PCM

## 流れの答え (guest/acmstream.golden・guest/acmedge.golden・guest/acmmode.golden)

- 開いていないか閉じた HACMSTREAM は、旗が何でも MMSYSERR_INVALHANDLE
- 用意したままの頭があると acmStreamClose は MMSYSERR_INVALPARAM で、流れは開いたまま
- 大きさが 0 の出力先も用意でき、そのまま変換すると何も書かずに成功する。用意した後で 0 にすると MMSYSERR_INVALPARAM
- 同期の流れに知らせの受け手か値を渡すと MMSYSERR_INVALPARAM。どの駆動部も非同期には変換できず、ACMERR_NOTPOSSIBLE

- acmStreamOpen は出力先を始めに NULL にする。旗・NULL の形式・無い駆動部の答えでは最後のエラーを変えず、駆動部を探せば 0 にする
- 用意した頭は、元の大きさを減らしても変換できる。増やすか番地を変えるか出力先を 0 にすると MMSYSERR_INVALPARAM
- 大きさを変えたまま acmStreamUnprepareHeader を呼ぶと MMSYSERR_INVALPARAM だが、PREPARED の印は下りる
- acmFormatSuggest が勧める ADPCM のブロックは、一つのチャンネルにつき 11025 Hz まで 256、22050 Hz まで 512、その上は 1024 バイト
- どの駆動部も扱わない種類の元 (Ogg Vorbis の 0x6771 など) には、開いた駆動部は ACMERR_NOTPOSSIBLE、駆動部を決めなければ MMSYSERR_NODRIVER を答え、写す先は変えない。種類を 0 に決めた求めは、元が何でも MMSYSERR_INVALPARAM で最後のエラーを変えない (guest/acmforeign.golden、808 の PC)
- ADPCM から周波数だけが違う PCM を求めると ACMERR_NOTPOSSIBLE で、nChannels だけが元の数になる

## 駆動部 (guest/dxsound.golden、CI の Windows、体験版 4907)

- acmDriverEnum は Windows に初めから入っている六つを決まった順で渡し、呼び返しが FALSE なら止まる
- 形式の番号 0x11 (IMA ADPCM) を持つ駆動部は一つ。説明 (ACMDRIVERDETAILSA) と形式の種類 (ACMFORMATTAGDETAILSA) は golden の表
- 最後のエラー: msacm32.dll の中にある PCM の変換は変えない。別のファイルにある他の五つは、説明を聞く・開く・形式を聞く・閉じる度に
  0 にする。列挙が終わると 0 になる
- 初めて駆動部の一覧を使う関数は、最後のエラーを 0 にする (acmMetrics の形式の大きさの問いでも)
- acmDriverDetailsA は開いた HACMDRIVER も受け取る。acmDriverDetailsW は 28 バイト (fdwSupport まで) に満たない大きさだと、写した上で MMSYSERR_ERROR を答える (guest/acmleft.golden)
