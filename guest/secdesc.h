/*
 * セキュリティ記述子を読み書きするゲストが共有する部品: SID の名前、DACL の組み立て、記述子の中身の出力。
 */
#include "out.h"

IMPORT DWORD WINAPI GetNamedSecurityInfoA(const char *name, DWORD type, DWORD info, void **owner, void **group, void **dacl, void **sacl, void **sd);
IMPORT BOOL WINAPI GetUserNameA(char *name, DWORD *size);
IMPORT BOOL WINAPI LookupAccountNameA(const char *system, const char *name, void *sid, DWORD *sid_size, char *domain, DWORD *domain_size, DWORD *use);
IMPORT BOOL WINAPI InitializeAcl(void *acl, DWORD size, DWORD revision);
IMPORT BOOL WINAPI AddAccessAllowedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, const void *sid);
IMPORT BOOL WINAPI AddAccessDeniedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, const void *sid);
IMPORT void *WINAPI LocalFree(void *block);

#define MARK 1234u
#define FILL ((void *)0xCDCDCDCDu)

#define FILE_OBJECT 1u
#define OWNER 1u
#define GROUP 2u
#define DACL 4u
#define SACL 8u
#define LABEL 0x10u
#define PROTECTED 0x80000000u
#define UNPROTECTED 0x20000000u

#define OI 1u
#define CI 2u
#define NP 4u
#define IO 8u
#define INHERITED 0x10u

/* SID のバイト (部分は 5 個まで)。 */
typedef struct {
    unsigned char revision, count, authority[6];
    DWORD parts[5];
} Sid;

typedef struct {
    const char *name;
    Sid sid;
} Known;

static const Known KNOWN[] = {
    {"everyone", {1, 1, {0, 0, 0, 0, 0, 1}, {0}}},
    {"creatorowner", {1, 1, {0, 0, 0, 0, 0, 3}, {0}}},
    {"creatorgroup", {1, 1, {0, 0, 0, 0, 0, 3}, {1}}},
    {"ownerrights", {1, 1, {0, 0, 0, 0, 0, 3}, {4}}},
    {"authenticated", {1, 1, {0, 0, 0, 0, 0, 5}, {11}}},
    {"system", {1, 1, {0, 0, 0, 0, 0, 5}, {18}}},
    {"admins", {1, 2, {0, 0, 0, 0, 0, 5}, {32, 544}}},
    {"users", {1, 2, {0, 0, 0, 0, 0, 5}, {32, 545}}},
    {"stranger", {1, 2, {0, 0, 0, 0, 0, 5}, {21, 7}}},
};

#define EVERYONE (&KNOWN[0].sid)
#define CREATOR_OWNER (&KNOWN[1].sid)
#define CREATOR_GROUP (&KNOWN[2].sid)
#define OWNER_RIGHTS (&KNOWN[3].sid)
#define AUTHENTICATED (&KNOWN[4].sid)
#define SYSTEM_SID (&KNOWN[5].sid)
#define ADMINS (&KNOWN[6].sid)
#define USERS (&KNOWN[7].sid)
#define STRANGER (&KNOWN[8].sid)

static DWORD user_storage[20];
static const Sid *user;
static DWORD list[256];

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static int same(const Sid *a, const Sid *b) {
    const unsigned char *x = (const unsigned char *)a, *y = (const unsigned char *)b;
    DWORD i, size = 8u + 4u * a->count;
    for (i = 0; i < size; i++)
        if (x[i] != y[i])
            return 0;
    return 1;
}

/* SID を名前で書く。入れた機械で違う値は書かない。 */
static void who(const Sid *sid) {
    DWORD i;
    if (same(sid, user)) {
        put("user");
        return;
    }
    for (i = 0; i < sizeof(KNOWN) / sizeof(KNOWN[0]); i++)
        if (same(sid, &KNOWN[i].sid)) {
            put(KNOWN[i].name);
            return;
        }
    if (sid->count == 5 && sid->parts[0] == 21 && sid->parts[4] == 513)
        put("none");
    else
        put("other");
}

static void empty(void) {
    InitializeAcl(list, sizeof(list), 2);
}

static void allow(DWORD flags, DWORD mask, const Sid *sid) {
    AddAccessAllowedAceEx(list, 2, flags, mask, sid);
}

static void dacl_of(const unsigned char *acl) {
    DWORD i, count = acl[4] | (acl[5] << 8);
    const unsigned char *ace = acl + 8;
    field("revision", acl[0]);
    field("size", acl[2] | (acl[3] << 8));
    field("aces", count);
    put("\r\n");
    for (i = 0; i < count; i++) {
        put("  ace");
        field("type", ace[0]);
        field("flags", ace[1]);
        field("mask", *(const DWORD *)(ace + 4));
        put(" ");
        who((const Sid *)(ace + 8));
        put("\r\n");
        ace += ace[2] | (ace[3] << 8);
    }
}

/* `user` を今の利用者の SID にする。結果は LookupAccountNameA の答え。 */
static BOOL find_user(void) {
    char name[64], domain[64];
    DWORD name_size = sizeof(name), sid_size = sizeof(user_storage), domain_size = sizeof(domain), use = 0;
    BOOL found;
    GetUserNameA(name, &name_size);
    found = LookupAccountNameA(0, name, user_storage, &sid_size, domain, &domain_size, &use);
    user = (const Sid *)user_storage;
    return found;
}

/* 記述子の制御の語と中の位置、所有者、組、DACL を書いて `sd` を返す。 */
static void described(const void *owner, const void *group, const unsigned char *dacl, void *sd) {
    const unsigned char *bytes = sd;
    field("control", bytes[2] | (bytes[3] << 8));
    field("owner.at", *(const DWORD *)(bytes + 4));
    field("group.at", *(const DWORD *)(bytes + 8));
    field("dacl.at", *(const DWORD *)(bytes + 16));
    put(" owner=");
    who(owner);
    put(" group=");
    who(group);
    if (dacl)
        dacl_of(dacl);
    else
        put(" dacl=null\r\n");
    LocalFree(sd);
}

/* 名前で引いて、記述子の中身を書く。 */
static void dump(const char *label, const char *name) {
    void *owner = 0, *group = 0, *dacl = 0, *sd = 0;
    DWORD got = GetNamedSecurityInfoA(name, FILE_OBJECT, OWNER | GROUP | DACL, &owner, &group, &dacl, 0, &sd);
    put(label);
    field("got", got);
    if (got != 0) {
        put("\r\n");
        return;
    }
    described(owner, group, dacl, sd);
}

