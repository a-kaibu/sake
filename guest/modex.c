/*
 * GetModuleHandleExW の旗ごとの答え (kernel32)。UCRT の _beginthreadex は旗 FROM_ADDRESS (4) で自分のモジュールの数を増やし、
 * 終了の処理は旗 0 で mscoree.dll を引く。
 *
 * - flags.<旗>.<引く物>: 戻り値、出力先が何の基底になったか、最後のエラー。出力先は呼ぶ前に 0xCCCCCCCC で埋める。
 * - count.*: 旗 4 と 0 が読み込んだ数を増やすか (その後の FreeLibrary と GetModuleHandleA で見る)。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT BOOL WINAPI GetModuleHandleExW(DWORD flags, const WCHAR *name, HANDLE *module);

#define MARK 1234u

static const WCHAR kernel32_name[] = {'k', 'e', 'r', 'n', 'e', 'l', '3', '2', '.', 'd', 'l', 'l', 0};
static const WCHAR kernel32_upper[] = {'K', 'E', 'R', 'N', 'E', 'L', '3', '2', 0};
static const WCHAR ddraw_name[] = {'d', 'd', 'r', 'a', 'w', '.', 'd', 'l', 'l', 0};
static const WCHAR mscoree_name[] = {'m', 's', 'c', 'o', 'r', 'e', 'e', '.', 'd', 'l', 'l', 0};
static const WCHAR empty_name[] = {0};

static void ask(const char *what, DWORD flags, const WCHAR *name) {
    HANDLE module = (HANDLE)0xCCCCCCCCu;
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = GetModuleHandleExW(flags, name, &module);
    error = GetLastError();
    put("flags.");
    put_hex(flags);
    put(".");
    put(what);
    put(" returned=");
    put_hex((DWORD)got);
    put(" module=");
    if (module == NULL || module == (HANDLE)0xCCCCCCCCu) {
        put_hex((DWORD)module);
    } else if (module == GetModuleHandleA(NULL)) {
        put("exe");
    } else if (module == GetModuleHandleA("kernel32.dll")) {
        put("kernel32");
    } else if (module == GetModuleHandleA("ddraw.dll")) {
        put("ddraw");
    } else {
        put("other");
    }
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void loaded(const char *when) {
    put("count.");
    line(when, GetModuleHandleA("ddraw.dll") != NULL);
}

void entry(void) {
    DWORD on_stack = 0;
    DWORD flags;
    HANDLE ddraw;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("modex: start\r\n");
    for (flags = 0; flags < 8u; flags++) {
        if (flags & 4u) {
            ask("own_code", flags, (const WCHAR *)(DWORD)&entry);
            ask("stack", flags, (const WCHAR *)&on_stack);
            ask("low", flags, (const WCHAR *)0x10u);
        } else {
            ask("kernel32", flags, kernel32_name);
            ask("kernel32_upper", flags, kernel32_upper);
            ask("missing", flags, mscoree_name);
            ask("empty", flags, empty_name);
        }
        ask("null", flags, NULL);
    }
    ask("kernel32", 8u, kernel32_name);

    loaded("start");
    ddraw = LoadLibraryA("ddraw.dll");
    ask("ddraw", 0u, ddraw_name);
    line("count.free1", (DWORD)FreeLibrary(ddraw));
    loaded("after_free1");
    line("count.free2", (DWORD)FreeLibrary(ddraw));
    loaded("after_free2");
    ddraw = LoadLibraryA("ddraw.dll");
    ask("ddraw", 2u, ddraw_name);
    line("count.free3", (DWORD)FreeLibrary(ddraw));
    loaded("after_free3");
    put("modex: exit\r\n");
    ExitProcess(42);
}
