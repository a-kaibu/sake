/*
 * CMYK への変換を初めにしたときの、後の「プロセスで初めて」の最後のエラーと、CoUninitialize の後に残る DLL の測定。手順は wicloaded.h。
 */
#include "wicloaded.h"

static void leave(void) {
    line("released", RELEASE(wic));
    SetLastError(MARK);
    CoUninitialize();
    line("uninitialized", GetLastError());
    loaded();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    ink();
    can("cmyk", F_BGR24, F_CMYK);
    can("cmyk", F_BGR24, F_CMYK);
    loaded();
    opened(3);
    opened(2);
    noted("/iTXt");
    noted("/iTXt/xmp");
    noted("none");
    loaded();
    leave();
    wic = factory();
    opened(3);
    opened(2);
    noted("/iTXt/xmp");
    ink();
    leave();
    put("wicinked: end\r\n");
    ExitProcess(42);
}
