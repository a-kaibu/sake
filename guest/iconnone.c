/*
 * アイコンの組の無い資源を持つ実行ファイルと、その写しの ExtractIconA (shell32)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI ExtractIconA(HANDLE instance, LPCSTR file, DWORD index);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *into, DWORD size);
IMPORT HANDLE WINAPI CreateFileA(LPCSTR path, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE model);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const void *info, DWORD usage, void **bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI DrawIconEx(HANDLE dc, LONG x, LONG y, HANDLE icon, LONG width, LONG height, DWORD step, HANDLE brush, DWORD flags);

#define MARK 1234u

/* アイコンを白い面に等倍で描いて、一番上の行の左の 8 画素を印の 8 ビットにして書く。 */
static void show(HANDLE icon) {
    static const DWORD header[11] = {40, 32, 0xffffffe0u, 0x00200001u, 0, 0, 0, 0, 0, 0, 0};
    DWORD *bits = NULL;
    DWORD mark = 0;
    DWORD i;
    HANDLE dc = CreateCompatibleDC(NULL);
    HANDLE bitmap = CreateDIBSection(dc, header, 0, (void **)&bits, NULL, 0);
    SelectObject(dc, bitmap);
    for (i = 0; i < 32 * 32; i++) {
        bits[i] = 0x00ffffffu;
    }
    line(" drawn", (DWORD)DrawIconEx(dc, 0, 0, icon, 32, 32, 0, NULL, 3));
    for (i = 0; i < 8; i++) {
        mark = mark * 2 + ((bits[i] & 0xffffffu) != 0);
    }
    line(" mark", mark);
}

static void ask(const char *name, const char *path) {
    static const DWORD indexes[] = {0, 1, 2, 3, 4, 100, 0x7fffffffu, 0xffffffffu, 0xfffffffeu, 0xfffffffbu, 0xffffff9cu, 0xfffffffdu, 0x80000000u};
    DWORD i;
    put(name);
    put("\r\n");
    for (i = 0; i < sizeof indexes / sizeof indexes[0]; i++) {
        SetLastError(MARK);
        HANDLE icon = ExtractIconA(NULL, path, indexes[i]);
        DWORD error = GetLastError();
        put(" index=");
        put_hex(indexes[i]);
        put(" error=");
        put_hex(error);
        if ((__UINTPTR_TYPE__)icon > 0xffff) {
            put(" icon\r\n");
            show(icon);
            line(" destroy", (DWORD)DestroyIcon(icon));
        } else {
            line(" value", (DWORD)(__UINTPTR_TYPE__)icon);
        }
    }
}

void entry(void) {
    static char self[260];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconnone: start\r\n");
    GetModuleFileNameA(NULL, self, sizeof self);
    ask("self", self);
    line("copied", (DWORD)CopyFileA(self, "copy.exe", 0));
    ask("copy", "copy.exe");
    put("iconnone: end\r\n");
    ExitProcess(42);
}
