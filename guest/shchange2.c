/*
 * 変化の知らせ (SHChangeNotify) の、関連付けの知らせの後のラストエラーがどの呼び出しの後に変わるかを見る。
 */
#include "out.h"

typedef unsigned int UINT;

IMPORT void WINAPI SHChangeNotify(LONG event, UINT flags, const void *first, const void *second);

IMPORT long WINAPI SHGetSpecialFolderLocation(HANDLE window, int folder, void **list);

static const unsigned short WIDE[] = {'C', ':', '\\', 's', 'a', 'k', 'e', '-', 'n', 'o', 'n', 'e', 0};

static void notify(const char *name, LONG event, UINT flags, const void *first) {
    SetLastError(0x1234);
    SHChangeNotify(event, flags, first, NULL);
    line(name, GetLastError());
}

void entry(void) {
    static const char PATH[] = "C:\\sake-none";
    static const unsigned char EMPTY[2] = {0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    notify("unknown-type", 0x2, 0x8, PATH);
    notify("assoc", 0x08000000, 0, NULL);
    notify("assoc", 0x08000000, 0, NULL);
    notify("none", 0, 0, NULL);
    notify("create-null", 0x2, 0x1, NULL);
    notify("dword", 0x2, 0x3, (const void *)1);
    notify("assoc", 0x08000000, 0, NULL);
    notify("empty-list", 0x2, 0, EMPTY);
    notify("assoc", 0x08000000, 0, NULL);
#ifndef _WIN64
    /* x64 の sake は ITEMIDLIST を返す SHGetSpecialFolderLocation を持たないので、32 ビットだけで見る。 */
    {
        void *documents = NULL;
        line("location", (DWORD)SHGetSpecialFolderLocation(NULL, 5, &documents));
        notify("assoc", 0x08000000, 0, NULL);
        notify("real-list", 0x1000, 0, documents);
        notify("assoc", 0x08000000, 0, NULL);
    }
#endif
    notify("printer-a", 0x2, 0x2, PATH);
    notify("assoc", 0x08000000, 0, NULL);
    notify("type-4", 0x2, 0x4, PATH);
    notify("assoc", 0x08000000, 0, NULL);
    notify("create-w", 0x2, 0x5, WIDE);
    notify("assoc", 0x08000000, 0, NULL);
    notify("assoc-path", 0x08000000, 0x1, PATH);
    notify("assoc", 0x08000000, 0, NULL);
    notify("create-a", 0x2, 0x1, PATH);
    notify("assoc", 0x08000000, 0, NULL);
    put("finished\r\n");
    ExitProcess(42);
}
