/*
 * 画面の言語の縦断シナリオ (kernel32 の GetUserDefaultUILanguage・GetSystemDefaultUILanguage)。体験版 47d8 は
 * 起動で GetUserDefaultUILanguage を呼ぶ。地域の既定 (GetUserDefaultLangID・GetSystemDefaultLangID) と並べて書く。
 *
 * 各行の前に最後のエラーを 1234 にし、答えと後の最後のエラーを書く。CI の Windows (英語) の答えは guest/uilang.golden、
 * 日本語版 Windows 実機 (932) の答えは guest/uilang.ja-golden。
 */
#include "out.h"

IMPORT unsigned short WINAPI GetUserDefaultUILanguage(void);
IMPORT unsigned short WINAPI GetSystemDefaultUILanguage(void);
IMPORT unsigned short WINAPI GetSystemDefaultLangID(void);

#define MARK 1234u

static void show(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    DWORD value;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("uilang: start\r\n");
    SetLastError(MARK);
    value = GetUserDefaultUILanguage();
    show("user_ui", value);
    SetLastError(MARK);
    value = GetSystemDefaultUILanguage();
    show("system_ui", value);
    SetLastError(MARK);
    value = GetSystemDefaultLangID();
    show("system_lang", value);
    put("uilang: exit\r\n");
    ExitProcess(42);
}
