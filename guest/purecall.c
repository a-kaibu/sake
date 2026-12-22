/*
 * 純粋仮想関数の呼び出しの縦断シナリオ (msvcrt.dll の _purecall): 起こす例外と、受けた後も続けられること。
 */
#include "out.h"
#include "crt.h"

IMPORT int _purecall(void);

static int seen(void *pointers) {
    const DWORD *record = *(const DWORD *const *)pointers;
    DWORD i;
    line("code", record[0]);
    line("flags", record[1]);
    line("params", record[4]);
    for (i = 0; i < record[4]; i++) {
        line("param", record[5 + i]);
    }
    return 1;
}

void entry(void) {
    int type;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (type = 0; type <= 2; type++) {
        __set_app_type(type);
        __try {
            line("type", (DWORD)type);
            _purecall();
            put("returned\r\n");
        } __except (seen(_exception_info())) {
            put("caught\r\n");
        }
    }
    ExitProcess(42);
}
