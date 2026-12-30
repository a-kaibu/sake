/*
 * BufferedPaintInit と BufferedPaintUnInit が最後のエラーを変えるのはいつか。プロセスで初めて描画のバッファの関数を呼ぶ所から問う。
 */
#include "row.h"

IMPORT long WINAPI BufferedPaintInit(void);
IMPORT long WINAPI BufferedPaintUnInit(void);

typedef long(WINAPI *Call)(void);

static void ask(const char *name, Call call) {
    DWORD value;
    SetLastError(MARK);
    value = (DWORD)call();
    add_error(GetLastError());
    add_text(name);
    add('=');
    add_number(value);
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    ask("uninit", BufferedPaintUnInit);
    ask("uninit", BufferedPaintUnInit);
    ask("init", BufferedPaintInit);
    ask("uninit", BufferedPaintUnInit);
    ask("uninit", BufferedPaintUnInit);
    ExitProcess(42);
}
