# rpcrt4 の測定

## Uuid*・RpcStringFree* (uuid.golden・uuidfirst.golden・uuidload.golden、CI の windows-2025、2026-12-22、masu の移植)

- UuidToStringA・W: 波括弧の無い小文字の 8-4-4-4-12。プロセスのヒープの 37 バイト (W は 74 バイト) のブロック。RpcStringFreeA・W はブロックを放して変数を NULL にする。NULL の変数も RPC_S_OK。
- UuidFromStringA・W: NULL は 0 の UUID で RPC_S_OK。36 字の 8-4-4-4-12 (大文字も) だけを読み、前後の空白・波括弧・余る字は RPC_S_INVALID_STRING_UUID (1705) で出力を変えない。
- UuidEqual・UuidIsNil: 1 か 0 で、状態は RPC_S_OK。NULL は 0 の UUID。
- UuidCreate: 0、版 4、変種 2。UuidCreateSequential: 版 1、変種 2。続けて呼ぶと初めの 4 バイトだけが 1 増える。答えは網の番地の有無で 0 か RPC_S_UUID_LOCAL_ONLY (1824) なので、golden はどちらかであることだけを持つ。sake の機械は網の番地を持たないので 1824。
- rpcrt4 は、要る関数が初めて呼ばれたときに自分を初期化し、最後のエラーを ERROR_ACCESS_DENIED (5) にする。プロセスで一度だけ。

| 最初の呼び出し | 初期化 | golden |
| --- | --- | --- |
| UuidFromStringA (読める文字列) | する | uuidfirst |
| UuidFromStringA (読めない文字列) | する | uuidbad |
| UuidFromStringA (NULL) | しない | uuidnull |
| UuidFromStringW | しない | uuidunits |
| UuidToStringA | する | uuid |
| UuidToStringW | する | uuidwide |
| UuidCreate | しない | uuidnew |

## export の名前 (exportsetc.golden、CI の windows-2025、2026-12-22)

- rpcrt4・ncrypt・dnsapi など 26 個の DLL の名前。rpcrt4 は 571 個の入口と 570 個の名前。
