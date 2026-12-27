# XAudio2 (xaudio2_9.dll) の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## XAudio2 2.7 (guest/xaudio27.golden・loadx27.golden)

- xaudio2_7.dll は CoCreateInstance (CLSID_XAudio2 = {5A508685-A254-4FBA-9B82-9A24B00306AF}) で使い、Initialize の後に声を作る。CI の Windows には
  COM の登録が無いので、golden は DLL の DllGetClassObject から作って測った。
- 声と状態の処理は 2.9 と同じ。違うのは IXAudio2 の表 (先頭に GetDeviceCount・GetDeviceDetails・Initialize)、CreateMasteringVoice の
  出力先が装置の番号、GetVoiceDetails が今の旗の無い 12 バイト、GetState に旗の引数が無いこと。
- 装置は一つで、番号 1 以上は XAUDIO2_E_INVALID_CALL。装置の形式は 2 チャンネル 48000 Hz の 32 ビット整数。
- 実機は、Initialize を二度呼ぶ、主の声の無いエンジンでソース声を作る、で落ちる。主の声の 0 でない旗、二つ目の主の声、nBlockAlign の
  合わないソース声は S_OK で、その後の動きは測っていない (sake は止める)。

## フィルタ (guest/xaudiofmix.golden・xaudiosub.golden)

- 状態はチャンネルごとの低域 l と帯域 b。`h = x - l - q b`、`b = f h + b`、`l = f b + l` の順 (f は Frequency、q は OneOverQ)。低域は l、帯域は b、
  高域は h、帯域除去は h + l。一次の低域は `l = f x + (1 - f) l`、一次の高域は `x - l`。種類や値を替えても状態は残る。
- 声のフィルタ、送りのフィルタ、音量と行列の順に掛かる。混ぜる声の音量は、入力の側 (声のフィルタの前) に掛かる。
- 標本が拍の途中で尽きると、残りは 0 を通した出力が鳴る。入力の無い拍で状態は初めに戻る。止めたソース声の状態は残る。
- 単精度の和は、後に作ったソース声から順、その後に段の順の混ぜる声 (同じ段は後に作った声から)。

## 周波数の変換 (guest/xaudiosrc.golden・xaudioratefloat・xaudioratepcm・xaudiorateratio・xaudioratequeue)

- ソース声の標本は、出力先の周波数に直線で補って変換してから、フィルタ、効果、音量に通す。出力の標本は、使う標本の列の前後の二つ a・b と
  重み t の `a + (b - a) t` (単精度)。初めの直前の標本は 0 で、使う標本はバッファの区切りに関係なく一続きに読む。
- 位置の端数は単精度で、比の小数部を一標本ごとに足し、1 以上なら 1 を引く (整数部は番号へ)。比は `周波数 / 出力の周波数 * 比の値` の順に丸める。
- 16 ビットの 1・2 チャンネルだけは、直前の標本を使い終え、書く先が 16 バイトに揃った後の 8 標本ずつを 32 ビットの固定小数で進める。端数と比の
  小数部は 2^24 倍を整数にして 8 ビット上へ (2 チャンネルは切り捨て、1 チャンネルは最も近い整数)、重みは小数の上 31 ビット。
- 一拍に使う標本の数は `端数 + 480 * 比` を倍精度で足して切り捨て、次の一つを加えた数 ([`sake_xaudio2_core::pace`])。
- 比が 1 の拍は使う標本をそのまま出す (前の拍の端数が残っていても)。
- 標本の要る拍で一つも使えなければ何も出さず、直前の標本を忘れる。一部だけなら足りない分を 0 にする。止めた声は状態を残す。

## Microsoft ADPCM の声 (guest/xaudioadpcm.golden・xaudioadplay.golden・xaudioadpcmcb.golden)

- 作れるのは 1・2 チャンネル、wBitsPerSample 4、cbSize 32、ブロックの標本の数が 32・64・128・256・512 で nBlockAlign と合い、係数が標準の 7 組のもの。
  nAvgBytesPerSec は見ない。バッファはブロックの区切りで、範囲の欄はブロックの標本の数の倍数。
- 復号は `p = ((s1 c1 + s2 c2) >> 8) + n delta` を 16 ビットに収め、次の刻み幅は `max(16, (ADAPT[n] delta) >> 8)` (32 ビットで回る)。初めの刻み幅は
  ブロックの頭の値そのまま。msacm32 の復号とは違う。
- ブロックの頭の係数の番号が 7 以上でも読む。7 から 22 は DLL の中で係数の表の後ろに並ぶ値が係数になる。23 以上は DLL の版が後ろに
  置くものしだいで、sake は止める (`Xaudio2Case::AdpcmPredictor`)。
- 拍はブロックを丸ごと使う。要る数から前の残りを引いた数を、ブロックの数に切り上げて復号し、余りは次の拍に出す。SamplesPlayed は復号した数、
  足りないバイトの数は足りないブロックの数 × nBlockAlign、OnBufferEnd は最後のブロックを復号した拍。
- 標本の要る拍で待ち行列にバッファが無ければ、残りが足りる数でも何も出さずに残りを捨てる。

## 効果 (XAPO、guest/xaudiofx.golden)

- 列を作る時は、全ての効果を順に調べて (IXAPO を問い合わせ、GetRegistrationProperties、Release)、効果を順に開き (調べ直し、IXAPO と
  IXAPOParameters を持ち、LockForProcess)、前の列を順に外す。LockForProcess の形式は 32 ビットの単精度の WAVEFORMATEXTENSIBLE、周波数は
  出力先の周波数、拍の長さは 480 標本。
- 掛かる順は、ソース声がフィルタ、効果、音量と行列。混ぜる声が入力の音量、フィルタ、効果、行列。主の声は、主の音量を掛けて足した後の
  流れに効果を掛ける (主の声の SetChannelVolumes は XAUDIO2_E_INVALID_CALL)。
- 無音の旗の付いた効果の出力は送り先の入力にならず、入力の無い声の効果は無音の旗を受ける。効果が無音の入力に音を出して旗を下ろせば、
  送り先はそれを受ける。
- 主の声を壊すと、前の列を外す前に全ての効果の Reset を呼ぶ。
- Process は鳴らすスレッドで呼ぶ。出力は入力と同じ場所で、混ぜる声の効果は入力の無い拍も呼ぶ (旗は XAPO_BUFFER_SILENT)。無効にした効果も
  呼び、有効の引数が 0 になる。
- SetEffectParameters は鳴らすスレッドの次の拍で IXAPOParameters::SetParameters になる。GetEffectParameters は呼んだスレッドで
  GetParameters を呼ぶ。IXAPOParameters の無い効果には何もせず S_OK。番号の効果が無ければ XAUDIO2_E_INVALID_CALL。
- sake の扱うのは、ソース声、混ぜる声、主の声の、チャンネルの数を変えない効果。周波数の変換を受けるソース声の効果は、変換の後の標本
  (出力先の周波数) を受ける (guest/xaudiofx.golden の converted)。

## エンジンの解放と効果の列 (guest/xaudiorel.golden)

- 声を残した最後の Release は、まず全ての効果の Reset を呼ぶ。順はソース声 (作った順の逆)、混ぜる声 (段の小さい順、同じ段は作った順の逆)、主の声。
- 続けて声ごとに外す (UnlockForProcess、IXAPOParameters の Release、IXAPO の Release)。順はソース声 (作った順)、混ぜる声 (段の小さい順、同じ段は作った順)、主の声。声の中は列の順。

## 音量メーター (CreateAudioVolumeMeter、guest/xaudiometer.golden)

- IUnknown と IXAPO は同じポインタ、IXAPOParameters は別のポインタで、参照の数は共通。
- 登録の情報: CLSID {4FC3B166-972A-40CF-BC37-7DB03DB2FBA3}、名前 "VolumeMeter"、旗 0x3F、版 1.0、入出力のバッファは一つずつ。
- 受ける形式は 32 ビットの単精度で 1〜64 チャンネル、1000〜200000 Hz。相手とチャンネルの数か周波数が違うと XAPO_E_FORMAT_UNSUPPORTED と近い形式 (拡張形式。一拍の秒ごとのバイト数と大きさは尋ねた形式のまま)。チャンネル 0 と 32 ビットでない単精度は E_INVALIDARG。
- LockForProcess は入出力のチャンネルの数が同じ単精度だけを受ける (周波数は違ってよい)。
- Process は標本を写さず、出力の旗と拍数に入力のものを書く。ピークは絶対値の最大で NaN を飛ばす。RMS は単精度で順に足した二乗の和を lock の拍数で割った平方根。NaN の標本があれば RMS は NaN。拍数 0 はピーク 0xFFC00000。無音の旗か無効なら 0。
- GetParameters は大きさを見ず、渡した番地の配列へ書く (NULL は飛ばす)。lock より多いチャンネルの値は初期化していないメモリ、lock していなければ落ちるので、sake はどちらも止まる。
- 列に付けるとき、出力のチャンネルの数を入力と変えると XAUDIO2_E_INVALID_CALL。
- 声の列では音量の前の値を測り、無効か停止の後は 0。

## 残りの作業

- 周波数の変換を受ける混ぜる声 (出力先と周波数の違う混ぜる声) の効果と、そこへ変換の要る音を送る形、チャンネルの数を変える効果: sake は止める。
- XAPOFX と CreateAudioReverb の効果。
