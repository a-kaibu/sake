/*
 * 体験版 4907 が読み込むシステムの DLL (usp10・d3d9・msacm32・comdlg32) を、名前だけで初めて読み込み、放し、完全な名前で
 * 読み込み直す縦断シナリオ (kernel32 の LoadLibraryA・FreeLibrary)。
 *
 * 各呼び出しの前に最後のエラーを 1234 にし、答え・最後のエラー・GetModuleFileNameA の書くパス、読み込む前と後と放した後に
 * GetModuleHandleA がハンドルを返す DLL (sake が関数の表を持つもの) を書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

#define MARK 1234u

static const char *const known[] = {
    "usp10.dll", "d3d9.dll", "msacm32.dll", "comdlg32.dll", "advapi32.dll", "gdi32.dll", "user32.dll", "ole32.dll", "oleaut32.dll",
    "shell32.dll", "winmm.dll", "dsound.dll", "ddraw.dll", "version.dll", "mpr.dll", "comctl32.dll", "imm32.dll", "shlwapi.dll", "ws2_32.dll",
};

static void loaded(const char *label) {
    DWORD i;
    put(label);
    put(":");
    for (i = 0; i < sizeof known / sizeof known[0]; i++) {
        if (GetModuleHandleA(known[i]) != NULL) {
            put(" ");
            put(known[i]);
        }
    }
    put("\r\n");
}

static HANDLE load(const char *label, const char *name) {
    char path[300];
    HANDLE got;
    DWORD error, len;
    SetLastError(MARK);
    got = LoadLibraryA(name);
    error = GetLastError();
    put(label);
    put(" null=");
    put_hex((DWORD)(got == NULL));
    put(" error=");
    put_hex(error);
    len = got == NULL ? 0 : GetModuleFileNameA(got, path, sizeof path);
    if (len != 0 && len < sizeof path) {
        path[len] = 0;
        put(" path=");
        put(path);
    }
    put("\r\n");
    return got;
}

static void drop(const char *label, HANDLE module) {
    BOOL done;
    SetLastError(MARK);
    done = FreeLibrary(module);
    put(label);
    put("=");
    put_hex((DWORD)done);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void one(const char *bare, const char *full) {
    HANDLE got;
    put("[");
    put(bare);
    put("]\r\n");
    loaded("before");
    got = load("bare", bare);
    loaded("after");
    drop("free", got);
    loaded("freed");
    got = load("full", full);
    load("again", full);
    drop("free", got);
    drop("free", got);
    loaded("freed");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadgfx: start\r\n");
    one("usp10.dll", "C:\\Windows\\system32\\usp10.dll");
    one("d3d9.dll", "C:\\Windows\\system32\\d3d9.dll");
    one("msacm32.dll", "C:\\Windows\\system32\\msacm32.dll");
    one("comdlg32.dll", "C:\\Windows\\system32\\comdlg32.dll");
    put("loadgfx: end\r\n");
    ExitProcess(42);
}
