/*
 * 塊の無い PNG の覚え書きに塊を尋ねるときの、「プロセスで初めて」の最後のエラーの測定。GUID・登録されている名前・登録されていない名前の順に尋ね、
 * 終わりに塊のある GIF に尋ねる。手順は wicloaded.h。
 */
#include "wicloaded.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    asked(4, "/{guid=568D8936-C0A9-4923-905D-DF2B38238FBC}");
    asked(4, "/hIST");
    asked(4, "/none");
    asked(2, "/hIST");
    asked(2, "/none");
    put("wicbare: end\r\n");
    ExitProcess(42);
}
