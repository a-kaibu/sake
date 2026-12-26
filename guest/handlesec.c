/*
 * ハンドルで引くセキュリティ (advapi32 の GetSecurityInfo・SetSecurityInfo)。
 *
 * ハンドルを開いた権利ごとに引けるか置けるか、引数の断る順、フォルダーのハンドルで置いた DACL の伝わり方、開いた後に
 * 名前を変えたファイルに置く先を書く。作った時の DACL は置き場で違うので、守った DACL を持つフォルダーの下だけを書く。
 */
#include "secdesc.h"

IMPORT DWORD WINAPI SetNamedSecurityInfoA(char *name, DWORD type, DWORD info, const void *owner, const void *group, void *dacl, void *sacl);
IMPORT DWORD WINAPI GetSecurityInfo(HANDLE handle, DWORD type, DWORD info, void **owner, void **group, void **dacl, void **sacl, void **sd);
IMPORT DWORD WINAPI SetSecurityInfo(HANDLE handle, DWORD type, DWORD info, const void *owner, const void *group, void *dacl, void *sacl);
IMPORT BOOL WINAPI MoveFileA(const char *from, const char *to);

#define READ_CONTROL 0x00020000u
#define WRITE_DAC 0x00040000u
#define WRITE_OWNER 0x00080000u
#define BACKUP 0x02000000u

static HANDLE opened(const char *name, DWORD access, DWORD flags) {
    return CreateFileA(name, access, 7, 0, 3, flags, 0);
}

/* 引いて、戻り値、最後のエラー、受け取り先の扱いと記述子の中身を書く。 */
static void get(const char *label, HANDLE handle, DWORD type, DWORD info) {
    void *owner = FILL, *group = FILL, *dacl = FILL, *sacl = FILL, *sd = FILL;
    DWORD got, error;
    SetLastError(MARK);
    got = GetSecurityInfo(handle, type, info, &owner, &group, &dacl, &sacl, &sd);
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
        field("dacl.at", *(const DWORD *)(bytes + 16));
        if (owner != FILL && owner != 0) {
            put(" owner=");
            who(owner);
        }
        if (group != FILL && group != 0) {
            put(" group=");
            who(group);
        }
        if (dacl != FILL && dacl != 0)
            dacl_of(dacl);
        else
            put("\r\n");
        LocalFree(sd);
        return;
    }
    put("\r\n");
}

static void set(const char *label, HANDLE handle, DWORD type, DWORD info, const void *owner, const void *group, void *dacl) {
    DWORD got, error;
    SetLastError(MARK);
    got = SetSecurityInfo(handle, type, info, owner, group, dacl, 0);
    error = GetLastError();
    put(label);
    field("got", got);
    field("error", error);
    put("\r\n");
}

typedef struct {
    const char *name;
    DWORD access;
} Access;

static const Access ACCESSES[] = {
    {"control", READ_CONTROL},
    {"read", 0x80000000u},
    {"write", 0x40000000u},
    {"execute", 0x20000000u},
    {"all", 0x10000000u},
    {"attributes", 0x80u},
    {"delete", 0x00010000u},
    {"dac", WRITE_DAC},
    {"controldac", READ_CONTROL | WRITE_DAC},
    {"owner", WRITE_OWNER},
    {"controlowner", READ_CONTROL | WRITE_OWNER},
};

#define ACCESS_COUNT (sizeof(ACCESSES) / sizeof(ACCESSES[0]))

/* ハンドルの権利ごとに、引くのと置くのを一つずつ。 */
static void matrix(void) {
    DWORD i;
    for (i = 0; i < ACCESS_COUNT; i++) {
        HANDLE handle = opened("hsec\\f", ACCESSES[i].access, 0x80u);
        put("access ");
        put(ACCESSES[i].name);
        field("opened", handle != INVALID_HANDLE_VALUE);
        put("\r\n");
        get(" get.dacl", handle, FILE_OBJECT, DACL);
        get(" get.owner", handle, FILE_OBJECT, OWNER);
        empty();
        allow(0, 0x001F01FFu, EVERYONE);
        set(" set.dacl", handle, FILE_OBJECT, DACL, 0, 0, list);
        set(" set.owner", handle, FILE_OBJECT, OWNER, user, 0, 0);
        set(" set.group", handle, FILE_OBJECT, GROUP, 0, EVERYONE, 0);
        CloseHandle(handle);
    }
}

static void arguments(void) {
    HANDLE handle = opened("hsec\\f", READ_CONTROL | WRITE_DAC | WRITE_OWNER, 0x80u);
    HANDLE plain = opened("hsec\\f", 0x80u, 0x80u);
    HANDLE event = CreateEventA(0, TRUE, FALSE, 0);
    HANDLE closed = opened("hsec\\f", READ_CONTROL, 0x80u);
    DWORD got;
    CloseHandle(closed);
    empty();
    allow(0, 0x001F01FFu, EVERYONE);

    get("get.all", handle, FILE_OBJECT, OWNER | GROUP | DACL);
    get("get.none", handle, FILE_OBJECT, 0);
    get("get.none.plain", plain, FILE_OBJECT, 0);
    get("get.sacl", handle, FILE_OBJECT, SACL);
    get("get.sacl.plain", plain, FILE_OBJECT, SACL);
    get("get.label", handle, FILE_OBJECT, LABEL);
    get("get.zero", 0, FILE_OBJECT, DACL);
    get("get.closed", closed, FILE_OBJECT, DACL);
    get("get.event", event, FILE_OBJECT, DACL);
    get("get.type.unknown", handle, 0, DACL);
    get("get.type.high", handle, 100, DACL);
    get("get.type.zero", 0, 0, DACL);
    SetLastError(MARK);
    got = GetSecurityInfo(handle, FILE_OBJECT, DACL, 0, 0, 0, 0, 0);
    line("get.nowhere", got);
    line("get.nowhere.error", GetLastError());

    set("set.none", handle, FILE_OBJECT, 0, 0, 0, 0);
    set("set.none.zero", 0, FILE_OBJECT, 0, 0, 0, 0);
    set("set.protect.only", handle, FILE_OBJECT, PROTECTED, 0, 0, 0);
    set("set.zero", 0, FILE_OBJECT, DACL, 0, 0, list);
    set("set.closed", closed, FILE_OBJECT, DACL, 0, 0, list);
    set("set.event", event, FILE_OBJECT, DACL, 0, 0, list);
    set("set.type.unknown", handle, 0, DACL, 0, 0, list);
    set("set.owner.null", handle, FILE_OBJECT, OWNER, 0, 0, 0);
    set("set.group.null", handle, FILE_OBJECT, GROUP, 0, 0, 0);
    set("set.owner.stranger", handle, FILE_OBJECT, OWNER, STRANGER, 0, 0);
    set("set.sacl", handle, FILE_OBJECT, SACL, 0, 0, 0);
    ((unsigned char *)list)[0] = 9;
    set("set.dacl.revision", handle, FILE_OBJECT, DACL, 0, 0, list);
    CloseHandle(handle);
    CloseHandle(plain);
    CloseHandle(event);
}

/* フォルダーのハンドルで置いた DACL は下に伝わる。開いた後に名前を変えても、置く先は開いたファイルである。 */
static void propagation(void) {
    HANDLE directory = opened("hsec", READ_CONTROL | WRITE_DAC, BACKUP);
    HANDLE file;
    empty();
    allow(OI | CI, 0x001F01FFu, user);
    allow(OI | CI, 0x00120089u, EVERYONE);
    set("directory", directory, FILE_OBJECT, DACL, 0, 0, list);
    dump("d", "hsec");
    dump("f", "hsec\\f");
    get("directory.get", directory, FILE_OBJECT, DACL);
    CloseHandle(directory);

    file = opened("hsec\\f", READ_CONTROL | WRITE_DAC, 0x80u);
    line("moved", (DWORD)MoveFileA("hsec\\f", "hsec\\m"));
    empty();
    allow(0, 0x001F01FFu, user);
    set("renamed", file, FILE_OBJECT, DACL | PROTECTED, 0, 0, list);
    dump("m", "hsec\\m");
    get("renamed.get", file, FILE_OBJECT, DACL);
    CloseHandle(file);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("handlesec: start\r\n");
    line("user", (DWORD)find_user());
    CreateDirectoryA("hsec", 0);
    empty();
    allow(OI | CI, 0x001F01FFu, EVERYONE);
    line("protect", SetNamedSecurityInfoA("hsec", FILE_OBJECT, DACL | PROTECTED, 0, 0, list, 0));
    CloseHandle(CreateFileA("hsec\\f", 0x40000000u, 0, 0, 1, 0x80u, 0));
    dump("f", "hsec\\f");
    matrix();
    arguments();
    propagation();
    DeleteFileA("hsec\\m");
    RemoveDirectoryA("hsec");
    put("handlesec: end\r\n");
    ExitProcess(42);
}
