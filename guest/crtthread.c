/*
 * 静的に組み込んだ UCRT の _beginthreadex と終了の処理が見る物の縦断シナリオ。
 *
 * - params.*: PEB の ProcessParameters の旗 (_beginthreadex と終了の処理は ProcessParameters の Flags の一番上のビットが
 *   立っていないとき AppPolicy を聞く)。
 * - policy.*: LoadLibraryExW("api-ms-win-appmodel-runtime-l1-1-2", LOAD_LIBRARY_SEARCH_SYSTEM32) の kernel.appcore の
 *   AppPolicyGetThreadInitializationType と AppPolicyGetProcessTerminationMethod。引数は今のスレッドの実効の
 *   トークンを指す -6 と、他の値。
 * - leave.*: FreeLibraryAndExitThread で終わるスレッドの終了コードと、渡したモジュールがまだ使えるか。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryExW(const WCHAR *name, HANDLE file, DWORD flags);
IMPORT LPVOID WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT BOOL WINAPI GetModuleHandleExW(DWORD flags, const WCHAR *name, HANDLE *module);
IMPORT __declspec(noreturn) void WINAPI FreeLibraryAndExitThread(HANDLE module, DWORD code);

#define MARK 1234u
#define LOAD_LIBRARY_SEARCH_SYSTEM32 0x800u
#define FROM_ADDRESS 4u

typedef LONG(WINAPI *POLICY)(HANDLE token, DWORD *policy);

static const WCHAR runtime_name[] = {'a', 'p', 'i', '-', 'm', 's', '-', 'w', 'i', 'n', '-', 'a', 'p', 'p', 'm', 'o', 'd', 'e',
                                     'l', '-', 'r', 'u', 'n', 't', 'i', 'm', 'e', '-', 'l', '1', '-', '1', '-', '2', 0};

static void ask(const char *name, POLICY policy, const char *what, HANDLE token, DWORD *place) {
    LONG got;
    DWORD error;
    SetLastError(MARK);
    got = policy(token, place);
    error = GetLastError();
    put("policy.");
    put(name);
    put(".");
    put(what);
    put(" returned=");
    put_hex((DWORD)got);
    if (place != NULL) {
        put(" value=");
        put_hex(*place);
    }
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void policy(HANDLE runtime, const char *name) {
    POLICY address = (POLICY)GetProcAddress(runtime, name);
    DWORD value;
    put("policy.");
    put(name);
    line(".found", address != NULL);
    if (address == NULL) {
        return;
    }
    value = 0xCCCCCCCCu;
    ask(name, address, "effective", (HANDLE)-6, &value);
    value = 0xCCCCCCCCu;
    ask(name, address, "process", (HANDLE)-4, &value);
    value = 0xCCCCCCCCu;
    ask(name, address, "thread", (HANDLE)-5, &value);
    value = 0xCCCCCCCCu;
    ask(name, address, "null", NULL, &value);
}

static DWORD WINAPI leaver(LPVOID module) {
    FreeLibraryAndExitThread(module, 0x77u);
}

static void leave(const char *name, HANDLE module) {
    DWORD code = 0;
    HANDLE thread = CreateThread(NULL, 0, leaver, module, 0, NULL);
    put("leave.");
    put(name);
    put(" waited=");
    put_hex(WaitForSingleObject(thread, INFINITE));
    GetExitCodeThread(thread, &code);
    put(" code=");
    put_hex(code);
    put("\r\n");
    CloseHandle(thread);
}

void entry(void) {
    const DWORD *peb;
    const DWORD *params;
    HANDLE runtime;
    HANDLE own = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtthread: start\r\n");

    __asm__ volatile("movl %%fs:0x30, %0" : "=r"(peb));
    params = (const DWORD *)peb[4];
    line("params.present", params != NULL);
    if (params != NULL) {
        line("params.flags_top", params[2] >> 31);
        line("params.normalized", params[2] & 1u);
        line("params.sizes_ordered", params[1] != 0 && params[1] <= params[0]);
        line("params.output", params[7] == (DWORD)out);
    }

    SetLastError(MARK);
    runtime = LoadLibraryExW(runtime_name, NULL, LOAD_LIBRARY_SEARCH_SYSTEM32);
    line("runtime.loaded", runtime != NULL);
    line("runtime.error", GetLastError());
    line("runtime.is_appcore", runtime == GetModuleHandleA("kernel.appcore.dll"));
    policy(runtime, "AppPolicyGetThreadInitializationType");
    policy(runtime, "AppPolicyGetProcessTerminationMethod");

    line("own.referenced", (DWORD)GetModuleHandleExW(FROM_ADDRESS, (const WCHAR *)(DWORD)&entry, &own));
    leave("exe", own);
    leave("null", NULL);
    LoadLibraryA("ddraw.dll");
    LoadLibraryA("ddraw.dll");
    leave("ddraw", GetModuleHandleA("ddraw.dll"));
    line("leave.ddraw.kept", GetModuleHandleA("ddraw.dll") != NULL);
    leave("ddraw_last", GetModuleHandleA("ddraw.dll"));
    line("leave.ddraw_last.kept", GetModuleHandleA("ddraw.dll") != NULL);
    put("crtthread: exit\r\n");
    ExitProcess(42);
}
