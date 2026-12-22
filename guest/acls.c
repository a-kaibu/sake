/*
 * アクセス制御の一覧とセキュリティ記述子を作り・調べる縦断シナリオ (advapi32 の InitializeAcl・AddAccessAllowedAce(Ex)・
 * AddAccessDeniedAce(Ex)・AddAce・GetAce・GetAclInformation・IsValidAcl と、InitializeSecurityDescriptor・
 * SetSecurityDescriptorOwner・Group・Dacl・Sacl、それを読む Get 系、GetSecurityDescriptorControl・Length・
 * IsValidSecurityDescriptor)。
 *
 * どれも呼び出し元のメモリだけを読み書きするので、答え・最後のエラー (呼ぶ前に 1234) と、入れ物のバイトをそのまま書く。
 * 番地を含む欄は、入れ物からの差か、どれを指すかで書く。
 */
#include "out.h"

typedef unsigned char BYTE8;
typedef unsigned short WORD16;

IMPORT BOOL WINAPI InitializeAcl(void *acl, DWORD size, DWORD revision);
IMPORT BOOL WINAPI AddAccessAllowedAce(void *acl, DWORD revision, DWORD mask, const void *sid);
IMPORT BOOL WINAPI AddAccessAllowedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, const void *sid);
IMPORT BOOL WINAPI AddAccessDeniedAce(void *acl, DWORD revision, DWORD mask, const void *sid);
IMPORT BOOL WINAPI AddAccessDeniedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, const void *sid);
IMPORT BOOL WINAPI AddAce(void *acl, DWORD revision, DWORD index, const void *list, DWORD bytes);
IMPORT BOOL WINAPI GetAce(const void *acl, DWORD index, void **ace);
IMPORT BOOL WINAPI GetAclInformation(const void *acl, void *information, DWORD bytes, DWORD kind);
IMPORT BOOL WINAPI IsValidAcl(const void *acl);
IMPORT BOOL WINAPI InitializeSecurityDescriptor(void *descriptor, DWORD revision);
IMPORT BOOL WINAPI SetSecurityDescriptorOwner(void *descriptor, const void *sid, BOOL defaulted);
IMPORT BOOL WINAPI SetSecurityDescriptorGroup(void *descriptor, const void *sid, BOOL defaulted);
IMPORT BOOL WINAPI SetSecurityDescriptorDacl(void *descriptor, BOOL present, const void *acl, BOOL defaulted);
IMPORT BOOL WINAPI SetSecurityDescriptorSacl(void *descriptor, BOOL present, const void *acl, BOOL defaulted);
IMPORT BOOL WINAPI GetSecurityDescriptorOwner(const void *descriptor, void **sid, BOOL *defaulted);
IMPORT BOOL WINAPI GetSecurityDescriptorGroup(const void *descriptor, void **sid, BOOL *defaulted);
IMPORT BOOL WINAPI GetSecurityDescriptorDacl(const void *descriptor, BOOL *present, void **acl, BOOL *defaulted);
IMPORT BOOL WINAPI GetSecurityDescriptorControl(const void *descriptor, WORD16 *control, DWORD *revision);
IMPORT DWORD WINAPI GetSecurityDescriptorLength(const void *descriptor);
IMPORT BOOL WINAPI IsValidSecurityDescriptor(const void *descriptor);

#define MARK 1234u
#define UNSET 0xCDCDCDCDu

static DWORD acl_room[64];
static DWORD descriptor_room[16];
static DWORD users[4];
static DWORD broken[4];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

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

static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put(label);
    put_value(" result", result);
    put_value(" error", error);
}

static void show_acl(const char *label, DWORD result, DWORD count) {
    answer(label, result);
    put(" bytes=");
    put_bytes(acl_room, count);
    put("\r\n");
}

static void plain(const char *label, DWORD result) {
    answer(label, result);
    put("\r\n");
}

static void clear(void) {
    DWORD i;
    for (i = 0; i < 64; i++) {
        acl_room[i] = UNSET;
    }
}

static void prepare(void) {
    BYTE8 *sid = (BYTE8 *)users;
    DWORD i;
    for (i = 0; i < 8; i++) {
        sid[i] = 0;
    }
    sid[0] = 1;
    sid[1] = 2;
    sid[7] = 5;
    users[2] = 32;
    users[3] = 545;
    for (i = 0; i < 4; i++) {
        broken[i] = users[i];
    }
    ((BYTE8 *)broken)[0] = 2;
}

static void initialize(void) {
    static const DWORD SIZES[] = {0, 7, 8, 9, 10, 11, 12, 64, 0xFFFC, 0xFFFF, 0x10000};
    DWORD i;
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        clear();
        put_value("size", SIZES[i]);
        SetLastError(MARK);
        show_acl(" init", (DWORD)InitializeAcl(acl_room, SIZES[i], 2), 12);
    }
    for (i = 0; i <= 6; i++) {
        clear();
        put_value("revision", i);
        SetLastError(MARK);
        show_acl(" init", (DWORD)InitializeAcl(acl_room, 64, i), 12);
    }
}

static void validity(const char *label) {
    SetLastError(MARK);
    plain(label, (DWORD)IsValidAcl(acl_room));
}

static void valid_acls(void) {
    BYTE8 *bytes = (BYTE8 *)acl_room;
    WORD16 *words = (WORD16 *)acl_room;
    DWORD i;
    SetLastError(MARK);
    plain("valid.null", (DWORD)IsValidAcl(NULL));
    for (i = 0; i <= 5; i++) {
        clear();
        InitializeAcl(acl_room, 64, 2);
        bytes[0] = (BYTE8)i;
        put_value("valid.revision", i);
        validity("");
    }
    InitializeAcl(acl_room, 64, 2);
    bytes[1] = 1;
    validity("valid.pad1");
    InitializeAcl(acl_room, 64, 2);
    words[3] = 1;
    validity("valid.pad2");
    InitializeAcl(acl_room, 64, 2);
    words[1] = 62;
    validity("valid.size62");
    words[1] = 63;
    validity("valid.size63");
    words[1] = 4;
    validity("valid.size4");
    InitializeAcl(acl_room, 64, 2);
    AddAccessAllowedAce(acl_room, 2, 1, users);
    validity("valid.one_ace");
    words[2] = 2;
    validity("valid.count_with_unset_ace");
    words[2] = 1;
    words[5] = 23;
    validity("valid.ace_size23");
    words[5] = 20;
    validity("valid.ace_size20");
    words[5] = 28;
    validity("valid.ace_size28");
    words[5] = 60;
    validity("valid.ace_size60");
    words[5] = 24;
    bytes[16] = 2;
    validity("valid.ace_bad_sid");
    bytes[16] = 1;
    bytes[17] = 3;
    validity("valid.ace_long_sid");
    bytes[17] = 2;
    bytes[8] = 0x55;
    validity("valid.ace_unknown_type");
}

static void add(void) {
    static const DWORD FLAGS[] = {0, 1, 0x10, 0x1F, 0x20, 0x40, 0x80, 0xC0, 0x100};
    DWORD i;
    clear();
    InitializeAcl(acl_room, 60, 2);
    SetLastError(MARK);
    show_acl("add.allowed", (DWORD)AddAccessAllowedAce(acl_room, 2, 0x12345678u, users), 60);
    SetLastError(MARK);
    show_acl("add.denied", (DWORD)AddAccessDeniedAce(acl_room, 2, 0x80000001u, users), 60);
    SetLastError(MARK);
    show_acl("add.full", (DWORD)AddAccessAllowedAce(acl_room, 2, 1, users), 60);
    clear();
    InitializeAcl(acl_room, 32, 2);
    SetLastError(MARK);
    show_acl("add.exact", (DWORD)AddAccessAllowedAce(acl_room, 2, 1, users), 36);
    clear();
    InitializeAcl(acl_room, 28, 2);
    SetLastError(MARK);
    show_acl("add.short", (DWORD)AddAccessAllowedAce(acl_room, 2, 1, users), 36);
    InitializeAcl(acl_room, 60, 2);
    SetLastError(MARK);
    show_acl("add.bad_sid", (DWORD)AddAccessAllowedAce(acl_room, 2, 1, broken), 12);
    ((BYTE8 *)acl_room)[0] = 1;
    SetLastError(MARK);
    show_acl("add.bad_acl", (DWORD)AddAccessAllowedAce(acl_room, 2, 1, users), 12);
    for (i = 0; i <= 5; i++) {
        InitializeAcl(acl_room, 60, 2);
        put_value("add.revision", i);
        SetLastError(MARK);
        show_acl("", (DWORD)AddAccessAllowedAce(acl_room, i, 1, users), 12);
        InitializeAcl(acl_room, 60, 4);
        put_value("add.to4.revision", i);
        SetLastError(MARK);
        show_acl("", (DWORD)AddAccessAllowedAce(acl_room, i, 1, users), 12);
    }
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        InitializeAcl(acl_room, 60, 2);
        put_value("add.flags", FLAGS[i]);
        SetLastError(MARK);
        show_acl(" allowed", (DWORD)AddAccessAllowedAceEx(acl_room, 2, FLAGS[i], 1, users), 32);
        InitializeAcl(acl_room, 60, 2);
        put_value("add.flags", FLAGS[i]);
        SetLastError(MARK);
        show_acl(" denied", (DWORD)AddAccessDeniedAceEx(acl_room, 2, FLAGS[i], 1, users), 32);
    }
}

/* 大きさ 24 の許可の項目を `count` 個、`list` に並べる。 */
static void list_of(DWORD *list, DWORD count) {
    DWORD i;
    DWORD j;
    for (i = 0; i < count; i++) {
        list[i * 6] = 0x00180000u;
        list[i * 6 + 1] = 0x100u + i;
        for (j = 0; j < 4; j++) {
            list[i * 6 + 2 + j] = users[j];
        }
    }
}

static void add_list(void) {
    static const DWORD INDICES[] = {0, 1, 2, 5, 0xFFFFFFFFu};
    DWORD list[18];
    DWORD i;
    list_of(list, 3);
    for (i = 0; i < sizeof INDICES / sizeof INDICES[0]; i++) {
        clear();
        InitializeAcl(acl_room, 200, 2);
        AddAccessDeniedAce(acl_room, 2, 1, users);
        AddAccessDeniedAce(acl_room, 2, 2, users);
        put_value("list.index", INDICES[i]);
        SetLastError(MARK);
        show_acl("", (DWORD)AddAce(acl_room, 2, INDICES[i], list, 48), 112);
    }
    InitializeAcl(acl_room, 60, 2);
    SetLastError(MARK);
    show_acl("list.no_room", (DWORD)AddAce(acl_room, 2, 0, list, 72), 12);
    SetLastError(MARK);
    show_acl("list.cut", (DWORD)AddAce(acl_room, 2, 0, list, 40), 12);
    InitializeAcl(acl_room, 60, 2);
    SetLastError(MARK);
    show_acl("list.empty", (DWORD)AddAce(acl_room, 2, 0, list, 0), 12);
    InitializeAcl(acl_room, 60, 2);
    SetLastError(MARK);
    show_acl("list.revision4", (DWORD)AddAce(acl_room, 4, 0, list, 24), 12);
    InitializeAcl(acl_room, 60, 2);
    SetLastError(MARK);
    show_acl("list.revision1", (DWORD)AddAce(acl_room, 1, 0, list, 24), 12);
}

static void get(void) {
    DWORD i;
    DWORD information[3];
    clear();
    InitializeAcl(acl_room, 100, 2);
    AddAccessAllowedAce(acl_room, 2, 1, users);
    AddAccessDeniedAce(acl_room, 2, 2, users);
    for (i = 0; i <= 3; i++) {
        void *ace = (void *)UNSET;
        DWORD result;
        SetLastError(MARK);
        result = (DWORD)GetAce(acl_room, i, &ace);
        put_value("ace.index", i);
        answer("", result);
        put_value(" at", ace == (void *)UNSET ? UNSET : (DWORD)((BYTE8 *)ace - (BYTE8 *)acl_room));
        put("\r\n");
    }
    for (i = 0; i <= 3; i++) {
        DWORD bytes;
        for (bytes = 0; bytes <= 12; bytes += 4) {
            information[0] = information[1] = information[2] = UNSET;
            SetLastError(MARK);
            put_value("information.kind", i);
            put_value(" bytes", bytes);
            answer("", (DWORD)GetAclInformation(acl_room, information, bytes, i));
            put(" got=");
            put_bytes(information, 12);
            put("\r\n");
        }
    }
    ((BYTE8 *)acl_room)[0] = 1;
    SetLastError(MARK);
    plain("information.bad_acl", (DWORD)GetAclInformation(acl_room, information, 12, 2));
}

/* 指す先: 0、Users の SID、壊れた SID、ACL、変えていない。 */
static void put_target(const char *name, const void *at) {
    put(name);
    put(at == NULL ? "=null" : at == users ? "=users" : at == broken ? "=broken" : at == acl_room ? "=acl" : at == (void *)UNSET ? "=kept" : "=other");
}

static void show_descriptor(const char *label, DWORD result) {
    WORD16 control = 0xCDCDu;
    DWORD revision = UNSET;
    void *sid;
    BOOL present;
    BOOL defaulted;
    answer(label, result);
    put(" head=");
    put_bytes(descriptor_room, 4);
    put_target(" owner", (void *)descriptor_room[1]);
    put_target(" group", (void *)descriptor_room[2]);
    put_target(" sacl", (void *)descriptor_room[3]);
    put_target(" dacl", (void *)descriptor_room[4]);
    put_target(" after", (void *)descriptor_room[5]);
    put("\r\n");
    SetLastError(MARK);
    answer("  control", (DWORD)GetSecurityDescriptorControl(descriptor_room, &control, &revision));
    put_value(" control", control);
    put_value(" revision", revision);
    put("\r\n");
    sid = (void *)UNSET;
    defaulted = (BOOL)UNSET;
    SetLastError(MARK);
    answer("  owner", (DWORD)GetSecurityDescriptorOwner(descriptor_room, &sid, &defaulted));
    put_target(" sid", sid);
    put_value(" defaulted", (DWORD)defaulted);
    put("\r\n");
    sid = (void *)UNSET;
    defaulted = (BOOL)UNSET;
    SetLastError(MARK);
    answer("  group", (DWORD)GetSecurityDescriptorGroup(descriptor_room, &sid, &defaulted));
    put_target(" sid", sid);
    put_value(" defaulted", (DWORD)defaulted);
    put("\r\n");
    sid = (void *)UNSET;
    defaulted = (BOOL)UNSET;
    present = (BOOL)UNSET;
    SetLastError(MARK);
    answer("  dacl", (DWORD)GetSecurityDescriptorDacl(descriptor_room, &present, &sid, &defaulted));
    put_value(" present", (DWORD)present);
    put_target(" acl", sid);
    put_value(" defaulted", (DWORD)defaulted);
    put("\r\n");
    /* 版を見ずに持ち主と組の SID を辿るので、作られていない記述子では問わない。 */
    if (descriptor_room[0] != UNSET) {
        SetLastError(MARK);
        plain("  length", GetSecurityDescriptorLength(descriptor_room));
    }
    SetLastError(MARK);
    plain("  valid", (DWORD)IsValidSecurityDescriptor(descriptor_room));
}

static void descriptors(void) {
    DWORD i;
    for (i = 0; i <= 3; i++) {
        DWORD j;
        for (j = 0; j < 16; j++) {
            descriptor_room[j] = UNSET;
        }
        put_value("descriptor.revision", i);
        SetLastError(MARK);
        show_descriptor("", (DWORD)InitializeSecurityDescriptor(descriptor_room, i));
    }
    InitializeSecurityDescriptor(descriptor_room, 1);
    clear();
    InitializeAcl(acl_room, 64, 2);
    SetLastError(MARK);
    show_descriptor("set.dacl", (DWORD)SetSecurityDescriptorDacl(descriptor_room, TRUE, acl_room, FALSE));
    SetLastError(MARK);
    show_descriptor("set.dacl.defaulted", (DWORD)SetSecurityDescriptorDacl(descriptor_room, 2, acl_room, 2));
    SetLastError(MARK);
    show_descriptor("set.dacl.null", (DWORD)SetSecurityDescriptorDacl(descriptor_room, TRUE, NULL, FALSE));
    SetLastError(MARK);
    show_descriptor("set.dacl.absent", (DWORD)SetSecurityDescriptorDacl(descriptor_room, FALSE, acl_room, TRUE));
    SetLastError(MARK);
    show_descriptor("set.owner", (DWORD)SetSecurityDescriptorOwner(descriptor_room, users, FALSE));
    SetLastError(MARK);
    show_descriptor("set.owner.defaulted", (DWORD)SetSecurityDescriptorOwner(descriptor_room, users, 5));
    SetLastError(MARK);
    show_descriptor("set.owner.broken", (DWORD)SetSecurityDescriptorOwner(descriptor_room, broken, FALSE));
    SetLastError(MARK);
    show_descriptor("set.owner.null", (DWORD)SetSecurityDescriptorOwner(descriptor_room, NULL, TRUE));
    SetLastError(MARK);
    show_descriptor("set.group", (DWORD)SetSecurityDescriptorGroup(descriptor_room, users, TRUE));
    SetLastError(MARK);
    show_descriptor("set.group.null", (DWORD)SetSecurityDescriptorGroup(descriptor_room, NULL, FALSE));
    SetLastError(MARK);
    show_descriptor("set.sacl", (DWORD)SetSecurityDescriptorSacl(descriptor_room, TRUE, acl_room, TRUE));
    SetLastError(MARK);
    show_descriptor("set.sacl.absent", (DWORD)SetSecurityDescriptorSacl(descriptor_room, FALSE, NULL, FALSE));
    SetSecurityDescriptorOwner(descriptor_room, users, FALSE);
    SetSecurityDescriptorDacl(descriptor_room, TRUE, acl_room, FALSE);
    ((BYTE8 *)acl_room)[0] = 9;
    SetLastError(MARK);
    plain("broken_dacl.valid", (DWORD)IsValidSecurityDescriptor(descriptor_room));
    SetLastError(MARK);
    plain("broken_dacl.length", GetSecurityDescriptorLength(descriptor_room));
    ((BYTE8 *)descriptor_room)[0] = 2;
    SetLastError(MARK);
    show_descriptor("revision2.set.owner", (DWORD)SetSecurityDescriptorOwner(descriptor_room, users, FALSE));
    SetLastError(MARK);
    show_descriptor("revision2.set.dacl", (DWORD)SetSecurityDescriptorDacl(descriptor_room, FALSE, NULL, FALSE));
    SetLastError(MARK);
    plain("valid.null", (DWORD)IsValidSecurityDescriptor(NULL));
    /* 自己相対の記述子には設定できない。 */
    InitializeSecurityDescriptor(descriptor_room, 1);
    ((WORD16 *)descriptor_room)[1] = 0x8000u;
    SetLastError(MARK);
    show_descriptor("relative.set.owner", (DWORD)SetSecurityDescriptorOwner(descriptor_room, users, FALSE));
    SetLastError(MARK);
    show_descriptor("relative.set.dacl", (DWORD)SetSecurityDescriptorDacl(descriptor_room, TRUE, acl_room, FALSE));
}

/* 記述子の欄 `field` へ、記述子の先頭から `at` までの距離を置く。 */
static void point(DWORD field, const void *at) {
    descriptor_room[field] = (DWORD)at - (DWORD)descriptor_room;
}

/* 自己相対の記述子の欄を辿る関数と、既定の旗を残して無くした DACL、読めない記述子。 */
static void relative(void) {
    InitializeAcl(acl_room, 64, 2);
    InitializeSecurityDescriptor(descriptor_room, 1);
    SetSecurityDescriptorDacl(descriptor_room, TRUE, acl_room, TRUE);
    SetLastError(MARK);
    show_descriptor("defaulted.absent", (DWORD)SetSecurityDescriptorDacl(descriptor_room, FALSE, NULL, FALSE));
    InitializeSecurityDescriptor(descriptor_room, 1);
    ((WORD16 *)descriptor_room)[1] = 0x8000u | 4 | 0x10 | 1 | 8;
    point(1, users);
    point(2, users);
    point(3, acl_room);
    point(4, acl_room);
    SetLastError(MARK);
    show_descriptor("relative.full", TRUE);
    descriptor_room[4] = 0;
    SetLastError(MARK);
    show_descriptor("relative.null_dacl", TRUE);
    point(4, acl_room);
    point(1, broken);
    SetLastError(MARK);
    plain("relative.broken_owner.valid", (DWORD)IsValidSecurityDescriptor(descriptor_room));
    point(1, users);
    point(2, broken);
    SetLastError(MARK);
    plain("relative.broken_group.valid", (DWORD)IsValidSecurityDescriptor(descriptor_room));
    point(2, users);
    ((BYTE8 *)acl_room)[0] = 9;
    descriptor_room[4] = 0;
    SetLastError(MARK);
    plain("relative.broken_sacl.valid", (DWORD)IsValidSecurityDescriptor(descriptor_room));
    ((BYTE8 *)descriptor_room)[1] = 0x55;
    descriptor_room[3] = 0;
    SetLastError(MARK);
    show_descriptor("extra", TRUE);
    SetLastError(MARK);
    plain("unreadable.valid", (DWORD)IsValidSecurityDescriptor((const void *)0x10));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acls: start\r\n");
    prepare();
    initialize();
    valid_acls();
    add();
    add_list();
    get();
    descriptors();
    relative();
    put("acls: end\r\n");
    ExitProcess(42);
}
