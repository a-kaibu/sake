/*
 * GetUserProfileDirectoryW (rg.exe は USERPROFILE が無いときに呼ぶ)。フォルダーは利用者ごとに違うので、答えと長さの関係と、
 * C:\Users\ の下にあることを出力する。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI GetUserProfileDirectoryW(HANDLE token, unsigned short *directory, DWORD *size);

#define MARK 1234u
#define TOKEN_QUERY 8u
#define OWN_TOKEN ((HANDLE)(__INTPTR_TYPE__)-4)
#define OWN_PROCESS ((HANDLE)(__INTPTR_TYPE__)-1)

static unsigned short directory[600];

static DWORD wide_length(const unsigned short *text) {
    DWORD n = 0;
    while (text[n]) n++;
    return n;
}

static int under_users(const unsigned short *text) {
    static const char prefix[] = "C:\\Users\\";
    int i;
    for (i = 0; prefix[i]; i++)
        if (text[i] != (unsigned char)prefix[i]) return 0;
    return 1;
}

static void ask(const char *name, HANDLE token, unsigned short *into, DWORD *size, DWORD needed) {
    BOOL ok;
    directory[0] = 0x55;
    SetLastError(MARK);
    ok = GetUserProfileDirectoryW(token, into, size);
    put(name);
    put("\r\n");
    line(" ok", (DWORD)ok);
    line(" error", GetLastError());
    if (size) line(" needed", *size == needed);
    line(" untouched", directory[0] == 0x55);
}

void entry(void) {
    HANDLE token = NULL;
    DWORD needed = 0, size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("userenv: start\r\n");
    line("open", (DWORD)OpenProcessToken(OWN_PROCESS, TOKEN_QUERY, &token));
    line("measure", (DWORD)GetUserProfileDirectoryW(token, NULL, &needed));
    line("measure.error", GetLastError());
    line("measure.some", needed > 10);
    size = 0;
    ask("empty", token, directory, &size, needed);
    size = needed - 1;
    ask("short", token, directory, &size, needed);
    size = 600;
    ask("null", token, NULL, &size, needed);
    size = needed;
    ask("exact", token, directory, &size, needed);
    line(" length", wide_length(directory) + 1 == needed);
    line(" users", (DWORD)under_users(directory));
    size = 600;
    ask("room", OWN_TOKEN, directory, &size, needed);
    line(" users", (DWORD)under_users(directory));
    ask("no size", token, directory, NULL, needed);
    put("userenv: end\r\n");
    ExitProcess(42);
}
