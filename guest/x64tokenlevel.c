/*
 * x64 のトークンの整合性の水準 (advapi32 の GetTokenInformation の TokenIntegrityLevel)。
 * TOKEN_MANDATORY_LABEL は番地が 8 バイトで SID が 16 バイト目から、全体は 28 バイト (32bit は 8 バイト目から 20 バイト)。
 *
 * 大きさ (0 の NULL・4・20・27・28・64) ごとの答え・書いた大きさ・最後のエラー (呼ぶ前に 1234) と、書いた語 (SID の番地は置き場の
 * 先頭からの距離) を書く。
 */
#include "out.h"

IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI GetTokenInformation(HANDLE token, DWORD kind, void *buffer, DWORD length, DWORD *written);
IMPORT HANDLE WINAPI GetCurrentProcess(void);

#define MARK 1234u
#define FILL 0xCDCDCDCDu
#define TOKEN_QUERY 0x8u
#define INTEGRITY 25u
#define WORDS 16u

static DWORD room[WORDS];

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void ask(const char *name, HANDLE token, DWORD length, int null_buffer) {
    DWORD written = FILL;
    DWORD error, at;
    BOOL got;
    for (at = 0; at < WORDS; at++) {
        room[at] = FILL;
    }
    SetLastError(MARK);
    got = GetTokenInformation(token, INTEGRITY, null_buffer ? NULL : room, length, &written);
    error = GetLastError();
    put(name);
    field("returned", (DWORD)got);
    field("written", written);
    field("error", error);
    put(" words");
    for (at = 0; at < 8; at++) {
        put(" ");
        put_hex(at == 0 && room[0] != FILL ? (DWORD)(*(unsigned char **)room - (unsigned char *)room) : at == 1 || at == 3 ? (DWORD)(room[at] == FILL) : room[at]);
    }
    put("\r\n");
}

void entry(void) {
    HANDLE token = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64tokenlevel: start\r\n");
    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token);
    ask("size", token, 0, 1);
    ask("four", token, 4, 0);
    ask("narrow", token, 20, 0);
    ask("short", token, 27, 0);
    ask("exact", token, 28, 0);
    ask("long", token, 64, 0);
    CloseHandle(token);
    ask("closed", token, 64, 0);
    put("x64tokenlevel: end\r\n");
    ExitProcess(42);
}
