/*
 * 異常な終わりの縦断シナリオ (msvcrt.dll の abort): コンソールのアプリケーションの abort は、標準エラーへ
 * "abnormal program termination" を書いてから SIGABRT の関数を呼び、終了コード 3 で終わる。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力・標準エラー・
 * 終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

static void __cdecl on_abort(int number) {
    fprintf(stdout, "handler=%d\n", number);
    fflush(stdout);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    __set_app_type(1);
    fprintf(stdout, "abort: start\n");
    fflush(stdout);
    signal(SIGABRT, on_abort);
    abort();
}
