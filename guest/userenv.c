/*
 * GetUserProfileDirectoryW (rg.exe は USERPROFILE が無いときに呼ぶ)。フォルダーは利用者ごとに違うので、答えと長さの関係と、
 * C:\Users\ の下にあることを出力する。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI GetUserProfileDirectoryW(HANDLE token, unsigned short *into, DWORD *size);

#define MARK 1234u
#define TOKEN_QUERY 8u
#define OWN_TOKEN ((HANDLE)(__INTPTR_TYPE__)-4)
#define OWN_PROCESS ((HANDLE)(__INTPTR_TYPE__)-1)

#define ROOM 600u
static volatile unsigned short directory[ROOM];

static DWORD wide_length(const volatile unsigned short *text) {
    DWORD n = 0;
    while (text[n]) n++;
    return n;
}

static int under_users(const volatile unsigned short *text) {
    static const char prefix[] = "C:\\Users\\";
    int i;
    for (i = 0; prefix[i]; i++)
        if (text[i] != (unsigned char)prefix[i]) return 0;
    return 1;
}

static void ask(const char *name, HANDLE token, volatile unsigned short *into, DWORD *size, DWORD needed) {
    BOOL ok;
    DWORD i, changed = 0, given = size ? *size : 0;
    for (i = 0; i < ROOM; i++) directory[i] = 0x55;
    SetLastError(MARK);
    ok = GetUserProfileDirectoryW(token, (unsigned short *)into, size);
    put(name);
    put("\r\n");
    line(" ok", (DWORD)ok);
    line(" error", GetLastError());
    if (size) line(" needed", *size == needed);
    for (i = 0; i < ROOM; i++)
        if (directory[i] != 0x55) changed = i + 1;
    line(" untouched", changed == 0);
    line(" filled", changed == (given < needed ? given : needed));
    if (changed) line(" terminated", directory[changed - 1] == 0 && wide_length(directory) == changed - 1);
    if (changed > 9) line(" prefix", (DWORD)under_users(directory));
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
    size = 600;
    ask("room", OWN_TOKEN, directory, &size, needed);
    ask("no size", token, directory, NULL, needed);
    put("userenv: end\r\n");
    ExitProcess(42);
}
