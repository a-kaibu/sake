/*
 * x64 のプロセスが、実行ファイルと同じ所の x64 の DLL を実行中に読み込み、関数を引いて呼び、放すことを出力する
 * (7z.exe の x64 版は 7z.dll をこう使う)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI FindResourceA(HANDLE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HANDLE module, HANDLE info);
IMPORT void *WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HANDLE module, HANDLE info);
IMPORT HANDLE WINAPI CreateFileA(LPCSTR name, DWORD access, DWORD share, void *security, DWORD how, DWORD flags, HANDLE like);
IMPORT BOOL WINAPI WriteFile(HANDLE file, const void *bytes, DWORD count, DWORD *written, void *overlapped);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define ID(n) ((LPCSTR)(unsigned long long)(n))

IMPORT HANDLE WINAPI CreateThread(void *security, unsigned long long stack, DWORD(*start)(void *), void *parameter, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT BOOL WINAPI GetExitCodeThread(HANDLE thread, DWORD *code);

typedef DWORD (*Value)(DWORD);

/* DLL を読み込んだ後に作るスレッドは、初めの前に DllMain が呼ばれても、引数を受け取る。 */
static DWORD worker(void *parameter) {
    return *(DWORD *)parameter + 1;
}

static void write_plug(void) {
    HANDLE info = FindResourceA(NULL, ID(1), ID(10));
    HANDLE file = CreateFileA("x64plug.dll", 0x40000000u, 0, NULL, 2, 0x80, NULL);
    DWORD written = 0;
    WriteFile(file, LockResource(LoadResource(NULL, info)), SizeofResource(NULL, info), &written, NULL);
    CloseHandle(file);
}

void entry(void) {
    HANDLE plug;
    void *found;
    static char path[320];
    DWORD len, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    write_plug();
    /* 7z.exe と同じく、実行ファイルの所の完全な名前で読み込む。 */
    len = GetModuleFileNameA(NULL, path, sizeof path - 16);
    while (len != 0 && path[len - 1] != '\\') {
        len--;
    }
    for (i = 0; i < sizeof "x64plug.dll"; i++) {
        path[len + i] = "x64plug.dll"[i];
    }

    SetLastError(1234);
    plug = LoadLibraryA(path);
    line("loaded", plug != NULL);
    line("error", GetLastError());
    line("handle", GetModuleHandleA("x64plug.dll") == plug);
    found = GetProcAddress(plug, "x64plug_value");
    line("found", found != NULL);
    line("value", found != NULL ? ((Value)found)(0x20) : 0);
    SetLastError(1234);
    line("missing", GetProcAddress(plug, "x64plug_missing") != NULL);
    line("missingerror", GetLastError());
    {
        static DWORD given = 0x1234;
        DWORD code = 0;
        HANDLE thread = CreateThread(NULL, 0, worker, &given, 0, NULL);
        WaitForSingleObject(thread, 0xFFFFFFFFu);
        GetExitCodeThread(thread, &code);
        line("thread", code);
        CloseHandle(thread);
    }
    line("again", LoadLibraryA("X64PLUG") == plug);
    line("free", (DWORD)FreeLibrary(plug));
    line("still", GetModuleHandleA("x64plug.dll") != NULL);
    line("free", (DWORD)FreeLibrary(plug));
    line("gone", GetModuleHandleA("x64plug.dll") == NULL);

    ExitProcess(42);
}
