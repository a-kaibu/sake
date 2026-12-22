/*
 * SID と所属の確かめ (advapi32 の AllocateAndInitializeSid・CheckTokenMembership・FreeSid)。体験版 c02c の Inno Setup の子
 * trial.tmp は、組み込みの Administrators (S-1-5-32-544) と Power Users (S-1-5-32-547) の SID を作り、今のスレッドの
 * トークンがその組に入るかを問う (管理者で動いているか)。
 *
 * 権限 SECURITY_NT_AUTHORITY で、組 (BUILTIN 32 と別名の番号) の SID を作り、答え・最後のエラー (呼ぶ前に 1234)・SID の
 * バイト・SID の番地が 0 でないかを書く。CheckTokenMembership(NULL, SID, &入るか) の答え・入るか・最後のエラーと、FreeSid の
 * 答えと最後のエラーも書く。部分の数 0 と 9 の答えも書く。
 */
#include "out.h"

typedef struct {
    unsigned char value[6];
} AUTHORITY;

IMPORT BOOL WINAPI AllocateAndInitializeSid(const AUTHORITY *authority, unsigned char count, DWORD s0, DWORD s1, DWORD s2, DWORD s3, DWORD s4, DWORD s5, DWORD s6, DWORD s7, void **sid);
IMPORT BOOL WINAPI CheckTokenMembership(HANDLE token, void *sid, BOOL *member);
IMPORT void *WINAPI FreeSid(void *sid);

#define MARK 1234u

static const AUTHORITY NT = {{0, 0, 0, 0, 0, 5}};

static void group(const char *name, DWORD alias) {
    void *sid = (void *)0xCDCDCDCDu;
    BOOL got;
    BOOL member = (BOOL)0xCDCDCDCDu;
    DWORD error;
    DWORD i;
    void *freed;
    SetLastError(MARK);
    got = AllocateAndInitializeSid(&NT, 2, 32, alias, 0, 0, 0, 0, 0, 0, &sid);
    error = GetLastError();
    put(name);
    put(" allocate=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put(" sid.nonzero=");
    put_hex(sid != NULL && sid != (void *)0xCDCDCDCDu);
    put(" bytes=");
    for (i = 0; got && i < 16; i++) {
        put_hex(((unsigned char *)sid)[i]);
        put(" ");
    }
    put("\r\n");
    if (!got) {
        return;
    }
    SetLastError(MARK);
    got = CheckTokenMembership(NULL, sid, &member);
    error = GetLastError();
    put(name);
    put(" check=");
    put_hex((DWORD)got);
    put(" member=");
    put_hex((DWORD)member);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
    freed = FreeSid(sid);
    error = GetLastError();
    put(name);
    put(" free=");
    put_hex((DWORD)freed);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void count(const char *name, unsigned char parts) {
    void *sid = (void *)0xCDCDCDCDu;
    BOOL got;
    DWORD error;
    SetLastError(MARK);
    got = AllocateAndInitializeSid(&NT, parts, 32, 544, 0, 0, 0, 0, 0, 0, &sid);
    error = GetLastError();
    put(name);
    put(" allocate=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put(" sid.untouched=");
    put_hex(sid == (void *)0xCDCDCDCDu);
    put(" sid.null=");
    put_hex(sid == NULL);
    put("\r\n");
    if (got) {
        FreeSid(sid);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sidcheck: start\r\n");
    group("admins", 544);
    group("users", 545);
    group("power", 547);
    count("count0", 0);
    count("count9", 9);
    put("sidcheck: end\r\n");
    ExitProcess(42);
}
