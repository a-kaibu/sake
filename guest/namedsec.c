/*
 * 名前で引くセキュリティ (advapi32 の GetNamedSecurityInfo・SetNamedSecurityInfo)。
 *
 * 断る順と出力への触れ方、親の DACL の継承、親を変えたときの子への伝わり方、守った DACL、所有者と組の付け替え、
 * DACL が開くのを断ることを書く。作った時の DACL は置き場で違うので、守った DACL を持つフォルダーの下だけを書く。
 */
#include "secdesc.h"

IMPORT DWORD WINAPI GetNamedSecurityInfoW(const unsigned short *name, DWORD type, DWORD info, void **owner, void **group, void **dacl, void **sacl, void **sd);
IMPORT DWORD WINAPI SetNamedSecurityInfoA(char *name, DWORD type, DWORD info, const void *owner, const void *group, void *dacl, void *sacl);

static void deny(DWORD flags, DWORD mask, const Sid *sid) {
    AddAccessDeniedAceEx(list, 2, flags, mask, sid);
}

static void set(const char *label, char *name, DWORD info, const void *owner, const void *group, void *dacl) {
    DWORD got;
    SetLastError(MARK);
    got = SetNamedSecurityInfoA(name, FILE_OBJECT, info, owner, group, dacl, 0);
    {
        DWORD error = GetLastError();
        put(label);
        field("got", got);
        field("error", error);
        put("\r\n");
    }
}

static void touch(const char *name) {
    CloseHandle(CreateFileA(name, 0x40000000u, 0, 0, 1, 0x80u, 0));
}

static void get(const char *label, const char *name, DWORD type, DWORD info) {
    void *owner = FILL, *group = FILL, *dacl = FILL, *sacl = FILL, *sd = FILL;
    DWORD got, error;
    SetLastError(MARK);
    got = GetNamedSecurityInfoA(name, type, info, &owner, &group, &dacl, &sacl, &sd);
    error = GetLastError();
    put(label);
    field("got", got);
    field("error", error);
    field("owner", owner == FILL ? 2u : owner != 0);
    field("group", group == FILL ? 2u : group != 0);
    field("dacl", dacl == FILL ? 2u : dacl != 0);
    field("sacl", sacl == FILL ? 2u : sacl != 0);
    field("sd", sd == FILL ? 2u : sd != 0);
    if (got == 0 && sd != FILL && sd != 0) {
        const unsigned char *bytes = sd;
        field("control", bytes[2] | (bytes[3] << 8));
        field("owner.at", *(const DWORD *)(bytes + 4));
        field("group.at", *(const DWORD *)(bytes + 8));
        field("sacl.at", *(const DWORD *)(bytes + 12));
        field("dacl.at", *(const DWORD *)(bytes + 16));
        LocalFree(sd);
    }
    put("\r\n");
}

static const unsigned short WIDE[] = {'n', 's', 'e', 'c', '.', 'f', 0};

static void arguments(void) {
    void *sd = 0;
    DWORD got;
    get("get.name.null", 0, FILE_OBJECT, DACL);
    get("get.name.empty", "", FILE_OBJECT, DACL);
    get("get.missing", "nsec.none", FILE_OBJECT, DACL);
    get("get.missing.path", "nsec.none\\f", FILE_OBJECT, DACL);
    get("get.wild", "nsec.?", FILE_OBJECT, DACL);
    get("get.type.unknown", "nsec.f", 0, DACL);
    get("get.type.high", "nsec.f", 99, DACL);
    get("get.info.none", "nsec.f", FILE_OBJECT, 0);
    get("get.info.owner", "nsec.f", FILE_OBJECT, OWNER);
    get("get.info.group", "nsec.f", FILE_OBJECT, GROUP);
    get("get.info.sacl", "nsec.f", FILE_OBJECT, SACL);
    get("get.info.label", "nsec.f", FILE_OBJECT, LABEL);
    SetLastError(MARK);
    got = GetNamedSecurityInfoA("nsec.f", FILE_OBJECT, DACL, 0, 0, 0, 0, 0);
    line("get.nowhere", got);
    got = GetNamedSecurityInfoA("nsec.f", FILE_OBJECT, DACL, 0, 0, 0, 0, &sd);
    line("get.sd.only", got);
    if (got == 0)
        LocalFree(sd);
    got = GetNamedSecurityInfoW(WIDE, FILE_OBJECT, DACL, 0, 0, 0, 0, &sd);
    line("get.wide", got);
    if (got == 0)
        LocalFree(sd);

    set("set.name.null", 0, DACL, 0, 0, 0);
    set("set.name.empty", "", DACL, 0, 0, 0);
    set("set.missing", "nsec.none", DACL, 0, 0, 0);
    set("set.info.none", "nsec.f", 0, 0, 0, 0);
    set("set.info.none.missing", "nsec.none", 0, 0, 0, 0);
    set("set.owner.null", "nsec.f", OWNER, 0, 0, 0);
    set("set.group.null", "nsec.f", GROUP, 0, 0, 0);
    empty();
    ((unsigned char *)list)[0] = 9;
    set("set.dacl.revision", "nsec.f", DACL, 0, 0, list);
    empty();
    set("set.both.protect", "nsec.d\\f", DACL | PROTECTED | UNPROTECTED, 0, 0, list);
    dump("both", "nsec.d\\f");
}

/* 継承する側のフォルダーに置く DACL。 */
static void parents(void) {
    empty();
    allow(0, 0x001F01FFu, user);
    allow(OI | CI, 0x001F01FFu, ADMINS);
    allow(OI, 0x00120089u, EVERYONE);
    allow(CI, 0x00120116u, USERS);
    allow(OI | CI | IO, 0x10000000u, CREATOR_OWNER);
    allow(OI | CI, 0x80000000u, AUTHENTICATED);
    allow(OI | NP, 0x40000000u, SYSTEM_SID);
    allow(CI | NP, 0x20000000u, SYSTEM_SID);
    allow(OI | CI | IO, 0x00000001u, CREATOR_GROUP);
    allow(OI | CI, 0x00000002u, OWNER_RIGHTS);
    allow(CI | IO, 0x10000000u, USERS);
    deny(OI | CI, 0x00000040u, STRANGER);
}

static void tree(const char *when) {
    put(when);
    put("\r\n");
    dump("d", "nsec.d");
    dump("f", "nsec.d\\f");
    dump("sub", "nsec.d\\sub");
    dump("g", "nsec.d\\sub\\g");
    dump("deep", "nsec.d\\sub\\deep");
}

static void inheritance(void) {
    parents();
    set("protect", "nsec.d", DACL | PROTECTED, 0, 0, list);
    CreateDirectoryA("nsec.d\\sub", 0);
    touch("nsec.d\\f");
    touch("nsec.d\\sub\\g");
    CreateDirectoryA("nsec.d\\sub\\deep", 0);
    tree("created");

    empty();
    allow(0, 0x00000001u, STRANGER);
    set("f.explicit", "nsec.d\\f", DACL, 0, 0, list);
    dump("f", "nsec.d\\f");
    empty();
    allow(OI | CI, 0x00000004u, STRANGER);
    set("sub.explicit", "nsec.d\\sub", DACL, 0, 0, list);
    tree("explicit");

    empty();
    allow(OI | CI, 0x001F01FFu, EVERYONE);
    set("parent.again", "nsec.d", DACL, 0, 0, list);
    tree("parent changed");

    empty();
    allow(0, 0x001F01FFu, EVERYONE);
    allow(INHERITED, 0x00000008u, STRANGER);
    set("f.protect", "nsec.d\\f", DACL | PROTECTED, 0, 0, list);
    dump("f", "nsec.d\\f");
    empty();
    allow(0, 0x001F01FFu, EVERYONE);
    set("f.keep", "nsec.d\\f", DACL, 0, 0, list);
    dump("f", "nsec.d\\f");
    set("f.unprotect", "nsec.d\\f", DACL | UNPROTECTED, 0, 0, list);
    dump("f", "nsec.d\\f");
    empty();
    set("f.empty", "nsec.d\\f", DACL | PROTECTED, 0, 0, list);
    dump("f", "nsec.d\\f");
    set("f.null", "nsec.d\\f", DACL, 0, 0, 0);
    dump("f", "nsec.d\\f");
    empty();
    set("f.empty.open", "nsec.d\\f", DACL | UNPROTECTED, 0, 0, list);
    dump("f", "nsec.d\\f");
    empty();
    allow(0, 0x10000000u, CREATOR_OWNER);
    allow(0, 0x80000000u, STRANGER);
    allow(OI | CI, 0x40000000u, STRANGER);
    set("f.generic", "nsec.d\\f", DACL, 0, 0, list);
    dump("f", "nsec.d\\f");
    set("sub.generic", "nsec.d\\sub", DACL, 0, 0, list);
    tree("generic");
}

static void owners(void) {
    set("owner.user", "nsec.d\\f", OWNER, user, 0, 0);
    set("owner.admins", "nsec.d\\f", OWNER, ADMINS, 0, 0);
    dump("f", "nsec.d\\f");
    set("owner.stranger", "nsec.d\\f", OWNER, STRANGER, 0, 0);
    set("owner.everyone", "nsec.d\\f", OWNER, EVERYONE, 0, 0);
    set("group.everyone", "nsec.d\\f", GROUP, 0, EVERYONE, 0);
    set("group.stranger", "nsec.d\\f", GROUP, 0, STRANGER, 0);
    dump("f", "nsec.d\\f");
}

IMPORT BOOL WINAPI MoveFileA(const char *from, const char *to);
IMPORT BOOL WINAPI CopyFileA(const char *from, const char *to, BOOL fail);

static void open_as(const char *label, const char *name, DWORD access) {
    HANDLE handle;
    DWORD error;
    SetLastError(MARK);
    handle = CreateFileA(name, access, 7, 0, 3, 0x80u, 0);
    error = GetLastError();
    put(label);
    field("ok", handle != INVALID_HANDLE_VALUE);
    field("error", error);
    put("\r\n");
    if (handle != INVALID_HANDLE_VALUE)
        CloseHandle(handle);
}

static void enforce(void) {
    empty();
    set("enforce.empty", "nsec.e\\f", DACL | PROTECTED, 0, 0, list);
    open_as("empty.read", "nsec.e\\f", 0x80000000u);
    open_as("empty.write", "nsec.e\\f", 0x40000000u);
    open_as("empty.none", "nsec.e\\f", 0);
    open_as("empty.attributes", "nsec.e\\f", 0x80u);
    open_as("empty.control", "nsec.e\\f", 0x00020000u);
    open_as("empty.delete", "nsec.e\\f", 0x00010000u);
    empty();
    allow(0, 0x00120089u, user);
    set("enforce.read", "nsec.e\\f", DACL | PROTECTED, 0, 0, list);
    open_as("read.read", "nsec.e\\f", 0x80000000u);
    open_as("read.write", "nsec.e\\f", 0x40000000u);
    line("read.delete.file", (DWORD)DeleteFileA("nsec.e\\f"));
    line("read.delete.error", GetLastError());
    touch("nsec.e\\f");
}

static void successes(void) {
    void *owner = 0, *group = 0, *dacl = 0, *sd = 0;
    SetLastError(MARK);
    line("success.dacl", GetNamedSecurityInfoA("nsec.e\\f", FILE_OBJECT, DACL, 0, 0, &dacl, 0, &sd));
    line("success.dacl.error", GetLastError());
    SetLastError(MARK);
    line("success.all", GetNamedSecurityInfoA("nsec.e\\f", FILE_OBJECT, OWNER | GROUP | DACL, &owner, &group, &dacl, 0, &sd));
    line("success.all.error", GetLastError());
    set("protect.only", "nsec.e\\f", PROTECTED, 0, 0, 0);
    set("unprotect.only", "nsec.e\\f", UNPROTECTED, 0, 0, 0);
}


IMPORT BOOL WINAPI MoveFileA(const char *from, const char *to);
IMPORT BOOL WINAPI CopyFileA(const char *from, const char *to, BOOL fail);

static void more(void) {
    empty();
    allow(OI | CI, 0x001F01FFu, user);
    allow(OI | CI, 0x00120089u, EVERYONE);
    set("more.parent", "nsec.e", DACL | PROTECTED, 0, 0, list);
    CreateDirectoryA("nsec.e\\s", 0);
    touch("nsec.e\\s\\m");
    empty();
    allow(INHERITED, 0x001F01FFu, user);
    allow(INHERITED, 0x00000001u, STRANGER);
    allow(0, 0x00000002u, STRANGER);
    deny(INHERITED, 0x00000004u, STRANGER);
    set("inherited.input", "nsec.e\\s\\m", DACL, 0, 0, list);
    dump("m", "nsec.e\\s\\m");
    set("inherited.unprotected", "nsec.e\\s\\m", DACL | UNPROTECTED, 0, 0, list);
    dump("m", "nsec.e\\s\\m");
    empty();
    allow(0, 0x001F01FFu, user);
    deny(0, 0x00000004u, STRANGER);
    set("order.input", "nsec.e\\s\\m", DACL, 0, 0, list);
    dump("m", "nsec.e\\s\\m");
    empty();
    allow(OI | CI, 0x001F01FFu, user);
    set("root.parent", "nsec.d", DACL | PROTECTED, 0, 0, list);
    line("move", (DWORD)MoveFileA("nsec.e\\s\\m", "nsec.d\\m"));
    dump("moved", "nsec.d\\m");
    line("copy", (DWORD)CopyFileA("nsec.d\\m", "nsec.e\\s\\c", TRUE));
    dump("copied", "nsec.e\\s\\c");
    line("move.dir", (DWORD)MoveFileA("nsec.e\\s", "nsec.d\\s"));
    dump("moved.dir", "nsec.d\\s");
    dump("moved.child", "nsec.d\\s\\c");
    set("moved.propagate", "nsec.d", DACL, 0, 0, list);
    dump("moved", "nsec.d\\m");
    dump("moved.child", "nsec.d\\s\\c");
    DeleteFileA("nsec.d\\m");
    touch("nsec.d\\m");
    dump("again", "nsec.d\\m");
}

static void probes(void) {
    CreateDirectoryA("nsec.e", 0);
    empty();
    allow(OI | CI, 0x001F01FFu, user);
    set("probe.protect", "nsec.e", DACL | PROTECTED, 0, 0, list);
    touch("nsec.e\\f");
    successes();
    more();
    enforce();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("namedsec: start\r\n");
    line("user", (DWORD)find_user());
    touch("nsec.f");
    CreateDirectoryA("nsec.d", 0);
    inheritance();
    owners();
    arguments();
    probes();
    empty();
    allow(OI | CI, 0x001F01FFu, user);
    set("clean", "nsec.e", DACL, 0, 0, list);
    set("clean.file", "nsec.e\\f", DACL | UNPROTECTED, 0, 0, list);
    DeleteFileA("nsec.e\\f");
    DeleteFileA("nsec.e\\s\\c");
    DeleteFileA("nsec.d\\s\\c");
    RemoveDirectoryA("nsec.d\\s");
    RemoveDirectoryA("nsec.e");
    DeleteFileA("nsec.d\\m");
    DeleteFileA("nsec.d\\sub\\g");
    RemoveDirectoryA("nsec.d\\sub\\deep");
    RemoveDirectoryA("nsec.d\\sub");
    DeleteFileA("nsec.d\\f");
    RemoveDirectoryA("nsec.d");
    DeleteFileA("nsec.f");
    put("namedsec: end\r\n");
    ExitProcess(42);
}
