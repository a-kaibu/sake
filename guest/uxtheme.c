/*
 * uxtheme.dll のテーマの有無を問う関数 (IsAppThemed・IsThemeActive・GetThemeAppProperties)。体験版 c02c の Inno Setup の子
 * trial.tmp (Delphi の Themes の TThemeServices) は LoadLibraryA("uxtheme.dll") の後、GetProcAddress で関数を引き、
 * IsAppThemed と IsThemeActive でテーマを使うかを決める。trial.tmp は Common-Controls 6 の manifest を持つので、同じ問いを
 * manifest の無いもの (このゲスト) と Common-Controls 6 の manifest のあるもの (guest/uxthemev6.c) で比べる。
 *
 * 読み込む前に uxtheme が既に在るか、読み込みの答えと最後のエラー、三つの関数の答えと最後のエラー (呼ぶ前に 1234 にする) を
 * 2 回ずつ書く。
 */
#include "out.h"

#ifndef GUEST_NAME
#define GUEST_NAME "uxtheme"
#endif

typedef BOOL(WINAPI *Themed)(void);
typedef DWORD(WINAPI *Properties)(void);

IMPORT HANDLE WINAPI LoadLibraryA(const char *name);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);

#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void ask(HANDLE module, const char *name) {
    Properties call = (Properties)GetProcAddress(module, name);
    DWORD answer;
    put(name);
    put_value(" found", call != NULL);
    if (call != NULL) {
        SetLastError(MARK);
        answer = call();
        put_value(" answer", answer);
        put_value(" error", GetLastError());
    }
    put("\r\n");
}

void entry(void) {
    HANDLE module;
    int round;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(GUEST_NAME ": start\r\n");
    put_value("before", GetModuleHandleA("uxtheme.dll") != NULL);
    put("\r\n");
    SetLastError(MARK);
    module = LoadLibraryA("uxtheme.dll");
    put_value("load", module != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    if (module != NULL) {
        for (round = 0; round < 2; round++) {
            ask(module, "IsAppThemed");
            ask(module, "IsThemeActive");
            ask(module, "GetThemeAppProperties");
        }
    }
    put(GUEST_NAME ": end\r\n");
    ExitProcess(42);
}
