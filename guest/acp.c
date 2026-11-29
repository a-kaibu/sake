/*
 * 既定の ANSI コードページの縦断シナリオ (kernel32 の GetACP と、CP_ACP・CP_THREAD_ACP の GetCPInfo・
 * IsDBCSLeadByteEx):
 *
 * - GetACP の値と、CP_ACP・CP_THREAD_ACP の CPINFO (MaxCharSize・DefaultChar・LeadByte) が GetACP の
 *   番号の CPINFO と同じこと。CP_ACP で 0x81 と 0x41 が先行バイトかどうか。
 *
 * Windows 実機 (CI、1252) と比べるときは sake を 1252 の設定で動かす。sake の既定 (932) でも動かす。
 * 各行の前に最後のエラーを 1234 にし、関数の値と最後のエラーを書く。
 */
#include "out.h"

typedef struct {
    DWORD max_char_size;
    unsigned char default_char[2];
    unsigned char lead_byte[12];
} CPINFO;

IMPORT DWORD WINAPI GetACP(void);
IMPORT BOOL WINAPI GetCPInfo(DWORD cp, CPINFO *info);
IMPORT BOOL WINAPI IsDBCSLeadByteEx(DWORD cp, unsigned char byte);

#define MARK 1234u
#define CP_ACP 0u
#define CP_THREAD_ACP 3u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void fill(CPINFO *info) {
    int i;
    info->max_char_size = 0xAAAAAAAAu;
    info->default_char[0] = 0xAA;
    info->default_char[1] = 0xAA;
    for (i = 0; i < 12; i++) {
        info->lead_byte[i] = 0xAA;
    }
}

static int same(const CPINFO *a, const CPINFO *b) {
    int i;
    if (a->max_char_size != b->max_char_size || a->default_char[0] != b->default_char[0] || a->default_char[1] != b->default_char[1]) {
        return 0;
    }
    for (i = 0; i < 12; i++) {
        if (a->lead_byte[i] != b->lead_byte[i]) {
            return 0;
        }
    }
    return 1;
}

void entry(void) {
    DWORD acp;
    CPINFO numbered;
    CPINFO named;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acp: start\r\n");
    SetLastError(MARK);
    acp = GetACP();
    result("acp", acp);
    fill(&numbered);
    GetCPInfo(acp, &numbered);
    line("acp.max", numbered.max_char_size);
    fill(&named);
    SetLastError(MARK);
    result("cpinfo.acp", (DWORD)GetCPInfo(CP_ACP, &named));
    line("cpinfo.acp.same", (DWORD)same(&named, &numbered));
    fill(&named);
    SetLastError(MARK);
    result("cpinfo.thread_acp", (DWORD)GetCPInfo(CP_THREAD_ACP, &named));
    line("cpinfo.thread_acp.same", (DWORD)same(&named, &numbered));
    SetLastError(MARK);
    result("lead.acp.81", (DWORD)IsDBCSLeadByteEx(CP_ACP, 0x81));
    SetLastError(MARK);
    result("lead.acp.41", (DWORD)IsDBCSLeadByteEx(CP_ACP, 0x41));
    put("acp: exit\r\n");
    ExitProcess(42);
}
