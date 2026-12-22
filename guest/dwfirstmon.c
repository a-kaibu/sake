/* モニターの設定から始める順: 描画の設定・モニター・形式の初めては互いに別か。 */
#include "dwfirst.h"
IMPORT void *WINAPI MonitorFromWindow(void *window, DWORD flags);

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("dwfirstmon");
    monitor("monitor", MonitorFromWindow(NULL, 1));
    machine("default");
    custom("custom", factory, F_ONE);
    substitute("alone", 0, ALONE);
    format("format", second, ARIAL, 400, F_ONE, JAPANESE);
    format("format again", factory, ARIAL, 400, F_ONE, JAPANESE);
    create("type", 2, &IID_FACTORY);
    done("dwfirstmon");
}
