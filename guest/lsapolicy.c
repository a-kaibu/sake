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

typedef struct {
    const void *sid;
    DWORD attributes;
} SID_AND;
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI CreateRestrictedToken(HANDLE token, DWORD flags, DWORD disable_count, const SID_AND *disable, DWORD delete_count, const void *deleted, DWORD restrict_count, const void *restricted, HANDLE *made);
IMPORT BOOL WINAPI ImpersonateLoggedOnUser(HANDLE token);
IMPORT BOOL WINAPI RevertToSelf(void);

static const unsigned char ADMINS[] = {1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0};

void entry(void) {
    static const DWORD ASKED[] = {0x1, 0x800, 0x801, 0x810, 0x000F0FFF};
    UNICODE right = {sizeof LOCK_MEMORY - 2, sizeof LOCK_MEMORY, LOCK_MEMORY};
    SID_AND disabled = {ADMINS, 0};
    HANDLE token = NULL, made = NULL, policy;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("token", (DWORD)OpenProcessToken(GetCurrentProcess(), 0x000F01FF, &token));
    line("restricted", (DWORD)CreateRestrictedToken(token, 0x4 | 0x1, 1, &disabled, 0, NULL, 0, NULL, &made));
    line("impersonated", (DWORD)ImpersonateLoggedOnUser(made));
    for (i = 0; i < 5; i++) {
        policy = open_policy(ASKED[i]);
        if (policy != NULL) {
            SetLastError(0x1234);
            line("add", (DWORD)LsaAddAccountRights(policy, USERS, &right, 1));
            line("error", GetLastError());
            line("close", (DWORD)LsaClose(policy));
        }
    }
    line("reverted", (DWORD)RevertToSelf());
    ExitProcess(42);
}
