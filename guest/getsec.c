/*
 * 記述子を丸ごと受け渡す GetFileSecurity・SetFileSecurity (advapi32)。
 *
 * 断る順、足りない入れ物、置いた DACL が子に伝わるか、親から受け継ぐ項目を足すかを書く。
 */
#include "secdesc.h"

/* 二つの幅の版が同じ場所で続けて走るので、幅ごとに別のフォルダーを使う。 */
#ifdef _WIN64
#define D "gsec8.d"
#else
#define D "gsec4.d"
#endif

IMPORT BOOL WINAPI GetFileSecurityA(const char *name, DWORD info, void *sd, DWORD size, DWORD *needed);
IMPORT BOOL WINAPI GetFileSecurityW(const unsigned short *name, DWORD info, void *sd, DWORD size, DWORD *needed);
IMPORT BOOL WINAPI SetFileSecurityA(const char *name, DWORD info, void *sd);
IMPORT BOOL WINAPI SetFileSecurityW(const unsigned short *name, DWORD info, void *sd);
IMPORT DWORD WINAPI SetNamedSecurityInfoA(char *name, DWORD type, DWORD info, const void *owner, const void *group, void *dacl, void *sacl);
IMPORT BOOL WINAPI InitializeSecurityDescriptor(void *sd, DWORD revision);
IMPORT BOOL WINAPI SetSecurityDescriptorDacl(void *sd, BOOL present, void *dacl, BOOL defaulted);
IMPORT BOOL WINAPI SetSecurityDescriptorOwner(void *sd, const void *owner, BOOL defaulted);
IMPORT BOOL WINAPI OpenProcessToken(void *process, DWORD access, void **token);
IMPORT BOOL WINAPI CreateRestrictedToken(void *token, DWORD flags, DWORD nd, void *d, DWORD np, void *p, DWORD nr, void *r, void **made);
IMPORT BOOL WINAPI ImpersonateLoggedOnUser(void *token);
IMPORT BOOL WINAPI RevertToSelf(void);
IMPORT void *WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI SetSecurityDescriptorControl(void *sd, unsigned short of, unsigned short bits);

static DWORD sd_storage[8];
static unsigned char got[1024];
static DWORD needed;
static const unsigned short WIDE[] = {'g', 's', 'e', 'c', sizeof(void *) == 8 ? '8' : '4', '.', 'd', 0};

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

static void labelled(const char *label, DWORD info) {
    const DWORD *words = (const DWORD *)got;
    DWORD i;
    needed = 0;
    GetFileSecurityA(D, info, got, sizeof(got), &needed);
    put(label);
    for (i = 0; i < 5; i++) {
        put(" ");
        put_hex(words[i]);
    }
    field("needed", needed);
    put("\r\n");
}

static void tree(const char *when) {
    put(when);
    put("\r\n");
    show("d", D);
    show("f", D "\\f");
    show("sub", D "\\sub");
    dump("named.f", D "\\f");
}

static void arguments(void) {
    query("get.name.null", 0, DACL, 0);
    query("get.name.empty", "", DACL, 0);
    query("get.missing", "gsec.none", DACL, 0);
    query("get.size.zero", D, DACL, 0);
    query("get.size.short", D, DACL, 8);
    query("get.info.none", D, 0, sizeof(got));
    query("get.info.sacl", D, SACL, sizeof(got));
    query("get.info.label", D, LABEL, sizeof(got));
    SetLastError(MARK);
    result("get.wide", GetFileSecurityW(WIDE, DACL, got, sizeof(got), &needed));
    result("set.name.null", SetFileSecurityA(0, DACL, sd_storage));
    InitializeSecurityDescriptor(sd_storage, 1);
    SetLastError(MARK);
    result("set.name.empty", SetFileSecurityA("", DACL, sd_storage));
    result("set.missing", SetFileSecurityA("gsec.none", DACL, sd_storage));
    result("set.info.none", SetFileSecurityA(D, 0, sd_storage));
    result("set.no.dacl", SetFileSecurityA(D, DACL, sd_storage));
    show("d", D);
    result("set.no.owner", SetFileSecurityA(D, OWNER, sd_storage));
    result("set.no.group", SetFileSecurityA(D, GROUP, sd_storage));
    result("set.missing.info.none", SetFileSecurityA("gsec.none", 0, sd_storage));
    result("set.missing.sacl", SetFileSecurityA("gsec.none", SACL, sd_storage));
    *(unsigned char *)sd_storage = 9;
    result("set.revision", SetFileSecurityA(D, DACL, sd_storage));
    result("set.wide", (InitializeSecurityDescriptor(sd_storage, 1), SetLastError(MARK), SetFileSecurityW(WIDE, 0, sd_storage)));
}

static void propagation(void) {
    empty();
    allow(OI | CI, 0x001F01FFu, EVERYONE);
    allow(OI | CI, 0x001F01FFu, user);
    place("set.parent", D, DACL, list, 0x1000);
    tree("parent");
    touch(D "\\new");
    CreateDirectoryA(D "\\newdir", 0);
    show("new", D "\\new");
    show("newdir", D "\\newdir");
    empty();
    allow(0, 0x001F01FFu, EVERYONE);
    allow(INHERITED, 0x00000001u, STRANGER);
    place("set.child", D "\\f", DACL, list, 0);
    tree("child plain");
    place("set.child.protected", D "\\f", DACL, list, 0x1000);
    tree("child protected");
    empty();
    allow(0, 0x001F01FFu, EVERYONE);
    place("set.child.auto", D "\\f", DACL, list, 0x500);
    tree("child auto");
    place("set.child.inherited.only", D "\\f", DACL, list, 0x400);
    show("f", D "\\f");
    place("set.child.req.only", D "\\f", DACL, list, 0x100);
    show("f", D "\\f");
    place("set.child.info.protected", D "\\f", DACL | PROTECTED, list, 0);
    show("f", D "\\f");
    place("set.child.info.unprotected", D "\\f", DACL | UNPROTECTED, list, 0x1000);
    show("f", D "\\f");
    SetLastError(MARK);
    result("get.to.set", GetFileSecurityA(D, DACL, got, sizeof(got), &needed));
    result("set.relative", SetFileSecurityA(D "\\f", DACL, got));
    show("f", D "\\f");
    labelled("get.label.words", LABEL);
    labelled("get.owner.words", OWNER);
    labelled("get.group.words", GROUP);
    labelled("get.dacl.words", DACL);
    empty();
    ((unsigned char *)list)[0] = 9;
    place("set.acl.revision", D "\\f", DACL, list, 0);
    InitializeSecurityDescriptor(sd_storage, 1);
    SetLastError(MARK);
    result("set.sacl", SetFileSecurityA(D "\\f", SACL, sd_storage));
    empty();
    allow(0, 0x001F01FFu, EVERYONE);
    allow(INHERITED, 0x00000001u, STRANGER);
    place("set.child.plain.again", D "\\f", DACL, list, 0);
    empty();
    allow(OI | CI, 0x00000002u, STRANGER);
    allow(OI | CI, 0x001F01FFu, EVERYONE);
    SetLastError(MARK);
    {
        DWORD code = SetNamedSecurityInfoA(D, FILE_OBJECT, DACL, 0, 0, list, 0);
        line("named.parent", code);
    }
    tree("named after");
    show("new", D "\\new");
    show("newdir", D "\\newdir");
}

static void generic(void) {
    empty();
    allow(OI | CI, 0x10000000u, CREATOR_OWNER);
    allow(0, 0x80000000u, EVERYONE);
    place("set.generic", D "\\sub", DACL, list, 0);
    show("sub", D "\\sub");
    empty();
    place("set.empty", D "\\f", DACL, list, 0);
    show("f", D "\\f");
    place("set.null", D "\\f", DACL, 0, 0);
    show("f", D "\\f");
    InitializeSecurityDescriptor(sd_storage, 1);
    SetSecurityDescriptorOwner(sd_storage, STRANGER, 0);
    SetLastError(MARK);
    result("set.owner.stranger", SetFileSecurityA(D "\\f", OWNER, sd_storage));
    show("f", D "\\f");
    SetSecurityDescriptorOwner(sd_storage, user, 0);
    SetLastError(MARK);
    result("set.owner.user", SetFileSecurityA(D "\\f", OWNER, sd_storage));
    {
        HANDLE token = 0, limited = 0;
        OpenProcessToken(GetCurrentProcess(), 0xF01FFu, &token);
        CreateRestrictedToken(token, 4, 0, 0, 0, 0, 0, 0, &limited);
        ImpersonateLoggedOnUser(limited);
        SetSecurityDescriptorOwner(sd_storage, STRANGER, 0);
        SetLastError(MARK);
        result("limited.owner.stranger", SetFileSecurityA(D "\\f", OWNER, sd_storage));
        SetSecurityDescriptorOwner(sd_storage, ADMINS, 0);
        SetLastError(MARK);
        result("limited.owner.admins", SetFileSecurityA(D "\\f", OWNER, sd_storage));
        RevertToSelf();
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("getsec: start\r\n");
    find_user();
    CreateDirectoryA(D, 0);
    empty();
    allow(OI | CI, 0x001F01FFu, user);
    SetNamedSecurityInfoA(D, FILE_OBJECT, DACL | PROTECTED, 0, 0, list, 0);
    touch(D "\\f");
    CreateDirectoryA(D "\\sub", 0);
    arguments();
    propagation();
    generic();
    ExitProcess(42);
}
