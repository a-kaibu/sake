/*
 * プロセスの AppUserModelID (shell32)。戻り値と最後のエラー、返る文字列を書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT long WINAPI SetCurrentProcessExplicitAppUserModelID(const WCHAR *id);
IMPORT long WINAPI GetCurrentProcessExplicitAppUserModelID(WCHAR **id);
IMPORT void WINAPI CoTaskMemFree(void *block);

#define MARK 1234u

static void put_result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put(" ");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void get(const char *name) {
    WCHAR *id = (WCHAR *)1;
    long made;
    char text[400];
    DWORD i = 0;
    SetLastError(MARK);
    made = GetCurrentProcessExplicitAppUserModelID(&id);
    put_result(name, (DWORD)made);
    if (made >= 0) {
        while (id[i] != 0 && i < 390) {
            text[i] = (char)id[i];
            i++;
        }
        text[i] = 0;
        put("  [");
        put(text);
        put("]\r\n");
        line("  length", i);
        CoTaskMemFree(id);
    } else {
        line("  null", id == 0);
        line("  kept", id == (WCHAR *)1);
    }
}

static void set(const char *name, const WCHAR *id) {
    SetLastError(MARK);
    put_result(name, (DWORD)SetCurrentProcessExplicitAppUserModelID(id));
}

void entry(void) {
    static WCHAR long_id[200];
    static const WCHAR first[] = {'S', 'a', 'k', 'e', '.', 'F', 'i', 'r', 's', 't', 0};
    static const WCHAR spaced[] = {'s', 'a', 'k', 'e', ' ', 'i', 'd', 0};
    static const WCHAR empty[] = {0};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    get("get.unset");
    set("set.null", 0);
    set("set.empty", empty);
    get("get.after_empty");
    for (i = 0; i < 199; i++) {
        long_id[i] = 'a';
    }
    long_id[128] = 0;
    set("set.128", long_id);
    long_id[128] = 'a';
    long_id[129] = 0;
    set("set.129", long_id);
    long_id[129] = 'a';
    long_id[127] = 0;
    set("set.127", long_id);
    get("get.127");
    set("set.first", first);
    get("get.first");
    set("set.spaced", spaced);
    get("get.spaced");

    set("set.clear", empty);
    get("get.cleared");
    ExitProcess(42);
}
