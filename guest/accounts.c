/*
 * 利用者と組の名前と SID を引き合う advapi32 の関数 (LookupAccountSid・LookupAccountName の A・W 版、
 * GetUserNameW、LookupPrivilegeNameA・W) のゲスト。
 *
 * - 決まった SID と、機械の領域の下の SID と、どれでもない SID の答え。
 * - 名前から: 大文字と小文字、領域の付いた形、別の名前、空、無い名前。
 * - 入れ物の大きさ: 無し・ちょうど・一つ足りない・大きさの指し先が NULL。
 *
 * 機械の名前と利用者の名前は実行する機械で違うので、<machine> と <user> に置き換えて書き、機械の領域の SID は M と書く。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD low;
    DWORD high;
} LUID;

IMPORT BOOL WINAPI LookupAccountSidA(LPCSTR system, const void *sid, char *name, DWORD *name_size, char *domain, DWORD *domain_size, DWORD *use);
IMPORT BOOL WINAPI LookupAccountSidW(const WCHAR *system, const void *sid, WCHAR *name, DWORD *name_size, WCHAR *domain, DWORD *domain_size, DWORD *use);
IMPORT void *WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(void *module, LPCSTR name);
IMPORT BOOL WINAPI LookupAccountNameA(LPCSTR system, LPCSTR account, void *sid, DWORD *sid_size, char *domain, DWORD *domain_size, DWORD *use);
IMPORT BOOL WINAPI LookupAccountNameW(const WCHAR *system, const WCHAR *account, void *sid, DWORD *sid_size, WCHAR *domain, DWORD *domain_size, DWORD *use);
IMPORT BOOL WINAPI LookupPrivilegeNameA(LPCSTR system, const LUID *luid, char *name, DWORD *size);
IMPORT BOOL WINAPI LookupPrivilegeNameW(LPCSTR system, const LUID *luid, WCHAR *name, DWORD *size);
IMPORT BOOL WINAPI GetUserNameA(char *name, DWORD *size);
IMPORT BOOL WINAPI GetUserNameW(WCHAR *name, DWORD *size);
IMPORT BOOL WINAPI GetComputerNameA(char *name, DWORD *size);

#define MARK 1234u
#define ROOM 300u

static char machine[ROOM];
static char user[ROOM];
static unsigned char machine_sid[80];
static unsigned char user_sid[80];
static char name[ROOM];
static char domain[ROOM];
static WCHAR wide_name[ROOM];
static WCHAR wide_domain[ROOM];
static WCHAR wide_in[ROOM];
static unsigned char sid[80];
static unsigned char found[80];

static void put_value(const char *label, DWORD value) {
    put(label);
    put("=");
    put_hex(value);
}

/* 機械の名前と利用者の名前を置き換えて書く。 */
static BOOL exact(const char *one, const char *two) {
    DWORD i;
    for (i = 0; one[i] != 0 && one[i] == two[i]; i++) {
    }
    return one[i] == 0 && two[i] == 0;
}

static void put_name(const char *text) {
    if (exact(text, machine)) {
        put("<machine>");
    } else if (exact(text, user)) {
        put("<user>");
    } else {
        put(text);
    }
}

static void narrow(char *to, const WCHAR *from) {
    DWORD i;
    for (i = 0; i + 1 < ROOM && from[i] != 0; i++) {
        to[i] = (char)from[i];
    }
    to[i] = 0;
}

static void widen(WCHAR *to, const char *from) {
    DWORD i;
    for (i = 0; i + 1 < ROOM && from[i] != 0; i++) {
        to[i] = (unsigned char)from[i];
    }
    to[i] = 0;
}

/* 部分 `parts` の SID を作る。 */
static void build(unsigned char *to, unsigned char authority, unsigned char count, const DWORD *parts) {
    DWORD i;
    for (i = 0; i < 80; i++) {
        to[i] = 0;
    }
    to[0] = 1;
    to[1] = count;
    to[7] = authority;
    for (i = 0; i < count; i++) {
        ((DWORD *)(to + 8))[i] = parts[i];
    }
}

static void put_number(DWORD value) {
    char digits[11];
    int i = 10;
    digits[i] = 0;
    do {
        digits[--i] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(digits + i);
}

static BOOL is_user(const unsigned char *of) {
    DWORD i;
    for (i = 0; i < 8u + 4u * user_sid[1] && of[i] == user_sid[i]; i++) {
    }
    return i == 8u + 4u * user_sid[1];
}

/* SID の文字の形。利用者の SID は M-<user>、機械の領域の下は M-部分。 */
static void put_sid(const unsigned char *of) {
    DWORD count = of[1];
    const DWORD *parts = (const DWORD *)(of + 8);
    DWORD i;
    DWORD first = 0;
    BOOL local = of[7] == 5 && count >= machine_sid[1] && machine_sid[1] == 4;
    for (i = 0; local && i < 4; i++) {
        local = parts[i] == ((const DWORD *)(machine_sid + 8))[i];
    }
    if (of[1] == user_sid[1] && is_user(of)) {
        put("M-<user>");
        return;
    }
    if (local) {
        put("M");
        first = 4;
    } else {
        put("S-1-");
        put_number(of[7]);
    }
    for (i = first; i < count && i < 15; i++) {
        put("-");
        put_number(parts[i]);
    }
}

static void looked(const char *title, BOOL result, DWORD error) {
    put(title);
    put_value(" result", (DWORD)result);
    put_value(" error", error);
}

/* 大きな入れ物で SID を引く (A と W)。 */
static void by_sid(const unsigned char *of) {
    DWORD name_size = ROOM;
    DWORD domain_size = ROOM;
    DWORD use = 0xCD;
    BOOL result;
    DWORD error;
    put_sid(of);
    name[0] = domain[0] = 0;
    SetLastError(MARK);
    result = LookupAccountSidA(NULL, of, name, &name_size, domain, &domain_size, &use);
    error = GetLastError();
    looked(":", result, error);
    if (result) {
        put(" name=");
        put_name(name);
        put(" domain=");
        put_name(domain);
        put_value(" use", use);
        put_value(" extra", name_size - length(name));
        put_value("/", domain_size - length(domain));
    } else {
        put_value(" sizes", name_size);
        put_value("/", domain_size);
    }
    name_size = domain_size = ROOM;
    use = 0xCD;
    wide_name[0] = wide_domain[0] = 0;
    SetLastError(MARK);
    result = LookupAccountSidW(NULL, of, wide_name, &name_size, wide_domain, &domain_size, &use);
    error = GetLastError();
    looked(" W", result, error);
    if (result) {
        narrow(name, wide_name);
        put(" name=");
        put_name(name);
    }
    put("\r\n");
}

static void one(unsigned char authority, unsigned char count, DWORD a, DWORD b, DWORD c) {
    DWORD parts[3];
    parts[0] = a;
    parts[1] = b;
    parts[2] = c;
    build(sid, authority, count, parts);
    by_sid(sid);
}

static void well_known(void) {
    DWORD i;
    one(0, 0, 0, 0, 0);
    one(0, 1, 0, 0, 0);
    one(1, 0, 0, 0, 0);
    one(1, 1, 0, 0, 0);
    one(1, 1, 1, 0, 0);
    one(2, 1, 0, 0, 0);
    one(2, 1, 1, 0, 0);
    for (i = 0; i <= 5; i++) {
        one(3, 1, i, 0, 0);
    }
    one(4, 0, 0, 0, 0);
    one(5, 0, 0, 0, 0);
    for (i = 1; i <= 36; i++) {
        one(5, 1, i, 0, 0);
    }
    one(5, 1, 64, 0, 0);
    one(5, 1, 80, 0, 0);
    one(5, 1, 83, 0, 0);
    one(5, 1, 90, 0, 0);
    one(16, 0, 0, 0, 0);
    one(15, 1, 2, 0, 0);
    one(15, 1, 3, 0, 0);
    one(5, 1, 113, 0, 0);
    one(5, 1, 114, 0, 0);
    one(5, 1, 999, 0, 0);
    one(5, 1, 1000, 0, 0);
    for (i = 540; i <= 585; i++) {
        one(5, 2, 32, i, 0);
    }
    one(5, 2, 32, 999, 0);
    one(5, 2, 64, 10, 0);
    one(5, 2, 64, 14, 0);
    one(5, 2, 64, 21, 0);
    one(5, 2, 80, 0, 0);
    one(5, 2, 83, 0, 0);
    one(5, 2, 90, 0, 0);
    one(5, 2, 96, 0, 0);
    one(5, 1, 21, 0, 0);
    one(5, 2, 21, 1, 0);
    one(7, 1, 1, 0, 0);
    one(9, 1, 1, 0, 0);
    one(12, 1, 1, 0, 0);
    one(15, 2, 2, 1, 0);
    one(15, 2, 2, 2, 0);
    one(15, 2, 3, 1, 0);
    one(15, 2, 3, 2, 0);
    for (i = 0; i <= 0x7000; i += 0x1000) {
        one(16, 1, i, 0, 0);
    }
    one(16, 1, 0x2100, 0, 0);
    one(16, 1, 1, 0, 0);
    one(18, 1, 1, 0, 0);
    one(18, 1, 2, 0, 0);
}

static void machine_accounts(void) {
    static const DWORD RIDS[] = {0, 1, 501, 502, 503, 504, 512, 513, 514, 519};
    DWORD i;
    DWORD j;
    DWORD parts[5];
    build(sid, 5, 4, (const DWORD *)(machine_sid + 8));
    by_sid(sid);
    for (i = 0; i < sizeof RIDS / sizeof RIDS[0]; i++) {
        for (j = 0; j < 4; j++) {
            parts[j] = ((const DWORD *)(machine_sid + 8))[j];
        }
        parts[4] = RIDS[i];
        build(sid, 5, 5, parts);
        by_sid(sid);
    }
    by_sid(user_sid);
    parts[0] = 21;
    parts[1] = 1;
    parts[2] = 2;
    parts[3] = 3;
    parts[4] = 500;
    build(sid, 5, 4, parts);
    by_sid(sid);
    build(sid, 5, 5, parts);
    by_sid(sid);
}

/* 名前 `text` を引く (A と W)。`title` は書く形。 */
static void by_name(const char *title, const char *text) {
    DWORD sid_size = sizeof found;
    DWORD domain_size = ROOM;
    DWORD use = 0xCD;
    BOOL result;
    DWORD error;
    put("[");
    put(title);
    put("]");
    domain[0] = 0;
    SetLastError(MARK);
    result = LookupAccountNameA(NULL, text, found, &sid_size, domain, &domain_size, &use);
    error = GetLastError();
    looked(":", result, error);
    if (result) {
        put(" sid=");
        put_sid(found);
        put(" domain=");
        put_name(domain);
        put_value(" use", use);
        put_value(" sid_size", sid_size);
        put_value(" extra", domain_size - length(domain));
    } else {
        put_value(" sizes", sid_size);
        put_value("/", domain_size);
    }
    widen(wide_in, text);
    sid_size = sizeof found;
    domain_size = ROOM;
    SetLastError(MARK);
    result = LookupAccountNameW(NULL, wide_in, found, &sid_size, wide_domain, &domain_size, &use);
    error = GetLastError();
    looked(" W", result, error);
    put("\r\n");
}

static char joined[ROOM];

static const char *join(const char *one, const char *two) {
    DWORD n = 0;
    DWORD i;
    for (i = 0; one[i] != 0; i++) {
        joined[n++] = one[i];
    }
    for (i = 0; two[i] != 0; i++) {
        joined[n++] = two[i];
    }
    joined[n] = 0;
    return joined;
}

static void names(void) {
    static const char *const NAMES[] = {
        "Everyone", "everyone", "EVERYONE", "\\Everyone", "Everyone\\", "NT AUTHORITY\\Everyone", ".\\Everyone",
        "NULL SID", "LOCAL", "CONSOLE LOGON", "CREATOR OWNER", "CREATOR GROUP", "OWNER RIGHTS",
        "SYSTEM", "System", "NT AUTHORITY\\SYSTEM", "nt authority\\system", "LocalSystem", "NT AUTHORITY\\LocalSystem",
        "LOCAL SERVICE", "LocalService", "NT AUTHORITY\\LocalService", "NETWORK SERVICE", "NetworkService",
        "NT AUTHORITY", "NT AUTHORITY\\", "BUILTIN", "BUILTIN\\", "builtin\\administrators", "Administrators",
        "Users", "Guests", "Power Users", "BUILTIN\\Everyone",
        "INTERACTIVE", "NETWORK", "SERVICE", "BATCH", "Authenticated Users", "ANONYMOUS LOGON", "SELF",
        "RESTRICTED", "IUSR", "This Organization", "Local account", "DIALUP", "DIGEST AUTHENTICATION",
        "Mandatory Label", "Mandatory Label\\High Mandatory Level", "High Mandatory Level", "Low Mandatory Level",
        "ALL APPLICATION PACKAGES", "APPLICATION PACKAGE AUTHORITY", "NT SERVICE", "NT SERVICE\\ALL SERVICES",
        "Guest", "DefaultAccount", "WDAGUtilityAccount", "None", "", "\\", "nosuchaccount", "BUILTIN\\nosuchaccount",
        "nosuchdomain\\Users",
        "NT Pseudo Domain", "CREATOR OWNER SERVER", "CREATOR GROUP SERVER", "PROXY", "WRITE RESTRICTED", "Other Organization",
        "Print Operators", "NTLM Authentication", "ALL RESTRICTED APPLICATION PACKAGES", "Your Internet connection",
        "Authentication authority asserted identity", "Window Manager", "Window Manager\\Window Manager Group",
        "Window Manager Group", "NT VIRTUAL MACHINE", "NT VIRTUAL MACHINE\\Virtual Machines", "Virtual Machines",
        "ALL SERVICES", "Untrusted Mandatory Level", "NT AUTHORITY\\CREATOR OWNER", "NT AUTHORITY\\LOCAL", "BUILTIN\\SYSTEM", "\\SYSTEM",
        "\\Administrators", "\\Guest", "BUILTIN\\BUILTIN", "NT SERVICE\\NT SERVICE", "Window Manager\\Window Manager",
        "NT VIRTUAL MACHINE\\NT VIRTUAL MACHINE", "NT VIRTUAL MACHINE\\", "Mandatory Label\\Mandatory Label", "NT SERVICE\\",
        "Mandatory Label\\", "Window Manager\\", "NT Pseudo Domain\\", "\\BUILTIN", "Everyone\\Everyone", "BUILTIN\\Administrators ", "NT AUTHORITY\\Users", "BUILTIN\\Guest", "System Mandatory Level", "Medium Plus Mandatory Level",
    };
    DWORD i;
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        by_name(NAMES[i], NAMES[i]);
    }
    by_name("<machine>", machine);
    by_name("<user>", user);
    by_name("<machine>\\<user>", join(join(machine, "\\"), user));
    by_name("<machine>\\", join(machine, "\\"));
    by_name(".\\<user>", join(".\\", user));
    by_name("<machine>\\Users", join(machine, "\\Users"));
    by_name("BUILTIN\\<user>", join("BUILTIN\\", user));
    by_name("<machine>\\<machine>", join(join(machine, "\\"), machine));
}

/* 引く機械の名前 `system` ごとの答え。 */
static void system_name(const char *title, const char *system) {
    DWORD name_size = ROOM;
    DWORD domain_size = ROOM;
    DWORD use = 0;
    DWORD part = 18;
    BOOL result;
    build(sid, 5, 1, &part);
    SetLastError(MARK);
    result = LookupAccountSidA(system, sid, name, &name_size, domain, &domain_size, &use);
    looked(title, result, GetLastError());
    put("\r\n");
}

/* 引く機械の名前 `system` で名前 `account` を引く。 */
static void system_account(const char *title, const char *system, const char *account) {
    DWORD sid_size = sizeof found;
    DWORD domain_size = ROOM;
    DWORD use = 0;
    BOOL result;
    SetLastError(MARK);
    result = LookupAccountNameA(system, account, found, &sid_size, domain, &domain_size, &use);
    looked(title, result, GetLastError());
    put("\r\n");
}

static void systems(void) {
    system_account("system.account", machine, "SYSTEM");
    system_account("system.missing", machine, "nosuchaccount");
    system_name("system.empty", "");
    system_name("system.machine", machine);
    system_name("system.slashed", join("\\\\", machine));
}

static void sid_sizes(const char *title, const unsigned char *of, char *name_room, DWORD *name_size, char *domain_room, DWORD *domain_size, DWORD *use) {
    BOOL result;
    DWORD error;
    name[0] = domain[0] = 0x7A;
    name[1] = domain[1] = 0;
    SetLastError(MARK);
    result = LookupAccountSidA(NULL, of, name_room, name_size, domain_room, domain_size, use);
    error = GetLastError();
    looked(title, result, error);
    if (name_size != NULL) {
        put_value(" name_size", *name_size);
    }
    if (domain_size != NULL) {
        put_value(" domain_size", *domain_size);
    }
    put(" name=");
    put(name);
    put(" domain=");
    put(domain);
    put("\r\n");
}

/* SYSTEM (名前 6 文字、領域 12 文字) で入れ物の大きさを確かめる。 */
static void sizes(void) {
    static const DWORD NAME_ROOMS[] = {0, 6, 7};
    static const DWORD DOMAIN_ROOMS[] = {0, 12, 13};
    static unsigned char system_sid[80];
    DWORD part = 18;
    DWORD i;
    DWORD j;
    DWORD n;
    DWORD d;
    DWORD use;
    build(system_sid, 5, 1, &part);
    for (i = 0; i < 3; i++) {
        for (j = 0; j < 3; j++) {
            n = NAME_ROOMS[i];
            d = DOMAIN_ROOMS[j];
            sid_sizes("sizes", system_sid, name, &n, domain, &d, &use);
        }
    }
    n = d = 0;
    sid_sizes("sizes.null.rooms", system_sid, NULL, &n, NULL, &d, &use);
    n = d = 100;
    sid_sizes("sizes.null.name", system_sid, NULL, &n, domain, &d, &use);
    n = d = 100;
    sid_sizes("sizes.null.domain", system_sid, name, &n, NULL, &d, &use);
}

static void name_sizes(const char *title, DWORD sid_room, DWORD domain_room, void *sid_at, char *domain_at) {
    DWORD sid_size = sid_room;
    DWORD domain_size = domain_room;
    DWORD use = 0xCD;
    BOOL result;
    DWORD error;
    domain[0] = 0x7A;
    domain[1] = 0;
    found[0] = 0;
    SetLastError(MARK);
    result = LookupAccountNameA(NULL, "SYSTEM", sid_at, &sid_size, domain_at, &domain_size, &use);
    error = GetLastError();
    looked(title, result, error);
    put_value(" sid_size", sid_size);
    put_value(" domain_size", domain_size);
    put_value(" use", use);
    put_value(" first", found[0]);
    put(" domain=");
    put(domain);
    put("\r\n");
}

/* SYSTEM (SID 12 バイト、領域 12 文字) で入れ物の大きさを確かめる。 */
static void account_sizes(void) {
    static const DWORD SID_ROOMS[] = {0, 11, 12};
    static const DWORD DOMAIN_ROOMS[] = {0, 12, 13};
    DWORD i;
    DWORD j;
    for (i = 0; i < 3; i++) {
        for (j = 0; j < 3; j++) {
            name_sizes("name_sizes", SID_ROOMS[i], DOMAIN_ROOMS[j], found, domain);
        }
    }
    name_sizes("name_sizes.null.rooms", 0, 0, NULL, NULL);
}

static void invalid(void) {
    DWORD n;
    DWORD d;
    DWORD use;
    DWORD part = 18;
    build(sid, 5, 1, &part);
    sid[0] = 2;
    n = d = 100;
    sid_sizes("invalid.revision", sid, name, &n, domain, &d, &use);
    build(sid, 5, 1, &part);
    sid[1] = 16;
    n = d = 100;
    sid_sizes("invalid.count", sid, name, &n, domain, &d, &use);
}

/* LookupAccountSidLocal は、advapi32 が公開しているかを確かめる。 */
static void local(void) {
    static const char *const NAMES[] = {"LookupAccountSidLocalA", "LookupAccountSidLocalW"};
    void *advapi = GetModuleHandleA("advapi32.dll");
    DWORD i;
    for (i = 0; i < 2; i++) {
        put(NAMES[i]);
        put_value(" exported", (DWORD)(GetProcAddress(advapi, NAMES[i]) != NULL));
        put("\r\n");
    }
}

static void user_name(const char *title, DWORD room, WCHAR *at, BOOL null_size) {
    DWORD size = room;
    BOOL result;
    DWORD error;
    DWORD n = length(user);
    DWORD i;
    for (i = 0; i <= n + 1; i++) {
        wide_name[i] = 0x7A;
    }
    SetLastError(MARK);
    result = GetUserNameW(at, null_size ? NULL : &size);
    error = GetLastError();
    looked(title, result, error);
    /* 名前の長さは機械で違うので、長さとの差を書く。 */
    put_value(" size-length", size - length(user));
    put_value(" untouched", (DWORD)(wide_name[0] == 0x7A));
    put_value(" first", (DWORD)(wide_name[0] == 0 ? 0 : wide_name[0] == user[0] ? 1 : 2));
    put_value(" before_end", (DWORD)(wide_name[n - 1] == 0 ? 0 : wide_name[n - 1] == (unsigned char)user[n - 1] ? 1 : 2));
    put_value(" end", (DWORD)(wide_name[n] == 0 ? 0 : wide_name[n] == 0x7A ? 1 : 2));
    put("\r\n");
}

static void user_names(void) {
    DWORD n = length(user);
    user_name("user.big", ROOM, wide_name, 0);
    user_name("user.exact", n + 1, wide_name, 0);
    user_name("user.short", n, wide_name, 0);
    user_name("user.zero", 0, wide_name, 0);
    user_name("user.null", 0, NULL, 0);
}

static void privilege(const char *title, DWORD low, DWORD high, DWORD room, char *at) {
    LUID luid;
    DWORD size = room;
    BOOL result;
    DWORD error;
    luid.low = low;
    luid.high = high;
    name[0] = 0x7A;
    name[1] = 0;
    SetLastError(MARK);
    result = LookupPrivilegeNameA(NULL, &luid, at, &size);
    error = GetLastError();
    put(title);
    put_value(" low", low);
    looked("", result, error);
    put_value(" size", size);
    put(" name=");
    put(name);
    put("\r\n");
}

static void privileges(void) {
    DWORD i;
    DWORD size;
    LUID luid;
    BOOL result;
    for (i = 0; i <= 38; i++) {
        privilege("privilege", i, 0, ROOM, name);
    }
    privilege("privilege.high", 23, 1, ROOM, name);
    /* SeChangeNotifyPrivilege は 23 文字。 */
    privilege("privilege.exact", 23, 0, 24, name);
    privilege("privilege.short", 23, 0, 23, name);
    privilege("privilege.zero", 23, 0, 0, name);
    privilege("privilege.null", 23, 0, 0, NULL);
    luid.low = 23;
    luid.high = 0;
    size = ROOM;
    SetLastError(MARK);
    result = LookupPrivilegeNameW(NULL, &luid, wide_name, &size);
    looked("privilege.w", result, GetLastError());
    put_value(" size", size);
    narrow(name, wide_name);
    put(" name=");
    put(name);
    put("\r\n");
    size = 3;
    SetLastError(MARK);
    result = LookupPrivilegeNameW(NULL, &luid, wide_name, &size);
    looked("privilege.w.short", result, GetLastError());
    put_value(" size", size);
    put("\r\n");
}

void entry(void) {
    DWORD size = ROOM;
    DWORD sid_size = sizeof machine_sid;
    DWORD domain_size = ROOM;
    DWORD use = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("accounts: start\r\n");
    GetComputerNameA(machine, &size);
    size = ROOM;
    GetUserNameA(user, &size);
    LookupAccountNameA(NULL, machine, machine_sid, &sid_size, domain, &domain_size, &use);
    sid_size = sizeof user_sid;
    domain_size = ROOM;
    LookupAccountNameA(NULL, user, user_sid, &sid_size, domain, &domain_size, &use);
    put_value("user use", use);
    sid_size = sizeof machine_sid;
    domain_size = ROOM;
    LookupAccountNameA(NULL, machine, machine_sid, &sid_size, domain, &domain_size, &use);
    put_value(" machine use", use);
    put_value(" count", machine_sid[1]);
    put("\r\n");
    well_known();
    machine_accounts();
    names();
    systems();
    sizes();
    account_sizes();
    invalid();
    local();
    user_names();
    privileges();
    put("accounts: end\r\n");
    ExitProcess(42);
}
