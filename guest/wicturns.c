/*
 * oleaut32 を読み込む二つの道 (GIF のデコーダーと、覚え書きの塊を渡すとき) の順を変えたときの、最後のエラーと、CoUninitialize の後に残る
 * DLL の測定。手順は wicloaded.h。
 */
#include "wicloaded.h"

static void leave(void) {
    loaded();
    line("released", RELEASE(wic));
    SetLastError(MARK);
    CoUninitialize();
    line("uninitialized", GetLastError());
    loaded();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    noted("/none");
    opened(2);
    noted("/iTXt");
    leave();
    wic = factory();
    noted("/none");
    noted("/iTXt");
    opened(2);
    noted("none");
    leave();
    wic = factory();
    noted("none");
    noted("/iTXt");
    noted("/iTXt/xmp");
    opened(3);
    can("cmyk", F_BGR24, F_CMYK);
    can("cmyk", F_BGR24, F_CMYK);
    leave();
    put("wicturns: end\r\n");
    ExitProcess(42);
}
