/*
 * 実行中に読み込む DLL (guest/plug*.c) の初期化の関数が共に使う、知らせの記録: 理由と、三つ目の引数が NULL でないかと、
 * 受けた時点の最後のエラーを書き、最後のエラーを `mark` にする。新しいスレッドの初めの最後のエラーは Windows の
 * ローダの内側の値なので、スレッドの初めと終わりの知らせでは最後のエラーを書かない。
 */
#include "out.h"

static void notice(const char *name, DWORD reason, LPVOID reserved, DWORD mark) {
    DWORD error = GetLastError();
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("  ");
    put(name);
    put(" reason=");
    put_hex(reason);
    put(" reserved=");
    put_hex(reserved != NULL);
    if (reason < 2) {
        put(" error=");
        put_hex(error);
    }
    put("\r\n");
    SetLastError(mark);
}
