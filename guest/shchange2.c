/*
 * 変化の知らせ (SHChangeNotify) の、関連付けの知らせの後のラストエラーがどの呼び出しの後に変わるかを見る。
 */
#include "out.h"

typedef unsigned int UINT;

IMPORT void WINAPI SHChangeNotify(LONG event, UINT flags, const void *first, const void *second);

static void notify(const char *name, LONG event, UINT flags, const void *first) {
    SetLastError(0x1234);
    SHChangeNotify(event, flags, first, NULL);
    line(name, GetLastError());
}

void entry(void) {
    static const char PATH[] = "C:\\sake-none";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    notify("unknown-type", 0x2, 0x8, PATH);
    notify("assoc", 0x08000000, 0, NULL);
    notify("assoc", 0x08000000, 0, NULL);
    notify("none", 0, 0, NULL);
    notify("assoc", 0x08000000, 0, NULL);
    notify("create-null", 0x2, 0x1, NULL);
    notify("assoc", 0x08000000, 0, NULL);
    notify("create-a", 0x2, 0x1, PATH);
    notify("assoc", 0x08000000, 0, NULL);
    put("finished\r\n");
    ExitProcess(42);
}
