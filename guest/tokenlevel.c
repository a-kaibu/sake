/*
 * プロセスのトークンの整合性の水準 (advapi32 の GetTokenInformation の TokenIntegrityLevel と GetSidSubAuthority)。
 * Unity 5.6 (体験版 35b2) は起動の時に、大きさ 0 で要る大きさを問い、取った置き場へ TOKEN_MANDATORY_LABEL を読み、その SID の
 * 初めの部分 (水準) を GetSidSubAuthority で読む。
 *
 * 大きさ (0 の NULL・4・19・20・21・64) ごとの答え・書いた大きさ・最後のエラー (呼ぶ前に 1234) と、書いた語 (SID の番地は置き場の
 * 先頭からの距離) を書く。GetSidSubAuthority は番号 0・1・7・255・256 の返す番地 (SID からの距離) と最後のエラーを書く。
 */
#include "out.h"

IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI GetTokenInformation(HANDLE token, DWORD kind, void *buffer, DWORD length, DWORD *written);
IMPORT DWORD *WINAPI GetSidSubAuthority(void *sid, DWORD part);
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
    for (at = 0; at < 6; at++) {
        put(" ");
        put_hex(at == 0 && room[0] != FILL ? room[0] - (DWORD)room : room[at]);
    }
    put("\r\n");
}

static void part(const char *name, void *sid, DWORD index) {
    DWORD *at;
    DWORD error;
    SetLastError(MARK);
    at = GetSidSubAuthority(sid, index);
    error = GetLastError();
    put(name);
    field("offset", (DWORD)at - (DWORD)sid);
    field("error", error);
    put("\r\n");
}

void entry(void) {
    HANDLE token = NULL;
    void *sid;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tokenlevel: start\r\n");
    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token);
    ask("size", token, 0, 1);
    ask("four", token, 4, 0);
    ask("short", token, 19, 0);
    ask("exact", token, 20, 0);
    ask("more", token, 21, 0);
    ask("long", token, 64, 0);
    sid = (void *)room[0];
    part("part0", sid, 0);
    part("part1", sid, 1);
    part("part7", sid, 7);
    part("part255", sid, 255);
    part("part256", sid, 256);
    CloseHandle(token);
    ask("closed", token, 64, 0);
    put("tokenlevel: end\r\n");
    ExitProcess(42);
}
