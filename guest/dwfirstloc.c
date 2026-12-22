/* 形式の地域の誤りから始める順: 地域の誤りは、形式の初めても誤りの初めても済ませるか。 */
#include "dwfirst.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("dwfirstloc");
    format("locale", factory, ARIAL, 400, F_ONE, SPACED);
    create("type", 2, &IID_FACTORY);
    substitute("alone", 0, ALONE);
    format("format", factory, ARIAL, 400, F_ONE, JAPANESE);
    machine("default");
    machine("default again");
    done("dwfirstloc");
}
