/*
 * GetUserProfileDirectoryW に、読めるトークンでない物を渡した答え (権利の足りないトークン、トークンでないハンドル、無いハンドル、
 * 疑似ハンドル、借りたトークン)。入れ物の有る無しと長さの有る無しで、戻り値、最後のエラー、長さと入れ物の変化を出力する。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI DuplicateTokenEx(HANDLE token, DWORD access, void *attributes, int level, int type, HANDLE *copy);
IMPORT BOOL WINAPI ImpersonateSelf(int level);
IMPORT BOOL WINAPI RevertToSelf(void);
IMPORT BOOL WINAPI GetUserProfileDirectoryW(HANDLE token, unsigned short *into, DWORD *size);

#define MARK 1234u
#define TOKEN_IMPERSONATE 4u
#define TOKEN_DUPLICATE 2u
#define TOKEN_QUERY 8u
#define OWN_PROCESS ((HANDLE)(__INTPTR_TYPE__)-1)
#define PSEUDO(n) ((HANDLE)(__INTPTR_TYPE__)(n))

#define ROOM 64u
static volatile unsigned short directory[ROOM];
/* 利用者の名前で変わる長さは、自分のトークンで問うた長さと同じかどうかを出力する。 */
static DWORD needed;

static void once(const char *shape, HANDLE token, unsigned short *into, DWORD *size) {
    DWORD i, changed = 0;
    BOOL ok;
    for (i = 0; i < ROOM; i++) directory[i] = 0x55;
    if (size) *size = into ? ROOM : 0;
    SetLastError(MARK);
    ok = GetUserProfileDirectoryW(token, into, size);
    put(shape);
    put("\r\n");
    line(" ok", (DWORD)ok);
    line(" error", GetLastError());
    if (size && *size == needed) put(" size=needed\r\n");
    else if (size) line(" size", *size);
    for (i = 0; i < ROOM; i++)
        if (directory[i] != 0x55) changed++;
    line(" changed", changed != 0);
}

static void ask(const char *name, HANDLE token) {
    DWORD size;
    put(name);
    put("\r\n");
    once(" buffer", token, (unsigned short *)directory, &size);
    once(" measure", token, NULL, &size);
    once(" no size", token, (unsigned short *)directory, NULL);
}

void entry(void) {
    HANDLE token = NULL, narrow = NULL, borrowed = NULL, primary = NULL, event;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("usertoken: start\r\n");
    line("open", (DWORD)OpenProcessToken(OWN_PROCESS, TOKEN_QUERY | TOKEN_DUPLICATE, &token));
    line("narrow", (DWORD)OpenProcessToken(OWN_PROCESS, TOKEN_DUPLICATE, &narrow));
    line("borrowed", (DWORD)DuplicateTokenEx(token, TOKEN_QUERY, NULL, 2, 2, &borrowed));
    line("primary", (DWORD)DuplicateTokenEx(token, TOKEN_IMPERSONATE, NULL, 2, 1, &primary));
    event = CreateEventA(NULL, 1, 0, NULL);
    GetUserProfileDirectoryW(PSEUDO(-4), NULL, &needed);
    ask("null", NULL);
    ask("absent", PSEUDO(0x1234));
    ask("event", event);
    ask("process", PSEUDO(-1));
    ask("thread", PSEUDO(-2));
    ask("process token", PSEUDO(-4));
    ask("thread token", PSEUDO(-5));
    ask("effective", PSEUDO(-6));
    ask("duplicate only", narrow);
    ask("impersonate only", primary);
    ask("copy", borrowed);
    line("self", (DWORD)ImpersonateSelf(2));
    ask("impersonating thread token", PSEUDO(-5));
    ask("impersonating effective", PSEUDO(-6));
    line("revert", (DWORD)RevertToSelf());
    CloseHandle(token);
    ask("closed", token);
    put("usertoken: end\r\n");
    ExitProcess(42);
}
