/*
 * x64 のセキュリティ記述子の関数。番地で指す形の記述子は 40 バイト (32bit は 20 バイト) で、自分に続く形はどちらも 20 バイト。
 * 番地は機械ごとに違うので、比べた結果と番地を含まないバイトだけを書く。
 */
#include "out.h"

typedef unsigned short WORD16;

IMPORT BOOL WINAPI InitializeAcl(void *acl, DWORD size, DWORD revision);
IMPORT BOOL WINAPI InitializeSecurityDescriptor(void *descriptor, DWORD revision);
IMPORT BOOL WINAPI SetSecurityDescriptorOwner(void *descriptor, const void *sid, BOOL defaulted);
IMPORT BOOL WINAPI SetSecurityDescriptorGroup(void *descriptor, const void *sid, BOOL defaulted);
IMPORT BOOL WINAPI SetSecurityDescriptorDacl(void *descriptor, BOOL present, const void *acl, BOOL defaulted);
IMPORT BOOL WINAPI SetSecurityDescriptorSacl(void *descriptor, BOOL present, const void *acl, BOOL defaulted);
IMPORT BOOL WINAPI GetSecurityDescriptorOwner(const void *descriptor, void **sid, BOOL *defaulted);
IMPORT BOOL WINAPI GetSecurityDescriptorGroup(const void *descriptor, void **sid, BOOL *defaulted);
IMPORT BOOL WINAPI GetSecurityDescriptorDacl(const void *descriptor, BOOL *present, void **acl, BOOL *defaulted);
IMPORT BOOL WINAPI GetSecurityDescriptorControl(const void *descriptor, WORD16 *control, DWORD *revision);
IMPORT DWORD WINAPI GetSecurityDescriptorLength(const void *descriptor);
IMPORT BOOL WINAPI IsValidSecurityDescriptor(const void *descriptor);

/* S-1-5-18。 */
static const unsigned char SYSTEM_SID[12] = {1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0};

/* 自分に続く形 (所有者は先頭から 20 バイト目の SID)。 */
static const unsigned char RELATIVE[32] = {1, 0, 0, 0x80, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0};

static void shown(const unsigned char *at, DWORD count) {
    static const char digits[] = "0123456789abcdef";
    DWORD i;
    for (i = 0; i < count; i++) {
        char text[3];
        text[0] = digits[at[i] >> 4];
        text[1] = digits[at[i] & 15];
        text[2] = 0;
        put(text);
    }
    put("\r\n");
}

static void control(const char *name, const void *descriptor) {
    WORD16 bits = 0;
    DWORD revision = 0;
    put(name);
    put("\r\n");
    line("  control", (DWORD)GetSecurityDescriptorControl(descriptor, &bits, &revision));
    line("  bits", bits);
    line("  revision", revision);
    line("  length", GetSecurityDescriptorLength(descriptor));
    line("  valid", (DWORD)IsValidSecurityDescriptor(descriptor));
}

static void principals(const void *descriptor, const void *expected) {
    void *sid = &sid;
    BOOL defaulted = 7;
    line("  owner", (DWORD)GetSecurityDescriptorOwner(descriptor, &sid, &defaulted));
    line("  owner.same", (DWORD)(sid == expected));
    line("  owner.defaulted", (DWORD)defaulted);
    line("  group", (DWORD)GetSecurityDescriptorGroup(descriptor, &sid, &defaulted));
    line("  group.null", (DWORD)(sid == NULL));
    line("  group.same", (DWORD)(sid == expected));
    line("  group.defaulted", (DWORD)defaulted);
}

static void absolute(void) {
    static unsigned char descriptor[64], acl[64];
    void *found = NULL;
    BOOL present = 7, defaulted = 7;
    DWORD i;
    for (i = 0; i < sizeof descriptor; i++) {
        descriptor[i] = 0xEE;
    }
    SetLastError(1234u);
    line("init.revision", (DWORD)InitializeSecurityDescriptor(descriptor, 2));
    line("  error", GetLastError());
    line("init", (DWORD)InitializeSecurityDescriptor(descriptor, 1));
    shown(descriptor, 48);
    control("empty", descriptor);
    line("set.owner", (DWORD)SetSecurityDescriptorOwner(descriptor, SYSTEM_SID, TRUE));
    line("set.group", (DWORD)SetSecurityDescriptorGroup(descriptor, SYSTEM_SID, FALSE));
    principals(descriptor, SYSTEM_SID);
    control("principals", descriptor);
    line("acl", (DWORD)InitializeAcl(acl, sizeof acl, 2));
    line("set.dacl", (DWORD)SetSecurityDescriptorDacl(descriptor, TRUE, acl, FALSE));
    line("set.sacl", (DWORD)SetSecurityDescriptorSacl(descriptor, TRUE, NULL, TRUE));
    line("dacl", (DWORD)GetSecurityDescriptorDacl(descriptor, &present, &found, &defaulted));
    line("  present", (DWORD)present);
    line("  same", (DWORD)(found == acl));
    line("  defaulted", (DWORD)defaulted);
    control("lists", descriptor);
}

static void relative(void) {
    control("relative", RELATIVE);
    principals(RELATIVE, RELATIVE + 20);
    SetLastError(1234u);
    line("relative.set", (DWORD)SetSecurityDescriptorOwner((void *)RELATIVE, SYSTEM_SID, FALSE));
    line("  error", GetLastError());
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64secdesc: start\r\n");
    absolute();
    relative();
    put("x64secdesc: end\r\n");
    ExitProcess(42);
}
