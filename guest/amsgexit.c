/*
 * 実行時のエラーで終わることの縦断シナリオ (msvcrt.dll の _amsg_exit): コンソールのアプリケーションは
 * 標準エラーへ "runtime error " と番号の文を書き、終了コード 255 で終わる。番号は MinGW の起動の部品が
 * 使う 31 (CRT を二度初期化した)。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力・標準エラー・
 * 終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    __set_app_type(1);
    fprintf(stdout, "amsgexit: start\n");
    fflush(stdout);
    _amsg_exit(31);
}
