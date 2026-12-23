/*
 * CanConvert が残す最後のエラーと、その後の「プロセスで初めて」の最後のエラーの測定。初めに CMYK でない形式、次に CMYK を二度ずつ尋ねる。
 * 手順は wicloaded.h。
 */
#include "wicloaded.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    can("bgra", F_BGR24, F_BGRA);
    can("bgra", F_BGR24, F_BGRA);
    can("cmyk", F_BGR24, F_CMYK);
    can("cmyk", F_BGR24, F_CMYK);
    loaded();
    opened(3);
    opened(2);
    noted("/iTXt/xmp");
    noted("none");
    ink();
    loaded();
    RELEASE(wic);
    CoUninitialize();
    wic = factory();
    can("cmyk", F_BGR24, F_CMYK);
    can("cmyk", F_BGR24, F_CMYK);
    noted("/iTXt");
    put("wiccan: end\r\n");
    ExitProcess(42);
}
