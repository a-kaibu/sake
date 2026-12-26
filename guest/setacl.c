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
    named("null", OF_NAME, 0, 0);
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
    call("old.wrong", 1, 1, &made, wrong_room);
    put("out.null result=");
    put_hex(SetEntriesInAclW(1, &made, 0, 0));
    put("\r\n");
    put("out.null.count0 result=");
    put_hex(SetEntriesInAclW(0, 0, 0, 0));
    put("\r\n");
}

/* 古い一覧の項目: 種類・旗・権利と、持ち主 (0 は Users、1 は Everyone、2 は SYSTEM)。 */
typedef struct {
    BYTE8 type;
    BYTE8 flags;
    BYTE8 mask;
    BYTE8 who;
} OLD_;

typedef struct {
    const char *name;
    DWORD revision;
    DWORD count;
    OLD_ aces[4];
} SHAPE_;

static const SHAPE_ SHAPES[] = {
    {"allow", 2, 1, {{0, 0, 4, 0}}},
    {"allow.r4", 4, 1, {{0, 0, 4, 0}}},
    {"allow.3", 2, 1, {{0, 3, 4, 0}}},
    {"allow.3.0", 2, 2, {{0, 3, 2, 0}, {0, 0, 4, 0}}},
    {"allow.0.3", 2, 2, {{0, 0, 4, 0}, {0, 3, 2, 0}}},
    {"allow.twice", 2, 2, {{0, 0, 4, 0}, {0, 0, 8, 0}}},
    {"deny.twice", 2, 2, {{1, 0, 4, 0}, {1, 0, 8, 0}}},
    {"deny.3", 2, 1, {{1, 3, 4, 0}}},
    {"allow.deny", 2, 2, {{0, 0, 4, 0}, {1, 0, 0x21, 0}}},
    {"allow.deny.other", 2, 2, {{0, 0, 4, 0}, {1, 0, 0x21, 1}}},
    {"others", 2, 2, {{0, 0, 4, 1}, {0, 0, 8, 2}}},
    {"others.users", 2, 3, {{0, 0, 4, 1}, {0, 0, 8, 0}, {0, 0, 16, 2}}},
    {"denies", 2, 3, {{1, 0, 4, 1}, {1, 0, 8, 0}, {0, 0, 16, 2}}},
    {"inherited", 2, 2, {{0, 0x10, 4, 1}, {1, 0x10, 8, 0}}},
    {"inherited.first", 2, 2, {{0, 0x10, 4, 0}, {0, 0, 8, 0}}},
    {"inherited.between", 2, 3, {{1, 0, 4, 1}, {0, 0x10, 8, 1}, {0, 0, 16, 0}}},
    {"covering", 2, 1, {{0, 0, 0xFF, 0}}},
    {"audit", 2, 2, {{2, 0x40, 4, 0}, {0, 0, 8, 0}}},
    {"audit.later", 2, 2, {{0, 0, 8, 1}, {2, 0x80, 4, 0}}},
    {"audit.3", 2, 1, {{2, 0x43, 4, 0}}},
};

static const SHAPE_ MORE[] = {
    {"wrong.order.inherited", 2, 3, {{0, 0, 4, 0}, {1, 0, 0x21, 0}, {0, 0x10, 8, 1}}},
    {"wrong.order.inherited.first", 2, 3, {{0, 0x10, 8, 1}, {0, 0, 4, 1}, {1, 0, 0x21, 0}}},
    {"deny.allow.deny", 2, 3, {{1, 0, 4, 0}, {0, 0, 8, 0}, {1, 0, 0x21, 0}}},
    {"audit.deny", 2, 2, {{2, 0x40, 4, 0}, {1, 0, 8, 0}}},
    {"allow.audit.deny", 2, 3, {{0, 0, 4, 1}, {2, 0x40, 4, 0}, {1, 0, 8, 0}}},
    {"inherited.too", 2, 2, {{0, 0, 4, 0}, {0, 0x10, 8, 0}}},
    {"only.inherit", 2, 1, {{0, 0xB, 4, 0}}},
    {"no.propagate", 2, 1, {{0, 0x4, 4, 0}}},
    {"audit.both", 2, 1, {{2, 0xC0, 4, 0}}},
    {"audit.inherited", 2, 1, {{2, 0x50, 4, 0}}},
    {"object", 4, 2, {{5, 0, 4, 0}, {0, 0, 8, 0}}},
    {"label", 2, 2, {{0x11, 0, 4, 0}, {0, 0, 8, 0}}},
    {"callback", 2, 2, {{9, 0, 4, 0}, {0, 0, 8, 0}}},
    {"unknown", 2, 2, {{0x20, 0, 4, 0}, {0, 0, 8, 0}}},
    {"alarm", 2, 2, {{3, 0, 4, 0}, {0, 0, 8, 0}}},
};

static DWORD shape_room[64];

static void build(const SHAPE_ *shape) {
    BYTE8 *acl = (BYTE8 *)shape_room;
    DWORD at = 8;
    DWORD i;
    DWORD j;
    for (i = 0; i < shape->count; i++) {
        const OLD_ *old = &shape->aces[i];
        const BYTE8 *sid = (const BYTE8 *)(old->who == 0 ? users_sid : old->who == 1 ? everyone_sid : system_sid);
        DWORD sid_size = 8u + 4u * sid[1];
        acl[at] = old->type;
        acl[at + 1] = old->flags;
        *(WORD16 *)(acl + at + 2) = (WORD16)(8 + sid_size);
        *(DWORD *)(acl + at + 4) = old->mask;
        for (j = 0; j < sid_size; j++) {
            acl[at + 8 + j] = sid[j];
        }
        at += 8 + sid_size;
    }
    acl[0] = (BYTE8)shape->revision;
    acl[1] = 0;
    *(WORD16 *)(acl + 2) = (WORD16)sizeof shape_room;
    *(WORD16 *)(acl + 4) = (WORD16)shape->count;
    *(WORD16 *)(acl + 6) = 0;
}

static void shapes(void) {
    DWORD i;
    DWORD mode;
    for (i = 0; i < sizeof SHAPES / sizeof SHAPES[0]; i++) {
        build(&SHAPES[i]);
        for (mode = 1; mode <= 6; mode++) {
            put(SHAPES[i].name);
            put(" ");
            one("0", mode, 0, shape_room);
            put(SHAPES[i].name);
            put(" ");
            one("3", mode, 3, shape_room);
        }
    }
}

static void flags(void) {
    static const DWORD INHERITS[] = {1, 2, 4, 8, 0x10, 0x1F, 0x20, 0x40, 0x80, 0x100, 0x103};
    DWORD i;
    for (i = 0; i < sizeof INHERITS / sizeof INHERITS[0]; i++) {
        ENTRY_ made = make_entry(0x1, 1, INHERITS[i], users_sid);
        put_hex(INHERITS[i]);
        call(" inherit", 1, 1, &made, 0);
        made.mode = 5;
        put_hex(INHERITS[i]);
        call(" inherit.audit", 1, 1, &made, 0);
    }
}

static void audits(void) {
    ENTRY_ made[4];
    made[0] = make_entry(0x1, 1, 0, users_sid);
    made[1] = make_entry(0x2, 6, 0, users_sid);
    made[2] = make_entry(0x4, 3, 0, users_sid);
    made[3] = make_entry(0x8, 5, 0, users_sid);
    call("audit.mix", 1, 4, made, 0);
    build(&SHAPES[10]);
    call("audit.mix.others", 1, 4, made, shape_room);
}

static void more(void) {
    DWORD i;
    DWORD mode;
    for (i = 0; i < sizeof MORE / sizeof MORE[0]; i++) {
        build(&MORE[i]);
        put(MORE[i].name);
        call(" count.0", 1, 0, 0, shape_room);
        for (mode = 1; mode <= 6; mode++) {
            static const DWORD FLAGS[] = {0, 0xB, 0x10};
            DWORD j;
            for (j = 0; j < 3; j++) {
                put(MORE[i].name);
                put(" ");
                put_hex(FLAGS[j]);
                put(" ");
                one("", mode, FLAGS[j], shape_room);
            }
        }
    }
    build(&SHAPES[0]);
    shape_room[0] = 0x01000001;
    one("old.revision.1", 1, 0, shape_room);
    build(&SHAPES[0]);
    *(BYTE8 *)shape_room = 3;
    one("old.revision.3", 1, 0, shape_room);
    build(&SHAPES[0]);
    *(BYTE8 *)shape_room = 5;
    one("old.revision.5", 1, 0, shape_room);
    build(&SHAPES[0]);
    *(WORD16 *)((BYTE8 *)shape_room + 4) = 9;
    one("old.count.past", 1, 0, shape_room);
    build(&SHAPES[0]);
    *(WORD16 *)((BYTE8 *)shape_room + 2) = 8;
    one("old.size.small", 1, 0, shape_room);
    build(&SHAPES[0]);
    *(WORD16 *)((BYTE8 *)shape_room + 2) = 4;
    one("old.size.head", 1, 0, shape_room);
    build(&SHAPES[0]);
    *(WORD16 *)((BYTE8 *)shape_room + 10) = 0;
    one("old.ace.zero", 1, 0, shape_room);
    build(&SHAPES[0]);
    *(BYTE8 *)((BYTE8 *)shape_room + 17) = 16;
    one("old.ace.sid", 1, 0, shape_room);
    one("old.ace.sid.revoke", 4, 0, shape_room);
}

static void orders(void) {
    ENTRY_ made[2];
    made[0] = make_entry(0x1, 7, 0, users_sid);
    call("order.mode.old", 1, 1, made, wrong_room);
    made[1] = make_entry(0x1, 1, 0, users_sid);
    made[1].trustee.form = OF_NAME;
    made[1].trustee.name = "nobody_here";
    call("order.mode.name", 0, 2, made, 0);
    made[0] = made[1];
    made[1] = make_entry(0x1, 7, 0, users_sid);
    call("order.name.mode", 0, 2, made, 0);
    made[0].mode = 7;
    call("order.same.entry", 0, 1, made, 0);
    made[0] = make_entry(0x1, 1, 0x20, broken_room);
    call("order.inherit.sid", 1, 1, made, 0);
    made[0] = make_entry(0x1, 4, 0x20, users_sid);
    call("order.revoke.inherit", 1, 1, made, 0);
    made[0] = make_entry(0x1, 0, 0x20, broken_room);
    call("order.not-used.bad", 1, 1, made, 0);
}

/* TRUSTEE_IS_OBJECTS_AND_SID の指す形。 */
typedef struct {
    DWORD present;
    DWORD type[4];
    DWORD inherited[4];
    const void *sid;
} OBJECTS_;

typedef struct {
    DWORD present;
    DWORD type;
    const void *type_name;
    const void *inherited_name;
    const void *name;
} NAMED_OBJECTS_;

static DWORD object_room[64];

/* 型の GUID を持たない旗の語 (ObjectsPresent) と、その後の GUID と SID の項目を一つ持つ一覧。 */
static void build_object(BYTE8 type, BYTE8 flags, DWORD mask, DWORD present) {
    BYTE8 *acl = (BYTE8 *)object_room;
    const BYTE8 *sid = (const BYTE8 *)users_sid;
    DWORD guids = ((present & 1) ? 16u : 0u) + ((present & 2) ? 16u : 0u);
    DWORD sid_size = 8u + 4u * sid[1];
    DWORD size = 12 + guids + sid_size;
    DWORD i;
    for (i = 0; i < 64; i++) {
        object_room[i] = 0;
    }
    acl[0] = 4;
    *(WORD16 *)(acl + 2) = (WORD16)sizeof object_room;
    *(WORD16 *)(acl + 4) = 1;
    acl[8] = type;
    acl[9] = flags;
    *(WORD16 *)(acl + 10) = (WORD16)size;
    *(DWORD *)(acl + 12) = mask;
    *(DWORD *)(acl + 16) = present;
    for (i = 0; i < guids; i++) {
        acl[20 + i] = (BYTE8)(0xA0 + i);
    }
    for (i = 0; i < sid_size; i++) {
        acl[20 + guids + i] = sid[i];
    }
}

static void put_object_acl(const char *label, DWORD count, const ENTRY_ *entries, const void *old) {
    void *out = (void *)UNSET;
    DWORD result = SetEntriesInAclW(count, entries, old, &out);
    put(label);
    put(" result=");
    put_hex(result);
    if (result == 0 && out != 0) {
        put(" bytes=");
        put_bytes(out, *(const WORD16 *)((const BYTE8 *)out + 2) < 96 ? *(const WORD16 *)((const BYTE8 *)out + 2) : 96);
        put(" size=");
        put_hex(*(const WORD16 *)((const BYTE8 *)out + 2));
        LocalFree(out);
    }
    put("\r\n");
}

static void objects(void) {
    static OBJECTS_ with;
    static NAMED_OBJECTS_ named_objects;
    static const unsigned short EVERYONE[] = {'E', 'v', 'e', 'r', 'y', 'o', 'n', 'e', 0};
    ENTRY_ made;
    DWORD present;
    DWORD mode;
    DWORD i;
    for (i = 0; i < 4; i++) {
        with.type[i] = 0x11111111u * (i + 1);
        with.inherited[i] = 0x01010101u * (i + 5);
    }
    with.sid = users_sid;
    for (present = 0; present <= 3; present++) {
        with.present = present;
        made = make_entry(0x1, 1, 0, &with);
        made.trustee.form = 3;
        put_hex(present);
        put_object_acl(" objects.grant", 1, &made, 0);
        made.mode = 3;
        put_hex(present);
        put_object_acl(" objects.deny", 1, &made, 0);
        made.mode = 5;
        put_hex(present);
        put_object_acl(" objects.audit", 1, &made, 0);
    }
    named_objects.name = EVERYONE;
    made = make_entry(0x1, 1, 0, &named_objects);
    made.trustee.form = 4;
    put_object_acl("objects.name", 1, &made, 0);
    for (present = 0; present <= 1; present++) {
        for (mode = 1; mode <= 4; mode++) {
            build_object(5, 0, 4, present);
            made = make_entry(0x1, mode, 0, users_sid);
            put_hex(present);
            put(" ");
            put(MODE_LABELS[mode]);
            put_object_acl(" old.object.allow", 1, &made, object_room);
            build_object(6, 0, 4, present);
            put_hex(present);
            put(" ");
            put(MODE_LABELS[mode]);
            put_object_acl(" old.object.deny", 1, &made, object_room);
            with.present = present;
            made = make_entry(0x2, mode, 0, &with);
            made.trustee.form = 3;
            build_object(5, 0, 4, present);
            put_hex(present);
            put(" ");
            put(MODE_LABELS[mode]);
            put_object_acl(" same.object.allow", 1, &made, object_room);
        }
    }
    build_object(7, 0x40, 4, 0);
    made = make_entry(0x1, 4, 0, users_sid);
    put_object_acl("old.object.audit.revoke", 1, &made, object_room);
    made.mode = 5;
    put_object_acl("old.object.audit.success", 1, &made, object_room);
}

static DWORD large_room[16384];

static void edges(void) {
    static const SHAPE_ EMPTY_DENY = {"deny.zero", 2, 2, {{1, 0, 0, 0}, {0, 0, 0, 0}}};
    static const SHAPE_ CALLBACK_DENY = {"callback.deny", 2, 2, {{0, 0, 4, 0}, {10, 0, 8, 0}}};
    static const SHAPE_ CALLBACK_ALLOW = {"callback.allow", 2, 2, {{9, 0, 4, 0}, {1, 0, 8, 0}}};
    ENTRY_ made;
    DWORD i;
    DWORD mode;
    for (mode = 1; mode <= 4; mode++) {
        build(&EMPTY_DENY);
        put("deny.zero ");
        one("", mode, 0, shape_room);
        build(&CALLBACK_DENY);
        put("callback.deny ");
        one("", mode, 0, shape_room);
        build(&CALLBACK_ALLOW);
        put("callback.allow ");
        one("", mode, 0, shape_room);
    }
    build(&SHAPES[0]);
    for (i = 0; i < 64; i++) {
        large_room[i] = shape_room[i];
    }
    made = make_entry(0x1, 1, 0, everyone_sid);
    *(WORD16 *)((BYTE8 *)large_room + 2) = 0xFFE8;
    call("size.fits", 1, 1, &made, large_room);
    *(WORD16 *)((BYTE8 *)large_room + 2) = 0xFFF0;
    call("size.past", 1, 1, &made, large_room);
    made.trustee.multiple = &made;
    call("multiple.pointer", 1, 1, &made, 0);
}

/* 型の無いオブジェクトの項目 (mask 4) と素の項目を混ぜた一覧。 */
static void build_mixed_object(BYTE8 first_type, DWORD first_mask, BYTE8 second_type, DWORD second_mask) {
    BYTE8 *acl = (BYTE8 *)object_room;
    const BYTE8 *sid = (const BYTE8 *)users_sid;
    DWORD sid_size = 8u + 4u * sid[1];
    DWORD at = 8;
    DWORD i;
    DWORD each;
    for (i = 0; i < 64; i++) {
        object_room[i] = 0;
    }
    for (each = 0; each < 2; each++) {
        BYTE8 type = each == 0 ? first_type : second_type;
        DWORD head = type >= 5 && type <= 8 ? 12u : 8u;
        acl[at] = type;
        *(WORD16 *)(acl + at + 2) = (WORD16)(head + sid_size);
        *(DWORD *)(acl + at + 4) = each == 0 ? first_mask : second_mask;
        for (i = 0; i < sid_size; i++) {
            acl[at + head + i] = sid[i];
        }
        at += head + sid_size;
    }
    acl[0] = 4;
    *(WORD16 *)(acl + 2) = (WORD16)sizeof object_room;
    *(WORD16 *)(acl + 4) = 2;
}

static void mixed_objects(void) {
    static OBJECTS_ with;
    static NAMED_OBJECTS_ named_objects;
    static const unsigned short EVERYONE[] = {'E', 'v', 'e', 'r', 'y', 'o', 'n', 'e', 0};
    static const unsigned short TYPE_NAME[] = {'u', 's', 'e', 'r', 0};
    static const BYTE8 SETS[][2] = {{0, 1}, {5, 6}, {5, 1}, {6, 0}, {0, 6}, {7, 5}};
    ENTRY_ made;
    DWORD i;
    DWORD mode;
    with.sid = users_sid;
    for (i = 0; i < sizeof SETS / sizeof SETS[0]; i++) {
        for (mode = 1; mode <= 4; mode++) {
            build_mixed_object(SETS[i][0], 0x4, SETS[i][1], 0x21);
            made = make_entry(0x1, mode, 0, users_sid);
            put_hex(SETS[i][0]);
            put_hex(SETS[i][1]);
            put(" plain ");
            put(MODE_LABELS[mode]);
            put_object_acl("", 1, &made, object_room);
            with.present = 0;
            made = make_entry(0x1, mode, 0, &with);
            made.trustee.form = 3;
            put_hex(SETS[i][0]);
            put_hex(SETS[i][1]);
            put(" object ");
            put(MODE_LABELS[mode]);
            put_object_acl("", 1, &made, object_room);
        }
    }
    with.present = 1;
    for (i = 0; i < 4; i++) {
        with.type[i] = 0xA3A2A1A0u + 0x04040404u * i;
    }
    for (mode = 1; mode <= 4; mode++) {
        build_object(5, 0, 4, 1);
        made = make_entry(0x2, mode, 0, &with);
        made.trustee.form = 3;
        put(MODE_LABELS[mode]);
        put_object_acl(" same.guid", 1, &made, object_room);
    }
    with.present = 4;
    made = make_entry(0x1, 1, 0, &with);
    made.trustee.form = 3;
    put_object_acl("present.4", 1, &made, 0);
    with.present = 7;
    put_object_acl("present.7", 1, &made, 0);
    with.present = 0;
    with.sid = broken_room;
    put_object_acl("objects.sid.broken", 1, &made, 0);
    named_objects.name = EVERYONE;
    named_objects.type_name = TYPE_NAME;
    named_objects.present = 1;
    made = make_entry(0x1, 1, 0, &named_objects);
    made.trustee.form = 4;
    put_object_acl("name.type", 1, &made, 0);
    named_objects.present = 0;
    put_object_acl("name.type.absent", 1, &made, 0);
    named_objects.present = 2;
    named_objects.type_name = 0;
    named_objects.inherited_name = TYPE_NAME;
    put_object_acl("name.inherited", 1, &made, 0);
    named_objects.present = 1;
    named_objects.type_name = 0;
    named_objects.inherited_name = 0;
    put_object_acl("name.type.null", 1, &made, 0);
    named_objects.present = 3;
    put_object_acl("name.both.null", 1, &made, 0);
    for (mode = 1; mode <= 4; mode++) {
        static const SHAPE_ ZERO_OTHER = {"zero.other", 2, 3, {{1, 0, 0, 1}, {0, 0, 0, 1}, {0, 0x10, 0, 1}}};
        build(&ZERO_OTHER);
        put("zero.other ");
        one("", mode, 0, shape_room);
        if (mode == 1) {
            call("zero.other count.0", 1, 0, 0, shape_room);
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("setacl: start\r\n");
    prepare();
    modes();
    sequences();
    trustees();
    shapes();
    flags();
    audits();
    more();
    orders();
    objects();
    edges();
    mixed_objects();
    put("setacl: end\r\n");
    ExitProcess(42);
}
