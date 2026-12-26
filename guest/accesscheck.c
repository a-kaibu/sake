/*
 * アクセスの判定 (advapi32 の AccessCheck・MapGenericMask・AreAllAccessesGranted・AreAnyAccessesGranted)。
 *
 * 断る順、特権の組の大きさ、DACL の無いと空、許可と拒みの順、所有者の権利、MAXIMUM_ALLOWED、トークンに入る SID を書く。
 * SID そのものは入れた機械で違うので書かない。
 */
#include "out.h"

IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI DuplicateToken(HANDLE token, DWORD level, HANDLE *duplicate);
IMPORT BOOL WINAPI DuplicateTokenEx(HANDLE token, DWORD access, void *attributes, DWORD level, DWORD kind, HANDLE *duplicate);
IMPORT BOOL WINAPI InitializeAcl(void *acl, DWORD size, DWORD revision);
IMPORT BOOL WINAPI AddAccessAllowedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, const void *sid);
IMPORT BOOL WINAPI AddAccessDeniedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, const void *sid);
IMPORT BOOL WINAPI InitializeSecurityDescriptor(void *descriptor, DWORD revision);
IMPORT BOOL WINAPI SetSecurityDescriptorOwner(void *descriptor, const void *sid, BOOL defaulted);
IMPORT BOOL WINAPI SetSecurityDescriptorGroup(void *descriptor, const void *sid, BOOL defaulted);
IMPORT BOOL WINAPI SetSecurityDescriptorDacl(void *descriptor, BOOL present, void *acl, BOOL defaulted);
IMPORT BOOL WINAPI GetUserNameA(char *name, DWORD *size);
IMPORT BOOL WINAPI LookupAccountNameA(const char *system, const char *name, void *sid, DWORD *sid_size, char *domain, DWORD *domain_size, DWORD *use);
IMPORT BOOL WINAPI AccessCheck(const void *descriptor, HANDLE token, DWORD desired, const DWORD *mapping, DWORD *privileges, DWORD *length, DWORD *granted, BOOL *status);
IMPORT void WINAPI MapGenericMask(DWORD *mask, const DWORD *mapping);
IMPORT BOOL WINAPI AreAllAccessesGranted(DWORD granted, DWORD desired);
IMPORT BOOL WINAPI AreAnyAccessesGranted(DWORD granted, DWORD desired);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI CreateEventA(void *attributes, BOOL manual, BOOL state, const char *name);

#define MARK 1234u
#define FILL 0xCDCDCDCDu
#define ALLOWED 0x02000000u

/* SID のバイト (部分は 2 個まで)。 */
typedef struct {
    unsigned char revision, count, authority[6];
    DWORD parts[2];
} Sid;

typedef struct {
    const char *name;
    Sid sid;
} Known;

static const Known KNOWN[] = {
    {"null", {1, 1, {0, 0, 0, 0, 0, 0}, {0, 0}}},
    {"everyone", {1, 1, {0, 0, 0, 0, 0, 1}, {0, 0}}},
    {"local", {1, 1, {0, 0, 0, 0, 0, 2}, {0, 0}}},
    {"consolelogon", {1, 1, {0, 0, 0, 0, 0, 2}, {1, 0}}},
    {"creatorowner", {1, 1, {0, 0, 0, 0, 0, 3}, {0, 0}}},
    {"ownerrights", {1, 1, {0, 0, 0, 0, 0, 3}, {4, 0}}},
    {"network", {1, 1, {0, 0, 0, 0, 0, 5}, {2, 0}}},
    {"batch", {1, 1, {0, 0, 0, 0, 0, 5}, {3, 0}}},
    {"interactive", {1, 1, {0, 0, 0, 0, 0, 5}, {4, 0}}},
    {"service", {1, 1, {0, 0, 0, 0, 0, 5}, {6, 0}}},
    {"anonymous", {1, 1, {0, 0, 0, 0, 0, 5}, {7, 0}}},
    {"authenticated", {1, 1, {0, 0, 0, 0, 0, 5}, {11, 0}}},
    {"restricted", {1, 1, {0, 0, 0, 0, 0, 5}, {12, 0}}},
    {"terminal", {1, 1, {0, 0, 0, 0, 0, 5}, {14, 0}}},
    {"organization", {1, 1, {0, 0, 0, 0, 0, 5}, {15, 0}}},
    {"system", {1, 1, {0, 0, 0, 0, 0, 5}, {18, 0}}},
    {"admins", {1, 2, {0, 0, 0, 0, 0, 5}, {32, 544}}},
    {"users", {1, 2, {0, 0, 0, 0, 0, 5}, {32, 545}}},
    {"power", {1, 2, {0, 0, 0, 0, 0, 5}, {32, 547}}},
    {"localaccount", {1, 1, {0, 0, 0, 0, 0, 5}, {113, 0}}},
    {"localadmin", {1, 1, {0, 0, 0, 0, 0, 5}, {114, 0}}},
    {"ntlm", {1, 2, {0, 0, 0, 0, 0, 5}, {64, 10}}},
    {"medium", {1, 1, {0, 0, 0, 0, 0, 16}, {0x2000, 0}}},
};

#define KNOWNS (sizeof(KNOWN) / sizeof(KNOWN[0]))

static const Sid EVERYONE = {1, 1, {0, 0, 0, 0, 0, 1}, {0, 0}};
static const Sid STRANGER = {1, 2, {0, 0, 0, 0, 0, 5}, {21, 7}};
static const Sid ADMINS = {1, 2, {0, 0, 0, 0, 0, 5}, {32, 544}};
static const Sid OWNER_RIGHTS = {1, 1, {0, 0, 0, 0, 0, 3}, {4, 0}};

/* ファイルの GENERIC_MAPPING。 */
static const DWORD MAPPING[4] = {0x00120089u, 0x00120116u, 0x001200A0u, 0x001F01FFu};

static DWORD user_storage[20];
static HANDLE impersonation;

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 記述子。owner と group と DACL は呼ぶ側が決める。 */
static DWORD descriptor[10];
static DWORD list[128];

static void build(const void *owner, const void *group, BOOL present, void *acl) {
    InitializeSecurityDescriptor(descriptor, 1);
    if (owner)
        SetSecurityDescriptorOwner(descriptor, owner, FALSE);
    if (group)
        SetSecurityDescriptorGroup(descriptor, group, FALSE);
    SetSecurityDescriptorDacl(descriptor, present, acl, FALSE);
}

static void empty(void) {
    InitializeAcl(list, sizeof(list), 2);
}

static void allow(DWORD flags, DWORD mask, const void *sid) {
    AddAccessAllowedAceEx(list, 2, flags, mask, sid);
}

static void deny(DWORD flags, DWORD mask, const void *sid) {
    AddAccessDeniedAceEx(list, 2, flags, mask, sid);
}

/* 一度問うて、戻り値・エラー・与えた権利・成否・特権の組を書く。 */
static void ask_with(const char *name, const void *sd, HANDLE token, DWORD desired, DWORD size) {
    DWORD privileges[16];
    DWORD length = size, granted = FILL, status = FILL;
    BOOL got;
    int i;
    for (i = 0; i < 16; i++)
        privileges[i] = FILL;
    SetLastError(MARK);
    got = AccessCheck(sd, token, desired, MAPPING, privileges, &length, &granted, (BOOL *)&status);
    {
        DWORD error = GetLastError();
        put(name);
        field("returned", (DWORD)got);
        field("error", error);
    }
    field("granted", granted);
    field("status", status);
    field("length", length);
    field("count", privileges[0]);
    field("control", privileges[1]);
    field("next", privileges[2]);
    put("\r\n");
}

static void ask(const char *name, DWORD desired) {
    ask_with(name, descriptor, impersonation, desired, 64);
}

static void errors(const void *user) {
    HANDLE process = 0, primary = 0, only = 0, identification = 0, anonymous = 0;
    HANDLE event = CreateEventA(0, TRUE, FALSE, 0);
    DWORD sizes[6] = {0, 4, 8, 11, 12, 20};
    static const char *const SIZES[6] = {"size.0", "size.4", "size.8", "size.11", "size.12", "size.20"};
    int i;
    OpenProcessToken(GetCurrentProcess(), 0x000Au, &process);
    OpenProcessToken(GetCurrentProcess(), 0x0008u, &primary);
    DuplicateTokenEx(process, 0x0004u, 0, 2, 2, &only);
    DuplicateTokenEx(process, 0x000Cu, 0, 1, 2, &identification);
    DuplicateTokenEx(process, 0x000Cu, 0, 0, 2, &anonymous);
    build(user, user, TRUE, 0);
    ask_with("primary", descriptor, primary, 1, 64);
    ask_with("noquery", descriptor, only, 1, 64);
    ask_with("zero.token", descriptor, 0, 1, 64);
    ask_with("event", descriptor, event, 1, 64);
    ask_with("identification", descriptor, identification, 1, 64);
    ask_with("anonymous", descriptor, anonymous, 1, 64);
    ask_with("generic", descriptor, impersonation, 0x80000000u, 64);
    ask_with("generic.all", descriptor, impersonation, 0x10000000u, 64);
    ask_with("generic.primary", descriptor, primary, 0x80000000u, 64);
    for (i = 0; i < 6; i++)
        ask_with(SIZES[i], descriptor, impersonation, 1, sizes[i]);
    ask_with("size.generic", descriptor, impersonation, 0x80000000u, 0);
    ask_with("size.primary", descriptor, primary, 1, 0);
    build(0, user, TRUE, 0);
    ask("noowner", 1);
    ask_with("noowner.generic", descriptor, impersonation, 0x80000000u, 64);
    ask_with("noowner.primary", descriptor, primary, 1, 64);
    build(user, 0, TRUE, 0);
    ask("nogroup", 1);
    build(user, user, TRUE, 0);
    ((unsigned char *)descriptor)[0] = 2;
    ask("revision", 1);
    build(user, user, TRUE, 0);
    ask("security", 0x01000000u);
    ask("security.allowed", 0x01000000u | ALLOWED);
    ask("security.one", 0x01000001u);
}

static void walks(const void *user) {
    build(user, user, FALSE, 0);
    ask("absent", 0x001F01FFu);
    ask("absent.allowed", ALLOWED);
    ask("absent.zero", 0);
    build(user, user, TRUE, 0);
    ask("null", 0x001F01FFu);
    ask("null.allowed", ALLOWED);
    ask("null.allowed.more", ALLOWED | 0x00000001u);
    ask("null.high", 0x0FE00000u);
    empty();
    build(user, user, TRUE, list);
    ask("empty.owner", 0x00060000u);
    ask("empty.owner.allowed", ALLOWED);
    ask("empty.owner.data", 0x00020001u);
    build(&STRANGER, user, TRUE, list);
    ask("empty.stranger", 0x00020000u);
    ask("empty.stranger.allowed", ALLOWED);
    ask("empty.stranger.zero", 0);
    empty();
    allow(0, 0x00000003u, &EVERYONE);
    build(&STRANGER, user, TRUE, list);
    ask("allow.exact", 3);
    ask("allow.part", 1);
    ask("allow.more", 7);
    ask("allow.zero", 0);
    ask("allow.allowed", ALLOWED);
    ask("allow.allowed.ok", ALLOWED | 1);
    ask("allow.allowed.no", ALLOWED | 4);
    empty();
    allow(0, 3, &EVERYONE);
    allow(0, 4, &EVERYONE);
    build(&STRANGER, user, TRUE, list);
    ask("allow.sum", 7);
    empty();
    deny(0, 1, &EVERYONE);
    allow(0, 3, &EVERYONE);
    build(&STRANGER, user, TRUE, list);
    ask("deny.first", 1);
    ask("deny.first.other", 2);
    ask("deny.first.both", 3);
    ask("deny.first.allowed", ALLOWED);
    empty();
    allow(0, 3, &EVERYONE);
    deny(0, 1, &EVERYONE);
    build(&STRANGER, user, TRUE, list);
    ask("deny.after", 1);
    ask("deny.after.allowed", ALLOWED);
    empty();
    allow(0, 1, &EVERYONE);
    deny(0, 2, &EVERYONE);
    allow(0, 2, &EVERYONE);
    build(&STRANGER, user, TRUE, list);
    ask("deny.between", 3);
    ask("deny.between.allowed", ALLOWED);
    empty();
    deny(0, 0x00060000u, &EVERYONE);
    build(user, user, TRUE, list);
    ask("owner.denied", 0x00020000u);
    ask("owner.denied.allowed", ALLOWED);
    empty();
    allow(0, 1, &OWNER_RIGHTS);
    build(user, user, TRUE, list);
    ask("rights.owner", 1);
    ask("rights.owner.control", 0x00020000u);
    ask("rights.owner.allowed", ALLOWED);
    build(&STRANGER, user, TRUE, list);
    ask("rights.stranger", 1);
    empty();
    deny(0, 1, &OWNER_RIGHTS);
    allow(0, 3, &EVERYONE);
    build(user, user, TRUE, list);
    ask("rights.deny", ALLOWED);
    empty();
    allow(0x08, 3, &EVERYONE);
    build(&STRANGER, user, TRUE, list);
    ask("inheritonly", 1);
    empty();
    allow(0x0B, 3, &EVERYONE);
    allow(0x03, 4, &EVERYONE);
    build(&STRANGER, user, TRUE, list);
    ask("inherit.flags", ALLOWED);
    empty();
    allow(0, 0x80000000u, &EVERYONE);
    build(&STRANGER, user, TRUE, list);
    ask("ace.generic", 0x00000001u);
    ask("ace.generic.allowed", ALLOWED);
    empty();
    allow(0, 0x01000000u | ALLOWED | 1, &EVERYONE);
    build(&STRANGER, user, TRUE, list);
    ask("ace.reserved", ALLOWED);
    empty();
    allow(0, 0x001F01FFu, &STRANGER);
    build(user, user, TRUE, list);
    ask("stranger.ace", ALLOWED);
    ask("stranger.ace.one", 1);
    empty();
    allow(0, 1, user);
    build(&STRANGER, user, TRUE, list);
    ask("user.ace", ALLOWED);
    empty();
    allow(0, 1, &EVERYONE);
    build(&STRANGER, &ADMINS, TRUE, list);
    ask("group.admins", ALLOWED);
    build(&EVERYONE, user, TRUE, list);
    ask("owner.everyone", ALLOWED);
}

/* それぞれの SID に、許可と拒みがどう効くか。 */
static void members(const void *user) {
    DWORD i;
    for (i = 0; i < KNOWNS; i++) {
        empty();
        allow(0, 1, &KNOWN[i].sid);
        build(&STRANGER, user, TRUE, list);
        put(KNOWN[i].name);
        ask(".allow", ALLOWED);
        empty();
        deny(0, 1, &KNOWN[i].sid);
        allow(0, 3, &EVERYONE);
        build(&STRANGER, user, TRUE, list);
        put(KNOWN[i].name);
        ask(".deny", ALLOWED);
    }
}

/* 予約の旗、引数の番地、失敗が重なる順、自己相対の記述子。 */
static void more(const void *user) {
    static const DWORD RESERVED[9] = {0x00100000u, 0x00200000u, 0x00800000u, 0x04000000u, 0x08000000u, 0x0C000000u,
                                      ALLOWED | 0x00200000u, ALLOWED | 0x04000000u, ALLOWED | 0x0000FE00u};
    static const char *const NAMES[9] = {"bit20", "bit21", "bit23", "bit26", "bit27", "bit26.27", "allowed.bit21", "allowed.bit26", "allowed.specific"};
    static DWORD relative[64];
    HANDLE process = 0, primary = 0, only = 0;
    HANDLE event = CreateEventA(0, TRUE, FALSE, 0);
    DWORD privileges[16], length = 64, granted = FILL, status = FILL;
    BOOL got;
    int i;
    OpenProcessToken(GetCurrentProcess(), 0x000Au, &process);
    OpenProcessToken(GetCurrentProcess(), 0x0008u, &primary);
    DuplicateTokenEx(process, 0x0004u, 0, 2, 2, &only);
    build(user, user, TRUE, 0);
    for (i = 0; i < 9; i++) {
        put("null.");
        ask(NAMES[i], RESERVED[i]);
    }
    empty();
    allow(0, 3, &EVERYONE);
    build(user, user, TRUE, list);
    for (i = 0; i < 9; i++) {
        put("list.");
        ask(NAMES[i], RESERVED[i]);
    }
    ask_with("primary.size.4", descriptor, primary, 1, 4);
    ask_with("primary.size.8", descriptor, primary, 1, 8);
    ask_with("primary.size.20", descriptor, primary, 1, 20);
    ask_with("noquery.size.0", descriptor, only, 1, 0);
    ask_with("noquery.generic", descriptor, only, 0x80000000u, 64);
    ask_with("event.generic", descriptor, event, 0x80000000u, 64);
    ask_with("zero.generic", descriptor, 0, 0x80000000u, 64);
    ask_with("security.primary", descriptor, primary, 0x01000000u, 64);
    ask_with("security.size", descriptor, impersonation, 0x01000000u, 0);
    build(0, user, TRUE, list);
    ask_with("noowner.size", descriptor, impersonation, 1, 0);
    ask_with("noowner.security", descriptor, impersonation, 0x01000000u, 64);
    /* 自己相対: 所有者と組は利用者、DACL は今の一覧。 */
    empty();
    allow(0, 3, &EVERYONE);
    {
        const unsigned char *sid = (const unsigned char *)user;
        unsigned char *to = (unsigned char *)relative;
        DWORD size = 8u + 4u * sid[1], acl = *(const unsigned short *)((const unsigned char *)list + 2);
        DWORD j;
        relative[0] = 0x80040001u;
        relative[1] = 20;
        relative[2] = 20 + size;
        relative[3] = 0;
        relative[4] = 20 + 2 * size;
        for (j = 0; j < size; j++)
            to[20 + j] = to[20 + size + j] = sid[j];
        for (j = 0; j < 128 && j < acl; j++)
            to[20 + 2 * size + j] = ((const unsigned char *)list)[j];
    }
    ask_with("relative", relative, impersonation, ALLOWED, 64);
    build(user, user, TRUE, list);
    for (i = 0; i < 16; i++)
        privileges[i] = FILL;
#define POINTERS(name, sd, mapping, set, size, out, state)                                       \
    do {                                                                                         \
        DWORD error;                                                                             \
        length = 64;                                                                             \
        granted = status = FILL;                                                                 \
        SetLastError(MARK);                                                                      \
        got = AccessCheck(sd, impersonation, 1, mapping, set, size, out, (BOOL *)(state));       \
        error = GetLastError();                                                                  \
        put(name);                                                                               \
        field("returned", (DWORD)got);                                                           \
        field("error", error);                                                                   \
        field("granted", granted);                                                               \
        field("status", status);                                                                 \
        field("length", length);                                                                 \
        put("\r\n");                                                                             \
    } while (0)
    POINTERS("sd.null", 0, MAPPING, privileges, &length, &granted, &status);
    POINTERS("sd.bad", (const void *)0x1000u, MAPPING, privileges, &length, &granted, &status);
    POINTERS("mapping.null", descriptor, 0, privileges, &length, &granted, &status);
    POINTERS("set.null", descriptor, MAPPING, 0, &length, &granted, &status);
    POINTERS("set.bad", descriptor, MAPPING, (DWORD *)0x1000u, &length, &granted, &status);
    POINTERS("size.null", descriptor, MAPPING, privileges, 0, &granted, &status);
    POINTERS("size.bad", descriptor, MAPPING, privileges, (DWORD *)0x1000u, &granted, &status);
    POINTERS("granted.null", descriptor, MAPPING, privileges, &length, 0, &status);
#undef POINTERS
}

static void masks(void) {
    static const DWORD GIVEN[8] = {0, 0x80000000u, 0x40000000u, 0x20000000u, 0x10000000u, 0xF0000000u, 0x0FFFFFFFu, 0x82000001u};
    static const DWORD PAIRS[6][2] = {{0, 0}, {1, 0}, {3, 1}, {1, 3}, {4, 3}, {0x80000000u, 0x00000001u}};
    int i;
    for (i = 0; i < 8; i++) {
        DWORD mask = GIVEN[i];
        SetLastError(MARK);
        MapGenericMask(&mask, MAPPING);
        line("map", mask);
        line("map.error", GetLastError());
    }
    {
        /* 総称の旗が無ければ写像を読まない。戻り値の無い関数なので、旗と最後のエラーだけを書く。 */
        DWORD mask = 5;
        SetLastError(MARK);
        MapGenericMask(&mask, 0);
        line("map.plain.null", mask);
        line("map.plain.null.error", GetLastError());
    }
    for (i = 0; i < 6; i++) {
        SetLastError(MARK);
        line("all", (DWORD)AreAllAccessesGranted(PAIRS[i][0], PAIRS[i][1]));
        line("any", (DWORD)AreAnyAccessesGranted(PAIRS[i][0], PAIRS[i][1]));
        line("are.error", GetLastError());
    }
}

void entry(void) {
    HANDLE process = 0;
    char name[64], domain[64];
    DWORD name_size = sizeof(name), sid_size = sizeof(user_storage), domain_size = sizeof(domain), use = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("accesscheck: start\r\n");
    GetUserNameA(name, &name_size);
    line("user", (DWORD)LookupAccountNameA(0, name, user_storage, &sid_size, domain, &domain_size, &use));
    OpenProcessToken(GetCurrentProcess(), 0x000Au, &process);
    line("duplicate", (DWORD)DuplicateToken(process, 2, &impersonation));
    errors(user_storage);
    walks(user_storage);
    members(user_storage);
    masks();
    more(user_storage);
    put("accesscheck: end\r\n");
    ExitProcess(42);
}
