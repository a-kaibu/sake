/*
 * ASCII でない実行ファイルの名前の縦断シナリオ。CI は guest の実行ファイルを "naïve_é.exe" (1252 で 0xEF・0xE9) の
 * 名前に写して動かす (scripts/ci/windows.sh の names)。日本語の体験版の実行ファイルの名前も同じ道で ANSI になる。
 *
 * - GetModuleFileNameA(NULL)・GetCommandLineA・GetStartupInfoA の lpTitle の、最後の \ の後のバイト (ディレクトリは
 *   Windows 実機と sake で違うので書かない。コマンド行は閉じる " の前まで)。
 */
#include "out.h"

typedef struct {
    DWORD cb;
    char *reserved;
    char *desktop;
    char *title;
    DWORD rest[13];
} Startup;

IMPORT void WINAPI GetStartupInfoA(Startup *info);

/* 最後の \ の後から、0 か " までのバイトを書く。 */
static void tail(const char *name, const char *text) {
    const char *start = text;
    const char *at;
    put(name);
    put("=");
    for (at = text; *at != 0; at++) {
        if (*at == '\\') {
            start = at + 1;
        }
    }
    for (at = start; *at != 0 && *at != '"'; at++) {
        put_hex((unsigned char)*at);
        put(" ");
    }
    put("\r\n");
}

void entry(void) {
    char path[300];
    Startup info;
    DWORD length;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("exename: start\r\n");
    length = GetModuleFileNameA(NULL, path, sizeof(path));
    put("length.positive=");
    put_hex(length > 0 && length < sizeof(path));
    put("\r\n");
    tail("module", path);
    tail("command", GetCommandLineA());
    GetStartupInfoA(&info);
    if (info.title == NULL) {
        put("title=null\r\n");
    } else {
        tail("title", info.title);
    }
    put("exename: end\r\n");
    ExitProcess(42);
}
