/*
 * 純粋仮想関数の呼び出しの縦断シナリオ (msvcrt.dll の _purecall): コンソールのアプリケーションでは標準エラーへ文を書いて終わる。
 * 標準エラーと終了コードも Windows 実機と比べる。
 */
#include "out.h"
#include "crt.h"

IMPORT int _purecall(void);

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    __set_app_type(1);
    put("before\r\n");
    _purecall();
    put("after\r\n");
    ExitProcess(42);
}
