/*
 * x64 の名前とハンドルで引くセキュリティ (Get/SetNamedSecurityInfoA・W、Get/SetSecurityInfo)。番地の受け取り先は 8 バイト。
 * 親のフォルダーの一覧は機械ごとに違うので、決まった一覧を継承を止めて付けてから引く。番地と利用者の SID は有る無しだけを書く。
 */
#include "out.h"

#define MARK 1234u
#define FILE_OBJECT 1u
#define OWNER 0x1u
#define GROUP 0x2u
#define DACL 0x4u
#define PROTECTED 0x80000000u
#define ALL_ACCESS 0x1F01FFu
#define OPENED (0x10000000u | 0x20000u | 0x40000u | 0x80000u)

IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *attributes, DWORD how, DWORD flags, HANDLE template_file);
IMPORT BOOL WINAPI DeleteFileA(const char *name);
IMPORT void *WINAPI LocalFree(void *memory);
IMPORT BOOL WINAPI InitializeAcl(void *acl, DWORD size, DWORD revision);
IMPORT BOOL WINAPI AddAccessAllowedAce(void *acl, DWORD revision, DWORD mask, const void *sid);
IMPORT BOOL WINAPI GetAce(const void *acl, DWORD index, void **ace);
IMPORT BOOL WINAPI GetSecurityDescriptorControl(const void *descriptor, unsigned short *control, DWORD *revision);
IMPORT DWORD WINAPI SetNamedSecurityInfoA(char *name, DWORD kind, DWORD info, const void *owner, const void *group, void *dacl, void *sacl);
IMPORT DWORD WINAPI SetNamedSecurityInfoW(unsigned short *name, DWORD kind, DWORD info, const void *owner, const void *group, void *dacl, void *sacl);
IMPORT DWORD WINAPI GetNamedSecurityInfoA(const char *name, DWORD kind, DWORD info, void **owner, void **group, void **dacl, void **sacl, void **descriptor);
IMPORT DWORD WINAPI GetNamedSecurityInfoW(const unsigned short *name, DWORD kind, DWORD info, void **owner, void **group, void **dacl, void **sacl, void **descriptor);
IMPORT DWORD WINAPI SetSecurityInfo(HANDLE handle, DWORD kind, DWORD info, const void *owner, const void *group, void *dacl, void *sacl);
IMPORT DWORD WINAPI GetSecurityInfo(HANDLE handle, DWORD kind, DWORD info, void **owner, void **group, void **dacl, void **sacl, void **descriptor);

/* S-1-1-0。 */
static const unsigned char WORLD[12] = {1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0};
static char NAME[] = "x64secnamed.tmp";
static unsigned short WIDE_NAME[] = {'x', '6', '4', 's', 'e', 'c', 'n', 'a', 'm', 'e', 'd', '.', 't', 'm', 'p', 0};

static void answered(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    line(".result", result);
    put(name);
    line(".error", error);
}

static void delivered(DWORD result, void *owner, void *group, void *dacl, void *descriptor) {
    unsigned short control = 0;
    DWORD revision = 0;
    void *ace = NULL;
    if (result != 0) {
        return;
    }
    line("  owner", (DWORD)(owner != NULL));
    line("  group", (DWORD)(group != NULL));
    line("  dacl", (DWORD)(dacl != NULL));
    line("  control.got", (DWORD)GetSecurityDescriptorControl(descriptor, &control, &revision));
    line("  control", control);
    if (dacl != NULL && GetAce(dacl, 0, &ace)) {
        line("  aces", *(const unsigned short *)((const unsigned char *)dacl + 4));
        line("  ace.flags", ((const unsigned char *)ace)[1]);
        line("  ace.mask", *(const DWORD *)((const unsigned char *)ace + 4));
    }
    line("  freed", (DWORD)(LocalFree(descriptor) == NULL));
}

void entry(void) {
    static DWORD acl[16];
    void *owner, *group, *dacl, *descriptor;
    HANDLE file;
    DWORD result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64secnamed: start\r\n");
    file = CreateFileA(NAME, OPENED, 7, NULL, 2, 0x80, NULL);
    line("file", (DWORD)(file != (HANDLE)(__INTPTR_TYPE__)-1));
    line("acl", (DWORD)InitializeAcl(acl, sizeof acl, 2));
    line("ace", (DWORD)AddAccessAllowedAce(acl, 2, ALL_ACCESS, WORLD));

    SetLastError(MARK);
    answered("set.a", SetNamedSecurityInfoA(NAME, FILE_OBJECT, DACL | PROTECTED, NULL, NULL, acl, NULL));
    owner = group = dacl = descriptor = (void *)&result;
    SetLastError(MARK);
    result = GetNamedSecurityInfoW(WIDE_NAME, FILE_OBJECT, OWNER | GROUP | DACL, &owner, &group, &dacl, NULL, &descriptor);
    answered("get.w", result);
    delivered(result, owner, group, dacl, descriptor);

    SetLastError(MARK);
    answered("set.w", SetNamedSecurityInfoW(WIDE_NAME, FILE_OBJECT, DACL | PROTECTED, NULL, NULL, acl, NULL));
    owner = group = dacl = descriptor = (void *)&result;
    SetLastError(MARK);
    result = GetNamedSecurityInfoA(NAME, FILE_OBJECT, DACL, NULL, NULL, &dacl, NULL, &descriptor);
    answered("get.a", result);
    delivered(result, NULL, NULL, dacl, descriptor);
    SetLastError(MARK);
    answered("get.a.noname", GetNamedSecurityInfoA(NULL, FILE_OBJECT, DACL, NULL, NULL, &dacl, NULL, &descriptor));

    SetLastError(MARK);
    answered("set.handle", SetSecurityInfo(file, FILE_OBJECT, DACL | PROTECTED, NULL, NULL, acl, NULL));
    owner = group = dacl = descriptor = (void *)&result;
    SetLastError(MARK);
    result = GetSecurityInfo(file, FILE_OBJECT, OWNER | DACL, &owner, NULL, &dacl, NULL, &descriptor);
    answered("get.handle", result);
    delivered(result, owner, NULL, dacl, descriptor);
    SetLastError(MARK);
    answered("get.handle.none", GetSecurityInfo(NULL, FILE_OBJECT, DACL, NULL, NULL, &dacl, NULL, &descriptor));

    CloseHandle(file);
    line("deleted", (DWORD)DeleteFileA(NAME));
    put("x64secnamed: end\r\n");
    ExitProcess(42);
}
