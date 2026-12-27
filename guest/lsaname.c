/*
 * 利用者と権利の名前を引く関数 (LsaGetUserName・LsaLookupPrivilegeName・LsaNtStatusToWinError・LsaFreeMemory・
 * LookupAccountSidLocalA・W)。利用者の名前と機械の名前は環境で変わるので、他の関数の答えと同じかだけを書く。
 */
#include "out.h"

typedef struct {
    DWORD length;
    HANDLE root;
    void *name;
    DWORD attributes;
    void *security;
    void *quality;
} OBJECT_ATTRIBUTES;

typedef struct {
    unsigned short length, room;
    unsigned short *buffer;
} UNICODE;

typedef struct {
    DWORD low, high;
} LUID_VALUE;

IMPORT LONG WINAPI LsaOpenPolicy(const void *system, const OBJECT_ATTRIBUTES *attributes, DWORD access, HANDLE *policy);
IMPORT LONG WINAPI LsaClose(HANDLE policy);
IMPORT LONG WINAPI LsaGetUserName(UNICODE **user, UNICODE **domain);
IMPORT LONG WINAPI LsaLookupPrivilegeName(HANDLE policy, const LUID_VALUE *luid, UNICODE **name);
IMPORT DWORD WINAPI LsaNtStatusToWinError(LONG status);
IMPORT LONG WINAPI LsaFreeMemory(void *memory);
IMPORT BOOL WINAPI GetUserNameW(unsigned short *name, DWORD *size);
IMPORT BOOL WINAPI LookupAccountSidLocalA(const void *sid, char *name, DWORD *name_size, char *domain, DWORD *domain_size, DWORD *use);
IMPORT BOOL WINAPI LookupAccountSidLocalW(const void *sid, unsigned short *name, DWORD *name_size, unsigned short *domain, DWORD *domain_size, DWORD *use);

/* S-1-1-0 (Everyone)、S-1-5-18 (SYSTEM)、S-1-5-32-544 (Administrators)、どこにも無い S-1-5-21-1-2-3-1234。 */
static const unsigned char EVERYONE[] = {1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0};
static const unsigned char SYSTEM[] = {1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0};
static const unsigned char ADMINISTRATORS[] = {1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0};
static const unsigned char NOBODY[] = {1, 5, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 210, 4, 0, 0};

static void narrow_text(const char *name, const char *text) {
    put(name);
    put("=[");
    put(text);
    put("]\r\n");
}

static void wide_text(const char *name, const unsigned short *text, DWORD units) {
    char narrow[256];
    DWORD i;
    for (i = 0; i < units && i < 255; i++) {
        narrow[i] = (char)text[i];
    }
    narrow[i] = 0;
    narrow_text(name, narrow);
}

static void user_name(void) {
    unsigned short own[257];
    DWORD size = 257, i, same;
    UNICODE *user = NULL, *domain = NULL;
    LONG status;
    GetUserNameW(own, &size);
    SetLastError(0x1234);
    status = LsaGetUserName(&user, &domain);
    line("user status", (DWORD)status);
    line("error", GetLastError());
    line("length matches", user->length == (size - 1) * 2);
    line("room over", (DWORD)(user->room - user->length));
    same = 1;
    for (i = 0; i + 1 < size; i++) {
        if (user->buffer[i] != own[i]) {
            same = 0;
        }
    }
    line("same user", same);
    line("domain given", domain != NULL && domain->length != 0);
    line("domain room over", (DWORD)(domain->room - domain->length));
    line("free", (DWORD)LsaFreeMemory(user));
    line("free", (DWORD)LsaFreeMemory(domain));
    user = NULL;
    line("user only", (DWORD)LsaGetUserName(&user, NULL));
    line("given", user != NULL);
    line("free", (DWORD)LsaFreeMemory(user));
    line("free null", (DWORD)LsaFreeMemory(NULL));
}

static void privilege_names(void) {
    OBJECT_ATTRIBUTES attributes = {sizeof attributes, 0, 0, 0, 0, 0};
    static const DWORD ACCESS[] = {0x800, 0x1};
    HANDLE policy;
    int a;
    DWORD low;
    for (a = 0; a < 2; a++) {
        line("access", ACCESS[a]);
        line("open", (DWORD)LsaOpenPolicy(NULL, &attributes, ACCESS[a], &policy));
        for (low = 0; low <= 38; low++) {
            LUID_VALUE luid = {low, 0};
            UNICODE *name = (UNICODE *)(void *)1;
            LONG status;
            SetLastError(0x1234);
            status = LsaLookupPrivilegeName(policy, &luid, &name);
            line("luid", low);
            line("status", (DWORD)status);
            line("error", GetLastError());
            if (status == 0) {
                wide_text("name", name->buffer, name->length / 2u);
                line("room over", (DWORD)(name->room - name->length));
                LsaFreeMemory(name);
            } else {
                line("out", (DWORD)(__SIZE_TYPE__)name);
            }
        }
        {
            LUID_VALUE high = {19, 1};
            UNICODE *name = NULL;
            line("high part", (DWORD)LsaLookupPrivilegeName(policy, &high, &name));
        }
        LsaClose(policy);
    }
    {
        LUID_VALUE luid = {19, 0};
        UNICODE *name = NULL;
        line("null policy", (DWORD)LsaLookupPrivilegeName(NULL, &luid, &name));
        line("closed policy", (DWORD)LsaLookupPrivilegeName(policy, &luid, &name));
    }
}

static void statuses(void) {
    static const DWORD STATUS[] = {0x0, 0x103, 0x105, 0xC0000001, 0xC0000008, 0xC000000D, 0xC0000022, 0xC0000034, 0xC000005F, 0xC0000060, 0xC0000061, 0xC0000073, 0x80000005, 0xC0000023};
    unsigned i;
    for (i = 0; i < sizeof STATUS / sizeof *STATUS; i++) {
        SetLastError(0x1234);
        line("status", STATUS[i]);
        line("win", LsaNtStatusToWinError((LONG)STATUS[i]));
        line("error", GetLastError());
    }
}

static void local_account(const unsigned char *sid, DWORD name_room, DWORD domain_room) {
    char name[64] = "?", domain[64] = "?";
    unsigned short wide_name[64] = {'?'}, wide_domain[64] = {'?'};
    DWORD name_size = name_room, domain_size = domain_room, use = 0x55;
    BOOL got;
    line("rooms", name_room * 0x100 + domain_room);
    SetLastError(0x1234);
    got = LookupAccountSidLocalA(sid, name, &name_size, domain, &domain_size, &use);
    line("a", (DWORD)got);
    line("error", GetLastError());
    line("name size", name_size);
    line("domain size", domain_size);
    line("use", use);
    if (got) {
        narrow_text("name", name);
        narrow_text("domain", domain);
    }
    name_size = name_room;
    domain_size = domain_room;
    use = 0x55;
    SetLastError(0x1234);
    got = LookupAccountSidLocalW(sid, wide_name, &name_size, wide_domain, &domain_size, &use);
    line("w", (DWORD)got);
    line("error", GetLastError());
    line("name size", name_size);
    line("domain size", domain_size);
    line("use", use);
    if (got) {
        wide_text("name", wide_name, name_size);
        wide_text("domain", wide_domain, domain_size);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    user_name();
    privilege_names();
    statuses();
    local_account(EVERYONE, 64, 64);
    local_account(SYSTEM, 64, 64);
    local_account(ADMINISTRATORS, 64, 64);
    local_account(ADMINISTRATORS, 0, 0);
    local_account(ADMINISTRATORS, 3, 64);
    local_account(EVERYONE, 64, 0);
    local_account(NOBODY, 64, 64);
    ExitProcess(42);
}
