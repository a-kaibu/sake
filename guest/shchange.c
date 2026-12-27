/*
 * 変化の知らせ (SHChangeNotify)。知らせの種類と項目の渡し方ごとに、呼んだ後のラストエラーを見る。初めの呼び出しと後の呼び出しが
 * 違うかを見るため、同じ知らせを繰り返す。
 */
#include "out.h"

typedef unsigned int UINT;

IMPORT void WINAPI SHChangeNotify(LONG event, UINT flags, const void *first, const void *second);

static const unsigned short WIDE[] = {'C', ':', '\\', 's', 'a', 'k', 'e', '-', 'n', 'o', 'n', 'e', 0};

static void notify(const char *name, LONG event, UINT flags, const void *first, const void *second) {
    SetLastError(0x1234);
    SHChangeNotify(event, flags, first, second);
    line(name, GetLastError());
}

void entry(void) {
    static const char PATH[] = "C:\\sake-none";
    static const char OTHER[] = "C:\\sake-other";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    notify("assoc", 0x08000000, 0, NULL, NULL);
    notify("create-a", 0x2, 0x1, PATH, NULL);
    notify("create-a", 0x2, 0x1, PATH, NULL);
    notify("assoc", 0x08000000, 0, NULL, NULL);
    notify("create-a", 0x2, 0x1, PATH, NULL);
    notify("create-w", 0x2, 0x5, WIDE, NULL);
    notify("delete", 0x4, 0x1, PATH, NULL);
    notify("mkdir", 0x8, 0x1, PATH, NULL);
    notify("rmdir", 0x10, 0x1, PATH, NULL);
    notify("attributes", 0x800, 0x1, PATH, NULL);
    notify("updatedir", 0x1000, 0x1, PATH, NULL);
    notify("updateitem", 0x2000, 0x1, PATH, NULL);
    notify("rename", 0x1, 0x1, PATH, OTHER);
    notify("flush", 0x2, 0x1001, PATH, NULL);
    notify("none", 0, 0, NULL, NULL);
    notify("assoc-flush", 0x08000000, 0x1000, NULL, NULL);
    /* 触れない番地と NULL の項目。 */
    notify("null-path", 0x2, 0x1, NULL, NULL);
    notify("bad-a", 0x2, 0x1, (const void *)0x1000, NULL);
    notify("bad-w", 0x1000, 0x5, (const void *)0x1000, NULL);
    notify("bad-list", 0x2, 0, (const void *)0x1000, NULL);
    put("finished\r\n");
    ExitProcess(42);
}
