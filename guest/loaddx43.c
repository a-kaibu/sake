/* guest/loaddx43u.c・loaddx35.c・loaddx35u.c は、先に読む DLL と import する DLL を替えてこのファイルを読み込む。 */
/*
 * 再頒布の d3dx9_43.dll を名前だけで読み込み、D3DXCreateEffect を GetProcAddress で引くゲスト (体験版 47d8 の起動の順)。
 * 戻り値が 0 かどうかと最後のエラーを書く。Windows 実機と sake で標準出力と終了コードを比べる。
 */
#include "out.h"

#define MARK 1234u
#ifndef LOAD_NAME
#define LOAD_NAME "loaddx43"
#define LOAD_FIRST "d3dx9_43.dll"
#define LOAD_FIRST_ENTRY "D3DXCreateEffect"
#define LOAD_SECOND "d3dx9_35.dll"
#endif

IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT void WINAPI SetLastError(DWORD error);

#ifdef LOAD_WITH_USER
/* 体験版と同じく user32 と gdi32 を import して、読み込みより先に始めておく。 */
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HANDLE WINAPI GetStockObject(int index);
#endif

static void row(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

void entry(void) {
    HANDLE module;
    HANDLE again;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(LOAD_NAME ": start\r\n");
#ifdef LOAD_WITH_USER
    row("desktop", GetSystemMetrics(0) > 0 && GetStockObject(0) != NULL);
#endif
    SetLastError(MARK);
    row("loaded.before", GetModuleHandleA(LOAD_FIRST) != NULL);
    module = LoadLibraryA(LOAD_FIRST);
    row("load", module != NULL);
    row("loaded.after", GetModuleHandleA(LOAD_FIRST) == module);
    row("user32", GetModuleHandleA("user32.dll") != NULL);
    row("gdi32", GetModuleHandleA("gdi32.dll") != NULL);
    row("create_effect", GetProcAddress(module, LOAD_FIRST_ENTRY) != NULL);
    row("no_such", GetProcAddress(module, "D3DXNoSuchName") != NULL);
    row("case", GetProcAddress(module, "d3dxassembleshader") != NULL);
    again = LoadLibraryA(LOAD_FIRST);
    row("again", again == module);
    row("other_version", LoadLibraryA(LOAD_SECOND) != module);
    row("free", (DWORD)(FreeLibrary(module) != 0));
    row("still", GetModuleHandleA(LOAD_FIRST) == module);
    put(LOAD_NAME ": end\r\n");
    ExitProcess(42);
}
