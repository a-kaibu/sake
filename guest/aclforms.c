/*
 * アクセス制御の一覧の縁の縦断シナリオ (advapi32 の IsValidAcl・InitializeAcl・AddAccessAllowedAce(Ex)・AddAccessDeniedAceEx・
 * AddAce・GetAce・GetAclInformation)。guest/acls.c の続き。
 *
 * - 項目の種類 0〜0x18 を、版 2・3・4 の一覧に、正しい SID・版の壊れた SID・部分の数の大きすぎる SID・小さい項目で置いて確かめる。
 *   物の種類の旗のある項目 (5〜8・0xB〜0xF) は、旗 0〜3 の SID の場所も。
 * - 項目の大きさの端数、一覧の大きさの端数と、InitializeAcl の 0xFFFD・0xFFFE、二つ以上の引数の誤り。
 * - 組になった項目 (4)・方針の項目 (0x13)・属性の項目 (0x12・0x15)・知らない種類の、形と大きさ。
 * - 足す・入れるときに、一覧・版・旗・SID・大きさの誤りを二つずつ重ねて、どのエラーが先か。
 * - GetAce・GetAclInformation に、壊れた一覧と NULL。
 *
 * 大きさ 0 の項目を AddAce に渡すと Windows は並びを進めずに戻らないので、呼ばない。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned char BYTE8;
typedef unsigned short WORD16;

IMPORT BOOL WINAPI InitializeAcl(void *acl, DWORD size, DWORD revision);
IMPORT BOOL WINAPI AddAccessAllowedAce(void *acl, DWORD revision, DWORD mask, const void *sid);
IMPORT BOOL WINAPI AddAccessAllowedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, const void *sid);
IMPORT BOOL WINAPI AddAccessDeniedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, const void *sid);
IMPORT BOOL WINAPI AddAce(void *acl, DWORD revision, DWORD index, const void *list, DWORD bytes);
IMPORT BOOL WINAPI GetAce(const void *acl, DWORD index, void **ace);
IMPORT BOOL WINAPI GetAclInformation(const void *acl, void *information, DWORD bytes, DWORD kind);
IMPORT BOOL WINAPI IsValidAcl(const void *acl);

#define MARK 1234u
#define UNSET 0xCDCDCDCDu

static DWORD acl[64];
static DWORD list[32];
static DWORD users[4];
static DWORD broken[4];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put_value(label, result);
    put_value(" error", error);
}

static void clear(DWORD *room, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        room[i] = 0;
    }
}

static void prepare(void) {
    DWORD i;
    ((BYTE8 *)users)[0] = 1;
    ((BYTE8 *)users)[1] = 2;
    ((BYTE8 *)users)[7] = 5;
    users[2] = 32;
    users[3] = 545;
    for (i = 0; i < 4; i++) {
        broken[i] = users[i];
    }
    ((BYTE8 *)broken)[0] = 2;
}

/* 一つの項目 (種類・大きさ) の一覧を作る。中身は 0 で、`at` のバイトに SID を置く (0 なら置かない)。 */
static void one_ace(BYTE8 revision, BYTE8 type, WORD16 size, DWORD at, const DWORD *sid, DWORD flags) {
    BYTE8 *bytes = (BYTE8 *)acl;
    DWORD i;
    clear(acl, 64);
    bytes[0] = revision;
    ((WORD16 *)acl)[1] = 200;
    ((WORD16 *)acl)[2] = 1;
    bytes[8] = type;
    ((WORD16 *)acl)[5] = size;
    acl[3] = 1;
    if (at == 0) {
        return;
    }
    if (at > 16) {
        acl[4] = flags;
    }
    for (i = 0; i < 16; i++) {
        bytes[at + i] = ((const BYTE8 *)sid)[i];
    }
}

static DWORD valid(void) {
    DWORD result;
    SetLastError(MARK);
    result = (DWORD)IsValidAcl(acl);
    if (GetLastError() != (result ? MARK : 0x538u)) {
        put_value(" other_error", GetLastError());
    }
    return result;
}

/* 種類ごとの答えを、確かめる順の 0 と 1 の並びで書く。 */
static void types(void) {
    static const WORD16 SMALL[] = {0, 4, 8, 12, 16, 20, 24};
    BYTE8 revision;
    DWORD type;
    DWORD i;
    for (revision = 2; revision <= 4; revision++) {
        for (type = 0; type <= 0x18; type++) {
            put_value("type revision", revision);
            put_value(" type", type);
            put(" sid16=");
            one_ace(revision, (BYTE8)type, 24, 16, users, 0);
            put(valid() ? "1" : "0");
            one_ace(revision, (BYTE8)type, 24, 16, broken, 0);
            put(valid() ? "1" : "0");
            put(" sid20=");
            for (i = 0; i < 4; i++) {
                one_ace(revision, (BYTE8)type, 64, 20 + 16 * ((i & 1) + (i >> 1)), users, i);
                put(valid() ? "1" : "0");
                one_ace(revision, (BYTE8)type, 64, 20 + 16 * ((i & 1) + (i >> 1)), broken, i);
                put(valid() ? "1" : "0");
            }
            put(" small=");
            for (i = 0; i < sizeof SMALL / sizeof SMALL[0]; i++) {
                one_ace(revision, (BYTE8)type, SMALL[i], 0, NULL, 0);
                put(valid() ? "1" : "0");
            }
            put("\r\n");
        }
    }
}

/* 項目の `at` のバイト (一覧の先頭から) に SID を置く。 */
static void place(DWORD at, const DWORD *sid) {
    DWORD i;
    for (i = 0; i < 16; i++) {
        ((BYTE8 *)acl)[at + i] = ((const BYTE8 *)sid)[i];
    }
}

static void shapes(void) {
    static const BYTE8 SPECIAL[] = {0x12, 0x13, 0x15};
    static const WORD16 SIZES[] = {24, 28, 32, 40, 64};
    BYTE8 revision;
    DWORD i;
    DWORD k;
    for (revision = 2; revision <= 4; revision++) {
        put_value("compound revision", revision);
        for (i = 0; i < 4; i++) {
            /* 48 バイトの項目: 組の種類 (i)、二つの SID。 */
            one_ace(revision, 4, 44, 20, users, i);
            place(36, users);
            put_value(" kind", i);
            put_value(" both", valid());
            place(36, broken);
            put_value(" second_broken", valid());
            place(36, users);
            place(20, broken);
            put_value(" first_broken", valid());
        }
        one_ace(revision, 4, 28, 20, users, 1);
        put_value(" one_sid", valid());
        one_ace(revision, 4, 40, 20, users, 1);
        place(36, users);
        put_value(" cut", valid());
        one_ace(revision, 4, 48, 20, users, 1);
        place(36, users);
        put_value(" longer", valid());
        put("\r\n");
    }
    for (k = 0; k < sizeof SPECIAL; k++) {
        put_value("special type", SPECIAL[k]);
        for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
            one_ace(2, SPECIAL[k], SIZES[i], 16, users, 0);
            put_value(" size", SIZES[i]);
            put_value(" valid", valid());
        }
        one_ace(2, SPECIAL[k], 20, 16, users, 0);
        ((BYTE8 *)acl)[17] = 1;
        ((BYTE8 *)acl)[23] = 17;
        put_value(" policy", valid());
        ((WORD16 *)acl)[5] = 24;
        put_value(" policy24", valid());
        ((WORD16 *)acl)[5] = 20;
        ((BYTE8 *)acl)[23] = 1;
        acl[6] = 0;
        put_value(" world", valid());
        ((WORD16 *)acl)[5] = 40;
        put_value(" world40", valid());
        put("\r\n");
    }
    put("unknown type");
    for (i = 1; i <= 9; i++) {
        one_ace(2, 0x16, (WORD16)i, 0, NULL, 0);
        put_value(" size", i);
        put_value(" valid", valid());
    }
    one_ace(2, 0x55, 192, 0, NULL, 0);
    put_value(" full", valid());
    one_ace(2, 0x55, 196, 0, NULL, 0);
    put_value(" over", valid());
    put("\r\n");
    SetLastError(MARK);
    answer("unreadable", (DWORD)IsValidAcl((const void *)0x1000u));
    put("\r\n");
}

static void edges(void) {
    static const WORD16 SIZES[] = {24, 25, 26, 27, 28, 191, 192, 193, 196};
    static const DWORD INITIAL[] = {0xFFFC, 0xFFFD, 0xFFFE, 0xFFFF, 7};
    DWORD i;
    put("ace_size");
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        one_ace(2, 0, SIZES[i], 16, users, 0);
        put_value(" size", SIZES[i]);
        put_value(" valid", valid());
    }
    put("\r\nacl_size");
    for (i = 28; i <= 33; i++) {
        one_ace(2, 0, 24, 16, users, 0);
        ((WORD16 *)acl)[1] = (WORD16)i;
        put_value(" size", i);
        put_value(" valid", valid());
    }
    for (i = 0; i <= 12; i++) {
        clear(acl, 4);
        ((BYTE8 *)acl)[0] = 2;
        ((WORD16 *)acl)[1] = (WORD16)i;
        put_value(" empty", i);
        put_value(" valid", valid());
    }
    put("\r\n");
    for (i = 0; i < sizeof INITIAL / sizeof INITIAL[0]; i++) {
        clear(acl, 64);
        SetLastError(MARK);
        put_value("initialize size", INITIAL[i]);
        answer(" revision9", (DWORD)InitializeAcl(acl, INITIAL[i], 9));
        SetLastError(MARK);
        answer(" revision2", (DWORD)InitializeAcl(acl, INITIAL[i], 2));
        put_value(" head", acl[0]);
        put("\r\n");
    }
}

/* 誤りの組: 一覧 (0 正しい、1 版が悪い、2 入る所が無い、3 項目の並びが悪い) を作る。 */
static void broken_list(DWORD kind) {
    clear(acl, 64);
    InitializeAcl(acl, kind == 2 ? 20 : 100, 2);
    if (kind == 1) {
        ((BYTE8 *)acl)[0] = 1;
    }
    if (kind == 3) {
        ((WORD16 *)acl)[2] = 1;
        ((WORD16 *)acl)[5] = 200;
    }
}

static void precedence(void) {
    DWORD kind;
    DWORD i;
    for (kind = 0; kind < 4; kind++) {
        for (i = 0; i < 8; i++) {
            const void *sid = i & 1 ? broken : users;
            DWORD revision = i & 2 ? 5 : 2;
            DWORD flags = i & 4 ? 0x100 : 0;
            put_value("add list", kind);
            put_value(" bits", i);
            broken_list(kind);
            SetLastError(MARK);
            answer(" allowed", (DWORD)AddAccessAllowedAceEx(acl, revision, flags, 1, sid));
            broken_list(kind);
            SetLastError(MARK);
            answer(" denied", (DWORD)AddAccessDeniedAceEx(acl, revision, flags, 1, sid));
            put("\r\n");
        }
    }
    broken_list(0);
    SetLastError(MARK);
    answer("add.null_sid", (DWORD)AddAccessAllowedAce(acl, 2, 1, NULL));
    put("\r\n");
}

static void inserts(void) {
    DWORD kind;
    DWORD i;
    clear(list, 32);
    /* 24 バイトの正しい項目と、SID の壊れた 24 バイトの項目と、大きさの大きすぎる項目。 */
    for (i = 0; i < 3; i++) {
        DWORD *ace = list + 6 * i;
        ((WORD16 *)ace)[1] = 24;
        ace[1] = 1;
        ace[2] = i == 1 ? broken[0] : users[0];
        ace[3] = users[1];
        ace[4] = users[2];
        ace[5] = users[3];
    }
    ((WORD16 *)(list + 12))[1] = 80;
    for (kind = 0; kind < 4; kind++) {
        for (i = 0; i <= 76; i += 4) {
            put_value("insert list", kind);
            put_value(" bytes", i);
            broken_list(kind);
            SetLastError(MARK);
            answer(" result", (DWORD)AddAce(acl, 2, 0, list, i));
            broken_list(kind);
            SetLastError(MARK);
            answer(" revision5", (DWORD)AddAce(acl, 5, 0, list, i));
            put("\r\n");
        }
    }
    broken_list(0);
    SetLastError(MARK);
    answer("insert.bytes3", (DWORD)AddAce(acl, 2, 0, list, 3));
    ((WORD16 *)list)[1] = 26;
    SetLastError(MARK);
    answer(" size26", (DWORD)AddAce(acl, 2, 0, list, 26));
    ((WORD16 *)list)[1] = 24;
    for (i = 4; i <= 0x18; i++) {
        broken_list(0);
        ((BYTE8 *)list)[0] = (BYTE8)i;
        SetLastError(MARK);
        put("\r\n");
        put_value("insert.type", i);
        answer(" result", (DWORD)AddAce(acl, 2, 0, list, 24));
        put_value(" head", acl[0]);
        put_value(" count", acl[1]);
    }
    put("\r\n");
}

static void reads(void) {
    DWORD kind;
    DWORD i;
    for (kind = 0; kind < 4; kind++) {
        void *ace = (void *)UNSET;
        broken_list(kind);
        put_value("read list", kind);
        SetLastError(MARK);
        answer(" ace0", (DWORD)GetAce(acl, 0, &ace));
        put_value(" at", ace == (void *)UNSET ? UNSET : (DWORD)ace - (DWORD)acl);
        for (i = 0; i <= 3; i++) {
            DWORD information[3];
            information[0] = information[1] = information[2] = UNSET;
            SetLastError(MARK);
            put_value(" kind", i);
            answer(" information", (DWORD)GetAclInformation(acl, information, 12, i));
            put_value(" got", information[0]);
            put_value(" got", information[1]);
            put_value(" got", information[2]);
        }
        put("\r\n");
    }
}

/* 種類 0x13 の SID の部分の数と権限、組の種類の上の桁、版 5 の一覧へ足す順。 */
static void late(void) {
    static const DWORD COMPOUNDS[] = {1, 0x101, 0x10001};
    DWORD parts;
    DWORD i;
    for (parts = 0; parts <= 2; parts++) {
        for (i = 0; i <= 17; i += i == 1 ? 4 : i == 5 ? 12 : 1) {
            one_ace(2, 0x13, 40, 16, users, 0);
            ((BYTE8 *)acl)[17] = (BYTE8)parts;
            ((BYTE8 *)acl)[23] = (BYTE8)i;
            put_value("policy parts", parts);
            put_value(" authority", i);
            put_value(" valid", valid());
            put("\r\n");
        }
    }
    one_ace(2, 0x13, 40, 16, users, 0);
    ((BYTE8 *)acl)[17] = 9;
    put_value("policy.cut", valid());
    one_ace(2, 0x13, 26, 16, users, 0);
    put_value(" size26", valid());
    for (i = 0; i < 3; i++) {
        one_ace(3, 4, 44, 20, users, COMPOUNDS[i]);
        place(36, users);
        put_value(" compound", valid());
    }
    put("\r\n");
    for (i = 0; i < 8; i++) {
        broken_list(0);
        ((BYTE8 *)acl)[0] = 5;
        put_value("add list5 bits", i);
        SetLastError(MARK);
        answer("", (DWORD)AddAccessAllowedAceEx(acl, i & 2 ? 5 : 2, i & 4 ? 0x100 : 0, 1, i & 1 ? broken : users));
        put("\r\n");
    }
    broken_list(0);
    ((BYTE8 *)acl)[0] = 5;
    ((WORD16 *)list)[1] = 24;
    SetLastError(MARK);
    answer("insert list5", (DWORD)AddAce(acl, 2, 0, list, 24));
    put("\r\n");
}

/* AddAce の一覧の版・渡す版・項目の種類の組と、小さい項目の後ろの GetAce。 */
static void pairs(void) {
    static const BYTE8 TYPES[] = {4, 5, 8, 9, 11, 0x12};
    static const WORD16 SMALL[] = {0, 2, 4, 6};
    DWORD now;
    DWORD given;
    DWORD i;
    ((WORD16 *)list)[1] = 24;
    for (now = 2; now <= 4; now++) {
        for (given = 0; given <= 5; given++) {
            put_value("pair now", now);
            put_value(" given", given);
            put(" results=");
            for (i = 0; i < sizeof TYPES; i++) {
                broken_list(0);
                ((BYTE8 *)acl)[0] = (BYTE8)now;
                ((BYTE8 *)list)[0] = TYPES[i];
                put(AddAce(acl, given, 0, list, 24) ? "1" : "0");
            }
            put_value(" last", acl[0]);
            put("\r\n");
        }
    }
    for (i = 0; i < sizeof SMALL / sizeof SMALL[0]; i++) {
        void *ace = (void *)UNSET;
        broken_list(0);
        ((WORD16 *)acl)[2] = 2;
        ((WORD16 *)acl)[5] = SMALL[i];
        put_value("small ace", SMALL[i]);
        SetLastError(MARK);
        answer(" second", (DWORD)GetAce(acl, 1, &ace));
        put_value(" at", ace == (void *)UNSET ? UNSET : (DWORD)ace - (DWORD)acl);
        put("\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("aclforms: start\r\n");
    prepare();
    types();
    shapes();
    edges();
    precedence();
    inserts();
    reads();
    late();
    pairs();
    put("aclforms: end\r\n");
    ExitProcess(42);
}
