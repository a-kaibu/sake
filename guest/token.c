/*
 * プロセスのトークン (advapi32 の OpenProcessToken・GetTokenInformation)。体験版 c02c の Inno Setup の子 trial.tmp は、
 * 自分のプロセスのトークンを TOKEN_QUERY で開き、昇格の種類 (TokenElevationType) を 4 バイトで問うて、トークンを閉じる。
 *
 * OpenProcessToken の答え・最後のエラー (呼ぶ前に 1234)・ハンドルが 0 でないかを書く。GetTokenInformation の昇格の種類と
 * 昇格したか (TokenElevation) を、ちょうどの大きさ・小さい大きさ・大きさ 0 の NULL で問い、答え・値・書いた大きさ・
 * 最後のエラーを書く。CloseHandle の答えと、閉じたハンドルと NULL のプロセスへの答えも書く。
 */
#include "out.h"

IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI GetTokenInformation(HANDLE token, DWORD kind, void *buffer, DWORD length, DWORD *written);
IMPORT HANDLE WINAPI GetCurrentProcess(void);

#define MARK 1234u
#define FILL 0xCDCDCDCDu
#define TOKEN_QUERY 0x8u
#define ELEVATION_TYPE 18u
#define ELEVATION 20u

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void ask(const char *name, HANDLE token, DWORD kind, DWORD length, int null_buffer) {
    DWORD value = FILL;
    DWORD written = FILL;
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = GetTokenInformation(token, kind, null_buffer ? NULL : &value, length, &written);
    error = GetLastError();
    put(name);
    field("returned", (DWORD)got);
    field("value", value);
    field("written", written);
    field("error", error);
    put("\r\n");
}

void entry(void) {
    HANDLE token = (HANDLE)FILL;
    HANDLE other = (HANDLE)FILL;
    BOOL got;
    DWORD error;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("token: start\r\n");
    SetLastError(MARK);
    got = OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token);
    error = GetLastError();
    put("open");
    field("returned", (DWORD)got);
    field("error", error);
    field("nonzero", token != NULL && token != (HANDLE)FILL);
    put("\r\n");
    ask("type", token, ELEVATION_TYPE, 4, 0);
    ask("type.again", token, ELEVATION_TYPE, 4, 0);
    ask("type.short", token, ELEVATION_TYPE, 3, 0);
    ask("type.size", token, ELEVATION_TYPE, 0, 1);
    ask("type.long", token, ELEVATION_TYPE, 8, 0);
    ask("elevation", token, ELEVATION, 4, 0);
    SetLastError(MARK);
    got = CloseHandle(token);
    error = GetLastError();
    put("close");
    field("returned", (DWORD)got);
    field("error", error);
    put("\r\n");
    ask("closed", token, ELEVATION_TYPE, 4, 0);
    SetLastError(MARK);
    got = OpenProcessToken(NULL, TOKEN_QUERY, &other);
    error = GetLastError();
    put("open.null");
    field("returned", (DWORD)got);
    field("error", error);
    field("token", (DWORD)(__UINTPTR_TYPE__)other);
    put("\r\n");
    put("token: end\r\n");
    ExitProcess(42);
}
