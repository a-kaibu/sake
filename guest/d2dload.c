/*
 * d2d1.dll の読み込みの縦断シナリオ (kernel32 の LoadLibraryA・FreeLibrary・GetProcAddress)。
 *
 * d2d1.dll と user32.dll を import せずに始め、名前だけで初めて読み込み、読み込んだまま読み込み直し、放し切ってから読み込み直す。
 * 各呼び出しの前に最後のエラーを 1234 にし、答え・最後のエラー・d2d1.dll と user32.dll がハンドルを持つか・名前で引いた関数が
 * あるかを書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define MARK 1234u

static void answer(const char *label, DWORD value) {
    DWORD error = GetLastError();
    put(label);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void present(const char *label, const char *name) {
    HANDLE got;
    SetLastError(MARK);
    got = GetModuleHandleA(name);
    answer(label, (DWORD)(got != NULL));
}

static HANDLE load(const char *label) {
    HANDLE got;
    SetLastError(MARK);
    got = LoadLibraryA("d2d1.dll");
    answer(label, (DWORD)(got != NULL));
    return got;
}

static void drop(const char *label, HANDLE module) {
    BOOL done;
    SetLastError(MARK);
    done = FreeLibrary(module);
    answer(label, (DWORD)done);
}

void entry(void) {
    static const char *const names[] = {
        "D2D1ConvertColorSpace", "D2D1InvertMatrix", "D2D1IsMatrixInvertible", "D2D1MakeRotateMatrix",
        "D2D1MakeSkewMatrix", "D2D1SinCos", "D2D1Tan", "D2D1Vec3Length", "D2D1NoSuchName",
    };
    HANDLE module;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d2dload: start\r\n");
    present("before.d2d1", "d2d1.dll");
    present("before.user32", "user32.dll");
    module = load("first");
    present("first.d2d1", "d2d1.dll");
    present("first.user32", "user32.dll");
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        void *got;
        SetLastError(MARK);
        got = GetProcAddress(module, names[i]);
        answer(names[i], (DWORD)(got != NULL));
    }
    load("again");
    drop("free.one", module);
    present("one.d2d1", "d2d1.dll");
    drop("free.two", module);
    present("freed.d2d1", "d2d1.dll");
    module = load("reload");
    drop("free.reload", module);
    put("d2dload: end\r\n");
    ExitProcess(42);
}
