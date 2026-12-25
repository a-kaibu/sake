/* 引数の誤りから始める順: 誤りの種類ごとに、初めての失敗が最後のエラーを 0 にするか。 */
#include "dwfirst.h"
IMPORT void *WINAPI MonitorFromWindow(void *window, DWORD flags);

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("dwfirst");
    format("weight", factory, ARIAL, 0, F_ONE, JAPANESE);
    format("size", factory, ARIAL, 400, 0, JAPANESE);
    format("null family", factory, NULL, 400, F_ONE, JAPANESE);
    format("null locale", factory, ARIAL, 400, F_ONE, NULL);
    custom("gamma", factory, 0);
    create("other", 1, &IID_OTHER);
    query_other();
    substitute("null", 0, NULL);
    substitute("none", 2, NULL);
    substitute("japanese", 0, JAPANESE);
    substitute("loose", 0, LOOSE);
    create("type", 2, &IID_FACTORY);
    substitute("alone", 0, ALONE);
    substitute("method", 9, JAPANESE);
    format("locale", factory, ARIAL, 400, F_ONE, SPACED);
    format("format", factory, ARIAL, 400, F_ONE, JAPANESE);
    custom("custom", factory, F_ONE);
    monitor("monitor null", NULL);
    monitor("monitor bad", (void *)0x12345678u);
    monitor("monitor", MonitorFromWindow(NULL, 1));
    format("second format", second, ARIAL, 400, F_ONE, JAPANESE);
    custom("second custom", second, F_ONE);
    done("dwfirst");
}
