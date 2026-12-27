/*
 * x64 のアプリが呼ぶ advapi32 の SID と アクセス制御の一覧の関数。番地を書き戻す関数 (GetAce と SID の文字の変換) は 8 バイトで書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、機械や実行で変わる値 (番地、利用者) を含めない。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned char BYTE;
typedef unsigned long long ULONG_PTR;
typedef struct { BYTE value[6]; } SID_AUTHORITY;
typedef struct { DWORD read, write, execute, all; } GENERIC_MAPPING;
typedef struct { DWORD low; LONG high; } LUID;

IMPORT BOOL WINAPI InitializeSid(void *sid, SID_AUTHORITY *authority, BYTE count);
IMPORT DWORD *WINAPI GetSidSubAuthority(void *sid, DWORD index);
IMPORT BYTE *WINAPI GetSidSubAuthorityCount(void *sid);
IMPORT SID_AUTHORITY *WINAPI GetSidIdentifierAuthority(void *sid);
IMPORT DWORD WINAPI GetSidLengthRequired(BYTE count);
IMPORT BOOL WINAPI IsValidSid(void *sid);
IMPORT DWORD WINAPI GetLengthSid(void *sid);
IMPORT BOOL WINAPI CopySid(DWORD room, void *to, void *from);
IMPORT BOOL WINAPI EqualSid(void *one, void *two);
IMPORT BOOL WINAPI CreateWellKnownSid(DWORD kind, void *domain, void *sid, DWORD *size);
IMPORT BOOL WINAPI IsWellKnownSid(void *sid, DWORD kind);
IMPORT BOOL WINAPI ConvertSidToStringSidA(void *sid, char **text);
IMPORT BOOL WINAPI ConvertSidToStringSidW(void *sid, WCHAR **text);
IMPORT BOOL WINAPI ConvertStringSidToSidA(const char *text, void **sid);
IMPORT BOOL WINAPI ConvertStringSidToSidW(const WCHAR *text, void **sid);
IMPORT void *WINAPI LocalFree(void *memory);
IMPORT BOOL WINAPI InitializeAcl(void *acl, DWORD size, DWORD revision);
IMPORT BOOL WINAPI IsValidAcl(void *acl);
IMPORT BOOL WINAPI AddAccessAllowedAce(void *acl, DWORD revision, DWORD mask, void *sid);
IMPORT BOOL WINAPI AddAccessAllowedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, void *sid);
IMPORT BOOL WINAPI AddAccessDeniedAce(void *acl, DWORD revision, DWORD mask, void *sid);
IMPORT BOOL WINAPI AddAccessDeniedAceEx(void *acl, DWORD revision, DWORD flags, DWORD mask, void *sid);
IMPORT BOOL WINAPI AddAce(void *acl, DWORD revision, DWORD index, void *list, DWORD size);
IMPORT BOOL WINAPI GetAce(void *acl, DWORD index, void **ace);
IMPORT BOOL WINAPI GetAclInformation(void *acl, void *information, DWORD size, DWORD kind);
IMPORT void WINAPI MapGenericMask(DWORD *mask, GENERIC_MAPPING *mapping);
IMPORT BOOL WINAPI AreAllAccessesGranted(DWORD granted, DWORD desired);
IMPORT BOOL WINAPI AreAnyAccessesGranted(DWORD granted, DWORD desired);
IMPORT BOOL WINAPI LookupAccountSidA(const char *system, void *sid, char *name, DWORD *name_size, char *domain, DWORD *domain_size, DWORD *kind);
IMPORT BOOL WINAPI LookupAccountSidW(const WCHAR *system, void *sid, WCHAR *name, DWORD *name_size, WCHAR *domain, DWORD *domain_size, DWORD *kind);
IMPORT BOOL WINAPI LookupAccountNameA(const char *system, const char *account, void *sid, DWORD *sid_size, char *domain, DWORD *domain_size, DWORD *kind);
IMPORT BOOL WINAPI LookupAccountNameW(const WCHAR *system, const WCHAR *account, void *sid, DWORD *sid_size, WCHAR *domain, DWORD *domain_size, DWORD *kind);
IMPORT BOOL WINAPI LookupPrivilegeValueW(const WCHAR *system, const WCHAR *name, LUID *luid);
IMPORT BOOL WINAPI LookupPrivilegeNameA(const char *system, LUID *luid, char *name, DWORD *size);
IMPORT BOOL WINAPI LookupPrivilegeNameW(const WCHAR *system, LUID *luid, WCHAR *name, DWORD *size);

/* 書き戻した番地は、上の 4 バイトも書き換わる。 */
#define UNWRITTEN ((void *)(ULONG_PTR)0x5a5a5a5a5a5a5a5aull)
#define WHOLE(pointer) (((ULONG_PTR)(pointer) >> 32) != 0x5a5a5a5aull)

static DWORD users[8], copy[8], other[8];

static void sids(void) {
    SID_AUTHORITY authority = {{0, 0, 0, 0, 0, 5}};
    char *narrow = UNWRITTEN;
    WCHAR *wide = UNWRITTEN;
    void *made = UNWRITTEN;
    static const WCHAR text[] = {'S', '-', '1', '-', '5', '-', '3', '2', '-', '5', '4', '4', 0};
    DWORD size;
    line("initialize_sid", InitializeSid(users, &authority, 2));
    *GetSidSubAuthority(users, 0) = 32;
    *GetSidSubAuthority(users, 1) = 545;
    line("count", *GetSidSubAuthorityCount(users));
    line("authority", GetSidIdentifierAuthority(users)->value[5]);
    line("required", GetSidLengthRequired(2));
    line("valid", IsValidSid(users));
    line("length", GetLengthSid(users));
    line("copy", CopySid(sizeof(copy), copy, users));
    line("equal", EqualSid(users, copy));
    size = sizeof(other);
    line("well_known", CreateWellKnownSid(27, NULL, other, &size));
    line("  size", size);
    line("  equal", EqualSid(users, other));
    line("is_well_known", IsWellKnownSid(users, 27));
    line("to_text_a", ConvertSidToStringSidA(users, &narrow));
    line("  whole", WHOLE(narrow));
    put(narrow);
    put("\r\n");
    line("  freed", LocalFree(narrow) == NULL);
    line("to_text_w", ConvertSidToStringSidW(users, &wide));
    line("  whole", WHOLE(wide));
    line("  last", wide[11]);
    LocalFree(wide);
    line("from_text_a", ConvertStringSidToSidA("S-1-5-32-545", &made));
    line("  whole", WHOLE(made));
    line("  equal", EqualSid(users, made));
    LocalFree(made);
    made = UNWRITTEN;
    line("from_text_w", ConvertStringSidToSidW(text, &made));
    line("  whole", WHOLE(made));
    line("  second", *GetSidSubAuthority(made, 1));
    LocalFree(made);
}

static DWORD acl[64];

static void lists(void) {
    void *ace = UNWRITTEN;
    DWORD sizes[3], first[16], length;
    BYTE *bytes;
    DWORD i;
    line("initialize_acl", InitializeAcl(acl, sizeof(acl), 2));
    line("allow", AddAccessAllowedAce(acl, 2, 1, users));
    line("allow_ex", AddAccessAllowedAceEx(acl, 2, 0, 2, users));
    line("deny", AddAccessDeniedAce(acl, 2, 4, users));
    line("deny_ex", AddAccessDeniedAceEx(acl, 2, 0, 8, users));
    line("valid_acl", IsValidAcl(acl));
    line("get_ace", GetAce(acl, 0, &ace));
    line("  whole", WHOLE(ace));
    line("  offset", (DWORD)((BYTE *)ace - (BYTE *)acl));
    bytes = ace;
    length = bytes[2];
    for (i = 0; i < length; i++) {
        ((BYTE *)first)[i] = bytes[i];
    }
    line("add_ace", AddAce(acl, 2, 0, first, length));
    line("information", GetAclInformation(acl, sizes, sizeof(sizes), 2));
    line("  aces", sizes[0]);
    line("  used", sizes[1]);
    line("  free", sizes[2]);
}

static void masks(void) {
    GENERIC_MAPPING mapping = {1, 2, 4, 7};
    DWORD mask = 0x80000000u;
    MapGenericMask(&mask, &mapping);
    line("mapped", mask);
    line("all_granted", AreAllAccessesGranted(3, 1));
    line("any_granted", AreAnyAccessesGranted(3, 4));
}

static void names(void) {
    static const WCHAR users_w[] = {'U', 's', 'e', 'r', 's', 0};
    static const WCHAR debug[] = {'S', 'e', 'D', 'e', 'b', 'u', 'g', 'P', 'r', 'i', 'v', 'i', 'l', 'e', 'g', 'e', 0};
    char name[64], domain[64];
    WCHAR wide_name[64], wide_domain[64];
    DWORD name_size = 64, domain_size = 64, kind = 0, sid_size = sizeof(other);
    LUID luid = {0, 0};
    line("account_a", LookupAccountSidA(NULL, users, name, &name_size, domain, &domain_size, &kind));
    put(domain);
    put("\\");
    put(name);
    put("\r\n");
    line("  kind", kind);
    name_size = 64;
    domain_size = 64;
    line("account_w", LookupAccountSidW(NULL, users, wide_name, &name_size, wide_domain, &domain_size, &kind));
    line("  name_size", name_size);
    line("  domain_size", domain_size);
    domain_size = 64;
    line("name_a", LookupAccountNameA(NULL, "Users", other, &sid_size, domain, &domain_size, &kind));
    line("  equal", EqualSid(users, other));
    sid_size = sizeof(other);
    domain_size = 64;
    line("name_w", LookupAccountNameW(NULL, users_w, other, &sid_size, wide_domain, &domain_size, &kind));
    line("  equal", EqualSid(users, other));
    line("privilege", LookupPrivilegeValueW(NULL, debug, &luid));
    name_size = 64;
    line("privilege_a", LookupPrivilegeNameA(NULL, &luid, name, &name_size));
    put(name);
    put("\r\n");
    name_size = 64;
    line("privilege_w", LookupPrivilegeNameW(NULL, &luid, wide_name, &name_size));
    line("  size", name_size);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    sids();
    lists();
    masks();
    names();
    ExitProcess(42);
}
