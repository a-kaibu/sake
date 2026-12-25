/*
 * Windows の DLL が export する名前を全て書くゲスト。DLL を LoadLibraryA で読み込み、ゲストのメモリの PE の
 * export の表から名前を順に読む (名前の無い序数だけの export は数だけ)。sake の GetProcAddress は、この
 * golden に載る名前だけを在るものとして扱う (表の DLL の、Windows に無い名前は NULL)。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(const char *name);

/* 後から測る DLL は別のゲスト (guest/exportsux.c) が名前と DLL の並びを決めてこのファイルを読み込む。 */
#ifndef EXPORTS_NAME
#ifdef _WIN64
/* x64 の DLL (guest/x64exports.c)。 */
#define EXPORTS_NAME "x64exports"
#else
#define EXPORTS_NAME "exports"
#endif
static const char *const dlls[] = {
    "kernel32.dll", "kernelbase.dll", "user32.dll", "gdi32.dll", "advapi32.dll", "ole32.dll", "oleaut32.dll",
    "shell32.dll", "winmm.dll", "dsound.dll", "ddraw.dll", "version.dll", "mpr.dll", "comctl32.dll", "imm32.dll",
    "kernel.appcore.dll", "combase.dll", "ntdll.dll", "shlwapi.dll", "shcore.dll", "d3d11.dll",
    "dxgi.dll", "netapi32.dll", "usp10.dll", "d3d9.dll", "msacm32.dll", "comdlg32.dll", "wtsapi32.dll",
    "gdiplus.dll",
};
#endif

/* PE の見出しから、export の表の番地の欄まで。 */
#ifdef _WIN64
#define EXPORT_DIRECTORY 0x88u
#else
#define EXPORT_DIRECTORY 0x78u
#endif

static DWORD at(const unsigned char *base, DWORD offset) {
    const unsigned char *p = base + offset;
    return (DWORD)p[0] | ((DWORD)p[1] << 8) | ((DWORD)p[2] << 16) | ((DWORD)p[3] << 24);
}

static void names_of(const char *dll) {
    const unsigned char *base = (const unsigned char *)LoadLibraryA(dll);
    DWORD nt, directory, functions, count, names, i;
    put(dll);
    if (base == NULL) {
        put(" missing\r\n");
        return;
    }
    nt = at(base, 0x3C);
    directory = at(base, nt + EXPORT_DIRECTORY);
    functions = at(base, directory + 0x14);
    count = at(base, directory + 0x18);
    names = at(base, directory + 0x20);
    put(" functions=");
    put_hex(functions);
    put(" names=");
    put_hex(count);
    put("\r\n");
    for (i = 0; i < count; i++) {
        put(" ");
        put((const char *)(base + at(base, names + 4 * i)));
        put("\r\n");
    }
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(EXPORTS_NAME ": start\r\n");
    for (i = 0; i < sizeof dlls / sizeof dlls[0]; i++) {
        names_of(dlls[i]);
    }
    put(EXPORTS_NAME ": end\r\n");
    ExitProcess(42);
}
