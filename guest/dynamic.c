/*
 * 後からの読み込みの縦断シナリオ (kernel32 の LoadLibraryA・FreeLibrary・GetProcAddress):
 *
 * - import に書いていない OS の DLL (ddraw.dll): 読み込むとハンドルが返り、拡張子の無い名前でも
 *   同じハンドル、GetModuleHandleA も同じ。読み込んでいなかった DLL を読み込むと最後のエラーは 0。GetProcAddress は関数を返す。読み込んだ数だけ放すと
 *   GetModuleHandleA は見つけない。
 * - import に書いた DLL (kernel32.dll と msvcrt.dll): LoadLibraryA と GetModuleHandleA は同じハンドルを
 *   返し、GetProcAddress は import で結んだ関数と同じアドレスを返す。msvcrt.dll に無い名前は
 *   ERROR_PROC_NOT_FOUND。放しても読み込んだまま。
 * - 無い DLL の読み込みと、読み込んでいないハンドルの FreeLibrary は ERROR_MOD_NOT_FOUND。
 * - 実行ファイル自身の export (関数、データ、kernel32 への転送): 名前と序数で引ける。無い名前と範囲の外の
 *   序数は ERROR_PROC_NOT_FOUND。ハンドルの NULL も実行ファイルとして引く。
 *
 * ハンドルとアドレスは実行のたびに変わるので、NULL かどうかと等しいかどうかを書く。各行の前に最後の
 * エラーを 1234 にし、関数の結果と最後のエラーを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define MARK 1234u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void not_imported(void) {
    HANDLE first;
    HANDLE again;
    void *create;
    SetLastError(MARK);
    first = LoadLibraryA("ddraw.dll");
    result("ddraw.load", first != NULL);
    SetLastError(MARK);
    again = LoadLibraryA("DDRAW");
    result("ddraw.load.bare", again == first);
    SetLastError(MARK);
    result("ddraw.handle", GetModuleHandleA("ddraw.dll") == first);
    SetLastError(MARK);
    create = GetProcAddress(first, "DirectDrawCreate");
    result("ddraw.proc", create != NULL);
    SetLastError(MARK);
    result("ddraw.free.first", (DWORD)FreeLibrary(first));
    SetLastError(MARK);
    result("ddraw.handle.once_freed", GetModuleHandleA("ddraw.dll") == first);
    SetLastError(MARK);
    result("ddraw.free.second", (DWORD)FreeLibrary(first));
    SetLastError(MARK);
    result("ddraw.handle.freed", GetModuleHandleA("ddraw.dll") != NULL);
    SetLastError(MARK);
    again = LoadLibraryA("ddraw.dll");
    result("ddraw.load.again", again != NULL);
    SetLastError(MARK);
    result("ddraw.free.again", (DWORD)FreeLibrary(again));
}

static void imported(void) {
    HANDLE kernel = GetModuleHandleA("kernel32.dll");
    HANDLE crt = GetModuleHandleA("msvcrt.dll");
    SetLastError(MARK);
    result("kernel32.load", LoadLibraryA("KERNEL32.DLL") == kernel && kernel != NULL);
    SetLastError(MARK);
    result("kernel32.proc", GetProcAddress(kernel, "GetLastError") == (void *)GetLastError);
    SetLastError(MARK);
    result("kernel32.free", (DWORD)FreeLibrary(kernel));
    SetLastError(MARK);
    result("kernel32.handle.after", GetModuleHandleA("kernel32.dll") == kernel);
    SetLastError(MARK);
    result("msvcrt.load", LoadLibraryA("msvcrt.dll") == crt && crt != NULL);
    SetLastError(MARK);
    result("msvcrt.proc", GetProcAddress(crt, "strlen") == (void *)strlen);
    SetLastError(MARK);
    result("msvcrt.proc.missing", GetProcAddress(crt, "sake_no_such_function") != NULL);
    SetLastError(MARK);
    result("msvcrt.free", (DWORD)FreeLibrary(crt));
    SetLastError(MARK);
    result("msvcrt.handle.after", GetModuleHandleA("msvcrt.dll") == crt);
}

/* 実行ファイルが出す関数とデータ (build.rs が kernel32 への転送 dynamic_forward も足す)。 */
__declspec(dllexport) DWORD dynamic_exported(void) {
    return 7;
}
__declspec(dllexport) DWORD dynamic_data = 0x1234;

static void own_exports(void) {
    HANDLE self = GetModuleHandleA(NULL);
    void *function = GetProcAddress(self, "dynamic_exported");
    void *data = GetProcAddress(self, "dynamic_data");
    DWORD ordinal;
    SetLastError(MARK);
    result("exe.function", function == (void *)dynamic_exported);
    result("exe.data", data == (void *)&dynamic_data);
    result("exe.forward", GetProcAddress(self, "dynamic_forward") == (void *)GetLastError);
    for (ordinal = 1; ordinal <= 3; ordinal++) {
        void *found;
        SetLastError(MARK);
        found = GetProcAddress(self, (LPCSTR)ordinal);
        put("exe.ordinal.");
        put_hex(ordinal);
        result("", (found == function ? 1u : 0u) | (found == data ? 2u : 0u) | (found == (void *)GetLastError ? 4u : 0u));
    }
    SetLastError(MARK);
    result("exe.missing", GetProcAddress(self, "sake_no_such_function") != NULL);
    SetLastError(MARK);
    result("exe.ordinal.outside", GetProcAddress(self, (LPCSTR)99) != NULL);
    SetLastError(MARK);
    result("exe.null", GetProcAddress(NULL, "dynamic_exported") == function);
    SetLastError(MARK);
    result("exe.null.missing", GetProcAddress(NULL, "sake_no_such_function") != NULL);
}

static void missing(void) {
    SetLastError(MARK);
    result("missing.load", LoadLibraryA("sake_no_such_library.dll") != NULL);
    SetLastError(MARK);
    result("missing.free", (DWORD)FreeLibrary((HANDLE)0x00FFFFF0));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dynamic: start\r\n");
    not_imported();
    imported();
    missing();
    own_exports();
    put("dynamic: exit\r\n");
    ExitProcess(42);
}
