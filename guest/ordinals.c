/*
 * Windows の DLL が export する序数を全て書くゲスト。DLL を LoadLibraryA で読み込み、ゲストのメモリの PE の export の表から、
 * 入口のある序数を順に、名前があれば名前を付けて書く。sake の GetProcAddress は、この golden の DLL の序数を実機の通りに引く。
 *
 * 続けて、入口の無い序数を GetProcAddress で引いたときの答えと最後のエラーを書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);

static const char *const dlls[] = {
    "comctl32.dll", "d3d12.dll", "dsound.dll", "oleaut32.dll", "shlwapi.dll", "uxtheme.dll", "ws2_32.dll", "xinput1_3.dll", "xinput1_4.dll", "xinput9_1_0.dll",
};

static DWORD at(const unsigned char *base, DWORD offset) {
    const unsigned char *p = base + offset;
    return (DWORD)p[0] | ((DWORD)p[1] << 8) | ((DWORD)p[2] << 16) | ((DWORD)p[3] << 24);
}

static DWORD half(const unsigned char *base, DWORD offset) {
    return (DWORD)base[offset] | ((DWORD)base[offset + 1] << 8);
}

/* 入口 index の名前 (無ければ NULL)。二つ以上の名前があれば、名前の表で初めのもの。 */
static const char *name_of(const unsigned char *base, DWORD directory, DWORD index) {
    DWORD names = at(base, directory + 24);
    DWORD i;
    for (i = 0; i < names; i++) {
        if (half(base, at(base, directory + 36) + 2 * i) == index) {
            return (const char *)(base + at(base, at(base, directory + 32) + 4 * i));
        }
    }
    return NULL;
}

static void ordinals_of(const char *dll) {
    const unsigned char *base = (const unsigned char *)LoadLibraryA(dll);
    DWORD directory, first, functions, i, missing;
    BOOL hole = FALSE;
    put(dll);
    if (base == NULL) {
        put(" missing\r\n");
        return;
    }
    directory = at(base, at(base, 60) + 24 + 96);
    first = at(base, directory + 16);
    functions = at(base, directory + 20);
    put(" first=");
    put_hex(first);
    put(" functions=");
    put_hex(functions);
    put("\r\n");
    missing = first + functions;
    for (i = 0; i < functions; i++) {
        const char *name;
        if (at(base, at(base, directory + 28) + 4 * i) == 0) {
            if (!hole) {
                missing = first + i;
                hole = TRUE;
            }
            continue;
        }
        put(" ");
        put_hex(first + i);
        name = name_of(base, directory, i);
        if (name != NULL) {
            put(" ");
            put(name);
        }
        put("\r\n");
    }
    SetLastError(1234);
    line("missing.found", GetProcAddress((HANDLE)base, (const char *)missing) != NULL);
    line("missing.error", GetLastError());
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ordinals: start\r\n");
    for (i = 0; i < sizeof dlls / sizeof dlls[0]; i++) {
        ordinals_of(dlls[i]);
    }
    put("ordinals: end\r\n");
    ExitProcess(42);
}
