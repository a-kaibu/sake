/*
 * LSA のポリシーを開く関数 (LsaOpenPolicy・LsaClose・LsaAddAccountRights、7-Zip File Manager)。誰でも開ける権利で開いて閉じ、
 * その権利しか無いハンドルと NULL のハンドルでの呼び出しの NTSTATUS を書く。方針は書き換えない。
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
    const unsigned short *buffer;
} UNICODE;

IMPORT LONG WINAPI LsaOpenPolicy(const void *system, const OBJECT_ATTRIBUTES *attributes, DWORD access, HANDLE *policy);
IMPORT LONG WINAPI LsaClose(HANDLE policy);
IMPORT LONG WINAPI LsaAddAccountRights(HANDLE policy, const void *sid, const UNICODE *rights, DWORD count);

/* S-1-5-32-545 (Users)。 */
static const unsigned char USERS[] = {1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 33, 2, 0, 0};
static const unsigned short LOCK_MEMORY[] = {'S', 'e', 'L', 'o', 'c', 'k', 'M', 'e', 'm', 'o', 'r', 'y', 'P', 'r', 'i', 'v', 'i', 'l', 'e', 'g', 'e', 0};

static HANDLE open_policy(DWORD access) {
    OBJECT_ATTRIBUTES attributes = {sizeof attributes, 0, 0, 0, 0, 0};
    HANDLE policy = (HANDLE)0x55555555;
    LONG status;
    line("access", access);
    SetLastError(0x1234);
    status = LsaOpenPolicy(NULL, &attributes, access, &policy);
    line("error", GetLastError());
    line("status", (DWORD)status);
    line("handle", policy != NULL);
    return policy;
}

void entry(void) {
    static const DWORD PUBLIC[] = {0x1, 0x800, 0x801};
    UNICODE right = {sizeof LOCK_MEMORY - 2, sizeof LOCK_MEMORY, LOCK_MEMORY};
    HANDLE first, second;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 3; i++) {
        first = open_policy(PUBLIC[i]);
        second = open_policy(PUBLIC[i]);
        line("distinct", first != second);
        line("add", (DWORD)LsaAddAccountRights(first, USERS, &right, 1));
        SetLastError(0x1234);
        line("close", (DWORD)LsaClose(first));
        line("error", GetLastError());
        line("close", (DWORD)LsaClose(second));
    }
    line("add null", (DWORD)LsaAddAccountRights(NULL, USERS, &right, 1));
    line("close null", (DWORD)LsaClose(NULL));
#define ELEVATED_RECORD
#ifdef ELEVATED_RECORD
    open_policy(0x810);
    open_policy(0x000F0FFF);
#endif
    ExitProcess(42);
}
