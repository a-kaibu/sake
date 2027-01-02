/*
 * 記述子を丸ごと受け渡す GetFileSecurity・SetFileSecurity (advapi32)。
 *
 * 断る順、足りない入れ物、置いた DACL が子に伝わるか、親から受け継ぐ項目を足すかを書く。
 */
#include "secdesc.h"

IMPORT BOOL WINAPI GetFileSecurityA(const char *name, DWORD info, void *sd, DWORD size, DWORD *needed);
IMPORT BOOL WINAPI GetFileSecurityW(const unsigned short *name, DWORD info, void *sd, DWORD size, DWORD *needed);
IMPORT BOOL WINAPI SetFileSecurityA(const char *name, DWORD info, void *sd);
IMPORT BOOL WINAPI SetFileSecurityW(const unsigned short *name, DWORD info, void *sd);
IMPORT DWORD WINAPI SetNamedSecurityInfoA(char *name, DWORD type, DWORD info, const void *owner, const void *group, void *dacl, void *sacl);
IMPORT BOOL WINAPI InitializeSecurityDescriptor(void *sd, DWORD revision);
IMPORT BOOL WINAPI SetSecurityDescriptorDacl(void *sd, BOOL present, void *dacl, BOOL defaulted);
IMPORT BOOL WINAPI SetSecurityDescriptorOwner(void *sd, const void *owner, BOOL defaulted);
IMPORT BOOL WINAPI SetSecurityDescriptorControl(void *sd, unsigned short of, unsigned short bits);

static DWORD sd_storage[8];
static unsigned char got[1024];
static DWORD needed;
static const unsigned short WIDE[] = {'f', 's', 'e', 'c', '.', 'd', 0};

static void result(const char *label, BOOL done) {
    DWORD error = GetLastError();
    put(label);
    field("done", (DWORD)done);
    field("error", error);
    put("\r\n");
    SetLastError(MARK);
}

static void query(const char *label, const char *name, DWORD info, DWORD size) {
    needed = 0xCDCDCDCDu;
    SetLastError(MARK);
    {
        BOOL done = GetFileSecurityA(name, info, size ? got : 0, size, &needed);
        DWORD error = GetLastError();
        put(label);
        field("done", (DWORD)done);
        field("error", error);
        field("needed", needed);
        put("\r\n");
    }
}

/* 自己相対の記述子の中身を書く。 */
static void show(const char *label, const char *name) {
    const DWORD *words = (const DWORD *)got;
    put(label);
    SetLastError(MARK);
    needed = 0;
    if (!GetFileSecurityA(name, OWNER | GROUP | DACL, got, sizeof(got), &needed)) {
        field("failed", GetLastError());
        put("\r\n");
        return;
    }
    field("error", GetLastError());
    field("control", got[2] | (got[3] << 8));
    field("needed", needed);
    field("owner.at", words[1]);
    field("group.at", words[2]);
    field("dacl.at", words[4]);
    put(" owner=");
    who((const Sid *)(got + words[1]));
    put(" group=");
    who((const Sid *)(got + words[2]));
    if (words[4])
        dacl_of(got + words[4]);
    else
        put(" dacl=null\r\n");
}

static void touch(const char *name) {
    CloseHandle(CreateFileA(name, 0x40000000u, 0, 0, 1, 0x80u, 0));
}

/* `list` の DACL を持つ記述子を作り、制御の語 `bits` を立てて置く。 */
static void place(const char *label, const char *name, DWORD info, const void *acl, unsigned short bits) {
    InitializeSecurityDescriptor(sd_storage, 1);
    SetSecurityDescriptorDacl(sd_storage, 1, (void *)acl, 0);
    if (bits)
        SetSecurityDescriptorControl(sd_storage, bits, bits);
    SetLastError(MARK);
    result(label, SetFileSecurityA(name, info, sd_storage));
}

static void tree(const char *when) {
    put(when);
    put("\r\n");
    show("d", "fsec.d");
    show("f", "fsec.d\\f");
    show("sub", "fsec.d\\sub");
    dump("named.f", "fsec.d\\f");
}

static void arguments(void) {
    query("get.name.null", 0, DACL, 0);
    query("get.name.empty", "", DACL, 0);
    query("get.missing", "fsec.none", DACL, 0);
    query("get.size.zero", "fsec.d", DACL, 0);
    query("get.size.short", "fsec.d", DACL, 8);
    query("get.info.none", "fsec.d", 0, sizeof(got));
    query("get.info.sacl", "fsec.d", SACL, sizeof(got));
    query("get.info.label", "fsec.d", LABEL, sizeof(got));
    SetLastError(MARK);
    result("get.wide", GetFileSecurityW(WIDE, DACL, got, sizeof(got), &needed));
    result("set.name.null", SetFileSecurityA(0, DACL, sd_storage));
    InitializeSecurityDescriptor(sd_storage, 1);
    SetLastError(MARK);
    result("set.name.empty", SetFileSecurityA("", DACL, sd_storage));
    result("set.missing", SetFileSecurityA("fsec.none", DACL, sd_storage));
    result("set.info.none", SetFileSecurityA("fsec.d", 0, sd_storage));
    result("set.no.dacl", SetFileSecurityA("fsec.d", DACL, sd_storage));
    show("d", "fsec.d");
    result("set.no.owner", SetFileSecurityA("fsec.d", OWNER, sd_storage));
    *(unsigned char *)sd_storage = 9;
    result("set.revision", SetFileSecurityA("fsec.d", DACL, sd_storage));
    result("set.wide", (InitializeSecurityDescriptor(sd_storage, 1), SetLastError(MARK), SetFileSecurityW(WIDE, 0, sd_storage)));
}

static void propagation(void) {
    empty();
    allow(OI | CI, 0x001F01FFu, EVERYONE);
    allow(OI | CI, 0x001F01FFu, user);
    place("set.parent", "fsec.d", DACL, list, 0);
    tree("parent");
    empty();
    allow(0, 0x001F01FFu, EVERYONE);
    allow(INHERITED, 0x00000001u, STRANGER);
    place("set.child", "fsec.d\\f", DACL, list, 0);
    tree("child plain");
    place("set.child.protected", "fsec.d\\f", DACL, list, 0x1000);
    tree("child protected");
    empty();
    allow(0, 0x001F01FFu, EVERYONE);
    place("set.child.auto", "fsec.d\\f", DACL, list, 0x500);
    tree("child auto");
    empty();
    allow(OI | CI, 0x00000002u, STRANGER);
    allow(OI | CI, 0x001F01FFu, EVERYONE);
    SetLastError(MARK);
    {
        DWORD code = SetNamedSecurityInfoA("fsec.d", FILE_OBJECT, DACL, 0, 0, list, 0);
        line("named.parent", code);
    }
    tree("named after");
}

static void generic(void) {
    empty();
    allow(OI | CI, 0x10000000u, CREATOR_OWNER);
    allow(0, 0x80000000u, EVERYONE);
    place("set.generic", "fsec.d\\sub", DACL, list, 0);
    show("sub", "fsec.d\\sub");
    empty();
    place("set.empty", "fsec.d\\f", DACL, list, 0);
    show("f", "fsec.d\\f");
    place("set.null", "fsec.d\\f", DACL, 0, 0);
    show("f", "fsec.d\\f");
    InitializeSecurityDescriptor(sd_storage, 1);
    SetSecurityDescriptorOwner(sd_storage, STRANGER, 0);
    SetLastError(MARK);
    result("set.owner.stranger", SetFileSecurityA("fsec.d\\f", OWNER, sd_storage));
    SetSecurityDescriptorOwner(sd_storage, user, 0);
    SetLastError(MARK);
    result("set.owner.user", SetFileSecurityA("fsec.d\\f", OWNER, sd_storage));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("getsec: start\r\n");
    find_user();
    CreateDirectoryA("fsec.d", 0);
    empty();
    allow(OI | CI, 0x001F01FFu, user);
    SetNamedSecurityInfoA("fsec.d", FILE_OBJECT, DACL | PROTECTED, 0, 0, list, 0);
    touch("fsec.d\\f");
    CreateDirectoryA("fsec.d\\sub", 0);
    arguments();
    propagation();
    generic();
    ExitProcess(42);
}
