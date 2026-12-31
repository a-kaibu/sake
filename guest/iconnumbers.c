/*
 * アイコンの番号の意味を問う ExtractIconA (shell32)。実行ファイル自身、その写し、アイコンのファイルに、順の番号と -1 と資源の番号の
 * 負の数を渡し、返ったアイコンのマスクの印で、どの組かを出力する。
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

typedef unsigned char BYTE;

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

/* `draw` が 0 なら、色のあるアイコン (ビットマップのファイルのもの) は描かない。 */
static void ask(const char *name, const char *path, int draw) {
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
            if (draw) {
                show(icon);
            }
            line(" destroy", (DWORD)DestroyIcon(icon));
        } else {
            line(" value", (DWORD)(__UINTPTR_TYPE__)icon);
        }
    }
}

/* 印 0x10 の 32x32 の 1 ビットの像 1 枚だけのアイコンのファイルを書く。 */
static void write_icon_file(const char *path, BYTE type) {
    static unsigned char file[6 + 16 + 40 + 8 + 128 + 128];
    DWORD written = 0;
    DWORD at = 22;
    DWORD i;
    HANDLE handle;
    file[2] = type;
    file[4] = 1;
    file[6] = 32;
    file[7] = 32;
    file[8] = 2;
    file[10] = 1;
    file[12] = 1;
    file[14] = (unsigned char)(40 + 8 + 128 + 128);
    file[15] = (unsigned char)((40 + 8 + 128 + 128) >> 8);
    file[18] = 22;
    file[at] = 40;
    file[at + 4] = 32;
    file[at + 8] = 64;
    file[at + 12] = 1;
    file[at + 14] = 1;
    file[at + 44] = 0xff;
    file[at + 45] = 0xff;
    file[at + 46] = 0xff;
    for (i = 0; i < 128; i++) {
        file[at + 176 + i] = 0x10;
    }
    handle = CreateFileA(path, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(handle, file, sizeof file, &written, NULL);
    CloseHandle(handle);
}

/* 印 0x20 と 0x40 の 32x32 の 1 ビットの像 2 枚のアイコンのファイルを書く。 */
static void write_two_icons(const char *path) {
    static unsigned char file[6 + 2 * 16 + 2 * (40 + 8 + 128 + 128)];
    DWORD written = 0;
    DWORD each;
    DWORD i;
    HANDLE handle;
    file[2] = 1;
    file[4] = 2;
    for (each = 0; each < 2; each++) {
        DWORD entry = 6 + 16 * each;
        DWORD at = 38 + each * (40 + 8 + 128 + 128);
        file[entry] = 32;
        file[entry + 1] = 32;
        file[entry + 2] = 2;
        file[entry + 4] = 1;
        file[entry + 6] = 1;
        file[entry + 8] = (unsigned char)(40 + 8 + 128 + 128);
        file[entry + 9] = (unsigned char)((40 + 8 + 128 + 128) >> 8);
        file[entry + 12] = (unsigned char)at;
        file[entry + 13] = (unsigned char)(at >> 8);
        file[at] = 40;
        file[at + 4] = 32;
        file[at + 8] = 64;
        file[at + 12] = 1;
        file[at + 14] = 1;
        file[at + 44] = 0xff;
        file[at + 45] = 0xff;
        file[at + 46] = 0xff;
        for (i = 0; i < 128; i++) {
            file[at + 176 + i] = (unsigned char)(0x20u << each);
        }
    }
    handle = CreateFileA(path, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(handle, file, sizeof file, &written, NULL);
    CloseHandle(handle);
}

static void write_bitmap(const char *path) {
    static const unsigned char file[58] = {'B', 'M', 58, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 24, 0};
    DWORD written = 0;
    HANDLE handle = CreateFileA(path, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(handle, file, sizeof file, &written, NULL);
    CloseHandle(handle);
}

void entry(void) {
    static char self[260];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconnumbers: start\r\n");
    GetModuleFileNameA(NULL, self, sizeof self);
    ask("self", self, 1);
    line("copied", (DWORD)CopyFileA(self, "copy.exe", 0));
    ask("copy", "copy.exe", 1);
    write_icon_file("one.ico", 1);
    ask("ico", "one.ico", 1);
    write_two_icons("two.ico");
    ask("two", "two.ico", 1);
    write_icon_file("one.cur", 2);
    ask("cur", "one.cur", 1);
    write_bitmap("one.bmp");
    ask("bmp", "one.bmp", 0);
    put("iconnumbers: end\r\n");
    ExitProcess(42);
}
