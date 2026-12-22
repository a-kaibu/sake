/* 投げる失敗から始める順: 書体の集まりの初めての取り出しが最後のエラーを 0 にするか。 */
#include "dwfirstlist.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("dwfirstthrow");
    create("type", 2, &IID_FACTORY);
    listed("unchecked", factory, 0);
    format("format", factory, ARIAL, 400, F_ONE, JAPANESE);
    listed("checked", factory, 1);
    done("dwfirstthrow");
}
