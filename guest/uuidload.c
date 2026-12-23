/*
 * rpcrt4.dll の読み込みの縦断シナリオ (kernel32 の LoadLibraryA・FreeLibrary)。名前だけで読み込み、もう一度読み込み、二度放す。
 *
 * 読み込んだ後に UuidCreateSequential と UuidToStringA を二度ずつ呼び、プロセスで最初の呼び出しが変える最後のエラーを見る
 * (UuidCreateSequential の答えは網の番地の有無で 0 か 1824 なので、そのどちらかであることを書く。guest/uuidfirst.c)。
 *
 * 各呼び出しの前に最後のエラーを 1234 にし、答えが NULL でないことと最後のエラーを書く。
 */
#include "row.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef long(WINAPI *Sequential)(DWORD *id);
typedef long(WINAPI *ToString)(const DWORD *id, char **text);

static void result(const char *label, DWORD answer) {
    DWORD error = GetLastError();
    add_text(label);
    add_text("=");
    add_number(answer);
    add_error(error);
    finish();
    SetLastError(MARK);
}

void entry(void) {
    static const char *const names[] = {"UuidCreate", "UuidToStringW", "RpcStringFreeA", "UuidNoSuchName"};
    HANDLE module, again;
    Sequential sequential;
    ToString to_string;
    DWORD id[4];
    char *text;
    DWORD i;
    long got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("uuidload: start\r\n");
    SetLastError(MARK);
    module = LoadLibraryA("rpcrt4.dll");
    result("load", module != NULL);
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        result(names[i], GetProcAddress(module, names[i]) != NULL);
    }
    sequential = (Sequential)GetProcAddress(module, "UuidCreateSequential");
    to_string = (ToString)GetProcAddress(module, "UuidToStringA");
    for (i = 0; i < 2; i++) {
        got = sequential(id);
        result("sequential", got == 0 || got == 1824);
    }
    for (i = 0; i < 2; i++) {
        result("text", (DWORD)to_string(id, &text));
    }
    again = LoadLibraryA("rpcrt4");
    result("again", again == module);
    result("handle", GetModuleHandleA("RPCRT4.DLL") == module);
    result("free", (DWORD)FreeLibrary(again));
    put("uuidload: end\r\n");
    ExitProcess(42);
}
