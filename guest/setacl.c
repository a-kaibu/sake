/*
 * 明示の項目の並びを一覧に入れる SetEntriesInAclA・W の、仕方 (GRANT・SET・DENY・REVOKE など)・継承の旗・古い一覧の
 * 中身・持ち主の形ごとの、答えの番号と新しい一覧のバイトをそのまま書く。
 *
 * 一覧は項目ごとに「種類.旗.権利.SID」で書く。今の利用者の SID は機械ごとに違うので <user> と書く。
 */
#include "out.h"

typedef unsigned char BYTE8;
typedef unsigned short WORD16;

typedef struct {
    void *multiple;
    DWORD operation;
    DWORD form;
    DWORD type;
    const void *name;
} TRUSTEE_;

typedef struct {
    DWORD permissions;
    DWORD mode;
    DWORD inheritance;
    TRUSTEE_ trustee;
} ENTRY_;

IMPORT DWORD WINAPI SetEntriesInAclA(DWORD count, const ENTRY_ *entries, const void *old, void **out);
IMPORT DWORD WINAPI SetEntriesInAclW(DWORD count, const ENTRY_ *entries, const void *old, void **out);
IMPORT BOOL WINAPI InitializeAcl(void *acl, DWORD size, DWORD revision);
IMPORT BOOL WINAPI AddAccessAllowedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, const void *sid);
IMPORT BOOL WINAPI AddAccessDeniedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, const void *sid);
IMPORT BOOL WINAPI GetUserNameA(char *name, DWORD *size);
IMPORT BOOL WINAPI LookupAccountNameA(const char *system, const char *name, void *sid, DWORD *sid_size, char *domain, DWORD *domain_size, DWORD *use);
IMPORT void *WINAPI LocalFree(void *memory);

#define UNSET 0xCDCDCDCDu
#define OF_SID 0
#define OF_NAME 1

static DWORD users_room[4];
static DWORD everyone_room[3];
static DWORD system_room[3];
static DWORD broken_room[3];
static DWORD me_room[17];
static DWORD empty_room[2];
static DWORD mixed_room[64];
static DWORD flagged_room[64];
static DWORD wrong_room[2];

static void *users_sid;
static void *everyone_sid;
static void *system_sid;

static void put_bytes(const void *at, DWORD count) {
    static const char DIGITS[] = "0123456789abcdef";
    const BYTE8 *bytes = at;
    DWORD i;
    char pair[3];
    pair[2] = 0;
    for (i = 0; i < count; i++) {
        pair[0] = DIGITS[bytes[i] >> 4];
        pair[1] = DIGITS[bytes[i] & 15];
        put(pair);
    }
}

static int is_me(const BYTE8 *sid) {
    const BYTE8 *me = (const BYTE8 *)me_room;
    DWORD i;
    for (i = 0; i < 8u + 4u * me[1]; i++) {
        if (sid[i] != me[i]) {
            return 0;
        }
    }
    return 1;
}

static void put_acl(const BYTE8 *acl) {
    DWORD count = *(const WORD16 *)(acl + 4);
    DWORD at = 8;
    DWORD i;
    put(" revision=");
    put_hex(acl[0]);
    put(" size=");
    put_hex(*(const WORD16 *)(acl + 2));
    put(" count=");
    put_hex(count);
    for (i = 0; i < count; i++) {
        const BYTE8 *ace = acl + at;
        DWORD size = *(const WORD16 *)(ace + 2);
        put(" ");
        put_hex(ace[0]);
        put(".");
        put_hex(ace[1]);
        put(".");
        put_hex(*(const DWORD *)(ace + 4));
        put(".");
        if (is_me(ace + 8)) {
            put("<user>");
        } else {
            put_bytes(ace + 8, size - 8);
        }
        at += size;
    }
}

static void call(const char *label, DWORD wide, DWORD count, const ENTRY_ *entries, const void *old) {
    void *out = (void *)UNSET;
    DWORD result = wide ? SetEntriesInAclW(count, entries, old, &out) : SetEntriesInAclA(count, entries, old, &out);
    put(label);
    put(" result=");
    put_hex(result);
    if (result != 0) {
        put(out == (void *)UNSET ? " out=unset" : out == 0 ? " out=null" : " out=other");
    } else if (out == 0) {
        put(" out=null");
    } else {
        put_acl(out);
        LocalFree(out);
    }
    put("\r\n");
}

static ENTRY_ make_entry(DWORD mask, DWORD mode, DWORD inheritance, const void *sid) {
    ENTRY_ made;
    made.permissions = mask;
    made.mode = mode;
    made.inheritance = inheritance;
    made.trustee.multiple = 0;
    made.trustee.operation = 0;
    made.trustee.form = OF_SID;
    made.trustee.type = 0;
    made.trustee.name = sid;
    return made;
}

static void sid_of(DWORD *room, BYTE8 authority, DWORD parts, DWORD first, DWORD second) {
    BYTE8 *sid = (BYTE8 *)room;
    sid[0] = 1;
    sid[1] = (BYTE8)parts;
    sid[7] = authority;
    room[2] = first;
    if (parts > 1) {
        room[3] = second;
    }
}

static void prepare(void) {
    static char name[64];
    static char domain[64];
    DWORD size = sizeof name;
    DWORD sid_size = sizeof me_room;
    DWORD domain_size = sizeof domain;
    DWORD use = 0;
    sid_of(users_room, 5, 2, 32, 545);
    sid_of(everyone_room, 1, 1, 0, 0);
    sid_of(system_room, 5, 1, 18, 0);
    users_sid = users_room;
    everyone_sid = everyone_room;
    system_sid = system_room;
    GetUserNameA(name, &size);
    LookupAccountNameA(0, name, me_room, &sid_size, domain, &domain_size, &use);

    InitializeAcl(empty_room, sizeof empty_room, 2);

    InitializeAcl(mixed_room, sizeof mixed_room, 2);
    AddAccessDeniedAceEx(mixed_room, 2, 0, 0x1, users_sid);
    AddAccessAllowedAceEx(mixed_room, 2, 0, 0x2, users_sid);
    AddAccessAllowedAceEx(mixed_room, 2, 0, 0x4, everyone_sid);
    AddAccessDeniedAceEx(mixed_room, 2, 0x10, 0x10, everyone_sid);
    AddAccessAllowedAceEx(mixed_room, 2, 0x10, 0x8, users_sid);

    InitializeAcl(flagged_room, sizeof flagged_room, 4);
    AddAccessAllowedAceEx(flagged_room, 2, 0x3, 0x2, users_sid);
    AddAccessAllowedAceEx(flagged_room, 2, 0x0, 0x4, users_sid);
    AddAccessDeniedAceEx(flagged_room, 2, 0x3, 0x20, users_sid);
    AddAccessAllowedAceEx(flagged_room, 2, 0xB, 0x40, users_sid);

    wrong_room[0] = 0x00080009;
}

static const char *const MODE_LABELS[8] = {"not-used", "grant", "set", "deny", "revoke", "audit-success", "audit-failure", "seven"};

static void one(const char *label, DWORD mode, DWORD inheritance, const void *old) {
    ENTRY_ made = make_entry(0x103, mode, inheritance, users_sid);
    put(MODE_LABELS[mode]);
    put(" ");
    call(label, 1, 1, &made, old);
}

static void modes(void) {
    DWORD mode;
    for (mode = 0; mode < 8; mode++) {
        one("none", mode, 0, 0);
        one("empty", mode, 0, empty_room);
        one("mixed", mode, 0, mixed_room);
        one("flagged", mode, 0, flagged_room);
        one("flagged.3", mode, 3, flagged_room);
        one("flagged.b", mode, 0xB, flagged_room);
    }
}

static void pair(const char *label, DWORD first_mode, DWORD first_mask, DWORD second_mode, DWORD second_mask) {
    ENTRY_ made[2];
    made[0] = make_entry(first_mask, first_mode, 0, users_sid);
    made[1] = make_entry(second_mask, second_mode, 0, users_sid);
    call(label, 1, 2, made, 0);
    put("mixed ");
    call(label, 1, 2, made, mixed_room);
}

static void sequences(void) {
    ENTRY_ made[5];
    DWORD first;
    DWORD second;
    for (first = 1; first <= 4; first++) {
        for (second = 1; second <= 4; second++) {
            put(MODE_LABELS[first]);
            put(" ");
            pair(MODE_LABELS[second], first, 0x3, second, 0x6);
        }
    }
    made[0] = make_entry(0x1, 1, 0, everyone_sid);
    made[1] = make_entry(0x2, 3, 0, users_sid);
    made[2] = make_entry(0x4, 1, 0, system_sid);
    made[3] = make_entry(0x8, 3, 0, everyone_sid);
    made[4] = make_entry(0x10, 2, 0, users_sid);
    call("order", 1, 5, made, 0);
    call("order.mixed", 1, 5, made, mixed_room);
    call("order.ansi", 0, 5, made, mixed_room);
    made[1] = make_entry(0x2, 1, 3, everyone_sid);
    call("inherit.differs", 1, 2, made, 0);
    made[0] = make_entry(0, 1, 0, users_sid);
    call("zero.grant", 1, 1, made, 0);
    call("zero.grant.mixed", 1, 1, made, mixed_room);
    made[0] = make_entry(0, 3, 0, users_sid);
    call("zero.deny", 1, 1, made, mixed_room);
    made[0] = make_entry(0, 2, 0, users_sid);
    call("zero.set", 1, 1, made, mixed_room);
    made[0] = make_entry(0xF0000000, 1, 0, users_sid);
    call("generic", 1, 1, made, 0);
    made[0] = make_entry(0x1, 1, 0xFFFFFFFF, users_sid);
    call("inherit.all", 1, 1, made, 0);
    made[0] = make_entry(0x1, 1, 0x10, users_sid);
    call("inherit.inherited", 1, 1, made, mixed_room);
}

static void named(const char *label, DWORD form, const void *narrow, const void *wide) {
    ENTRY_ made = make_entry(0x1, 1, 0, narrow);
    made.trustee.form = form;
    put("A ");
    call(label, 0, 1, &made, 0);
    made.trustee.name = wide;
    put("W ");
    call(label, 1, 1, &made, 0);
}

static void trustees(void) {
    ENTRY_ made;
    static const unsigned short CURRENT[] = {'C', 'U', 'R', 'R', 'E', 'N', 'T', '_', 'U', 'S', 'E', 'R', 0};
    static const unsigned short LOWER[] = {'c', 'u', 'r', 'r', 'e', 'n', 't', '_', 'u', 's', 'e', 'r', 0};
    static const unsigned short EVERYONE[] = {'E', 'v', 'e', 'r', 'y', 'o', 'n', 'e', 0};
    static const unsigned short ADMINS[] = {'B', 'U', 'I', 'L', 'T', 'I', 'N', '\\', 'A', 'd', 'm', 'i', 'n', 'i', 's', 't', 'r', 'a', 't', 'o', 'r', 's', 0};
    static const unsigned short NOBODY[] = {'n', 'o', 'b', 'o', 'd', 'y', '_', 'h', 'e', 'r', 'e', 0};
    static const unsigned short NOTHING[] = {0};
    named("current", OF_NAME, "CURRENT_USER", CURRENT);
    named("current.lower", OF_NAME, "current_user", LOWER);
    named("everyone", OF_NAME, "Everyone", EVERYONE);
    named("admins", OF_NAME, "BUILTIN\\Administrators", ADMINS);
    named("nobody", OF_NAME, "nobody_here", NOBODY);
    named("empty", OF_NAME, "", NOTHING);
    broken_room[0] = 0x00000002;
    named("sid.broken", OF_SID, broken_room, broken_room);
    named("form.bad", 2, users_sid, users_sid);
    named("form.5", 5, users_sid, users_sid);

    made = make_entry(0x1, 1, 0, users_sid);
    made.trustee.type = 99;
    call("type.99", 1, 1, &made, 0);
    made.trustee.type = 0;
    made.trustee.operation = 1;
    call("operation.1", 1, 1, &made, 0);

    made = make_entry(0x1, 1, 0, users_sid);
    call("count.0.old", 1, 0, 0, mixed_room);
    call("count.0.none", 1, 0, 0, 0);
    call("count.0.empty", 1, 0, 0, empty_room);
    call("count.0.entries", 1, 0, &made, 0);
    call("list.null", 1, 1, 0, 0);
    call("old.wrong", 1, 1, &made, wrong_room);
    put("out.null result=");
    put_hex(SetEntriesInAclW(1, &made, 0, 0));
    put("\r\n");
    put("out.null.count0 result=");
    put_hex(SetEntriesInAclW(0, 0, 0, 0));
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("setacl: start\r\n");
    prepare();
    modes();
    sequences();
    trustees();
    put("setacl: end\r\n");
    ExitProcess(42);
}
