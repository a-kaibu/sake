/*
 * LSA の問い合わせ (LsaQueryInformationPolicy・LsaEnumerateAccountRights・LsaLookupNames・LsaLookupNames2・LsaLookupSids)。
 * 機械の名前と機械の SID は機械ごとに違うので、同じかだけを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    DWORD length;
    HANDLE root;
    void *name;
    DWORD attributes;
    void *security;
    void *quality;
} OBJECT_ATTRIBUTES;

typedef struct {
    unsigned short length, room;
    WCHAR *buffer;
} UNICODE;

typedef struct {
    UNICODE name;
    unsigned char *sid;
} TRUST;

typedef struct {
    DWORD entries;
    TRUST *domains;
} DOMAINS;

typedef struct {
    DWORD use;
    DWORD rid;
    int domain;
} TRANSLATED_SID;

typedef struct {
    DWORD use;
    unsigned char *sid;
    int domain;
    DWORD flags;
} TRANSLATED_SID2;

typedef struct {
    DWORD use;
    UNICODE name;
    int domain;
} TRANSLATED_NAME;

typedef struct {
    UNICODE name;
    UNICODE dns_domain;
    UNICODE dns_forest;
    unsigned char guid[16];
    unsigned char *sid;
} DNS_INFO;

IMPORT LONG WINAPI LsaOpenPolicy(const void *system, const OBJECT_ATTRIBUTES *attributes, DWORD access, HANDLE *policy);
IMPORT LONG WINAPI LsaClose(HANDLE policy);
IMPORT LONG WINAPI LsaFreeMemory(void *memory);
IMPORT LONG WINAPI LsaQueryInformationPolicy(HANDLE policy, int kind, void **buffer);
IMPORT LONG WINAPI LsaEnumerateAccountRights(HANDLE policy, const void *sid, UNICODE **rights, DWORD *count);
IMPORT LONG WINAPI LsaLookupNames(HANDLE policy, DWORD count, const UNICODE *names, DOMAINS **domains, TRANSLATED_SID **sids);
IMPORT LONG WINAPI LsaLookupNames2(HANDLE policy, DWORD flags, DWORD count, const UNICODE *names, DOMAINS **domains, TRANSLATED_SID2 **sids);
IMPORT LONG WINAPI LsaLookupSids(HANDLE policy, DWORD count, const void *const *sids, DOMAINS **domains, TRANSLATED_NAME **names);
IMPORT BOOL WINAPI GetComputerNameExW(int format, WCHAR *name, DWORD *size);
IMPORT BOOL WINAPI GetUserNameW(WCHAR *name, DWORD *size);
IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT __SIZE_TYPE__ WINAPI HeapSize(HANDLE heap, DWORD flags, const void *memory);

static WCHAR computer[64];
static WCHAR user[260];
static DWORD computer_length;
static DWORD user_length;
/* 機械の SID の部分 (最初の LsaQueryInformationPolicy で読む)。 */
static unsigned char machine[24];

static DWORD units(const WCHAR *text) {
    DWORD n = 0;
    while (text[n] != 0) {
        n++;
    }
    return n;
}

static int same_text(const UNICODE *value, const WCHAR *text, DWORD length) {
    DWORD i;
    if (value->length != length * 2) {
        return 0;
    }
    for (i = 0; i < length; i++) {
        if (value->buffer[i] != text[i]) {
            return 0;
        }
    }
    return 1;
}

static void text(const char *name, const UNICODE *value) {
    char narrow[128];
    DWORD i;
    put(name);
    put("=");
    if (same_text(value, computer, computer_length)) {
        put("<computer>");
    } else if (same_text(value, user, user_length)) {
        put("<user>");
    } else {
        for (i = 0; i < value->length / 2u && i < 127; i++) {
            narrow[i] = (char)value->buffer[i];
        }
        narrow[i] = 0;
        put("[");
        put(narrow);
        put("]");
    }
    put("\r\n");
    line(" room over", value->buffer == NULL ? 0xFFFFFFFF : (DWORD)(value->room - value->length));
}

/* 機械の SID とその下の SID は、機械の部分を書かない。 */
static void sid(const char *name, const unsigned char *value) {
    DWORD i, count;
    put(name);
    put("=");
    if (value == NULL) {
        put("null\r\n");
        return;
    }
    count = value[1];
    if (count >= 4 && machine[1] == 4) {
        int local = 1;
        for (i = 2; i < 24; i++) {
            if (value[i] != machine[i]) {
                local = 0;
            }
        }
        if (local) {
            put("<machine>");
            for (i = 4; i < count; i++) {
                put(" ");
                put_hex(*(const DWORD *)(value + 8 + i * 4));
            }
            put("\r\n");
            return;
        }
    }
    put_hex(value[0] | (count << 8) | ((DWORD)value[7] << 16));
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(*(const DWORD *)(value + 8 + i * 4));
    }
    put("\r\n");
}

static HANDLE open_policy(DWORD access) {
    OBJECT_ATTRIBUTES attributes = {sizeof attributes, 0, 0, 0, 0, 0};
    HANDLE policy = NULL;
    line("open", (DWORD)LsaOpenPolicy(NULL, &attributes, access, &policy));
    return policy;
}

static void query(HANDLE policy, int kind) {
    void *buffer = (void *)1;
    LONG status;
    line("class", (DWORD)kind);
    SetLastError(0x1234);
    status = LsaQueryInformationPolicy(policy, kind, &buffer);
    line(" status", (DWORD)status);
    line(" error", GetLastError());
    line(" buffer", buffer == NULL ? 0 : buffer == (void *)1 ? 1 : 2);
    if (status != 0) {
        return;
    }
    if (kind == 3 || kind == 5 || kind == 14) {
        const TRUST *info = buffer;
        text(" name", &info->name);
        sid(" sid", info->sid);
    } else if (kind == 7) {
        const UNICODE *source = buffer;
        text(" source", &source[0]);
        text(" account", &source[1]);
    } else if (kind == 8) {
        const __SIZE_TYPE__ *quota = buffer;
        DWORD i;
        for (i = 0; i < 5; i++) {
            line(" limit", (DWORD)quota[i]);
        }
        line(" time low", ((const DWORD *)(quota + 5))[0]);
        line(" time high", ((const DWORD *)(quota + 5))[1]);
    } else if (kind == 15) {
        const struct {
            DWORD rid;
            unsigned char *sid;
        } *account = buffer;
        line(" rid", account->rid);
        sid(" sid", account->sid);
    } else if (kind == 12) {
        const DNS_INFO *info = buffer;
        DWORD i, zero = 1;
        text(" name", &info->name);
        text(" dns", &info->dns_domain);
        text(" forest", &info->dns_forest);
        for (i = 0; i < 16; i++) {
            if (info->guid[i] != 0) {
                zero = 0;
            }
        }
        line(" guid zero", zero);
        sid(" sid", info->sid);
    } else if (kind == 6) {
        line(" role", *(const DWORD *)buffer);
    } else if (kind == 16) {
        const DWORD *words = buffer;
        DWORD size = (DWORD)HeapSize(GetProcessHeap(), 0, buffer), i;
        line(" size", size);
        for (i = 0; i < size / 4 && i < 64; i++) {
            /* 中を指す番地は、先頭からの位置で書く。 */
            if (words[i] - (DWORD)(__SIZE_TYPE__)buffer < size) {
                line(" offset", words[i] - (DWORD)(__SIZE_TYPE__)buffer);
            } else {
                line(" word", words[i]);
            }
        }
    }
    line(" free", (DWORD)LsaFreeMemory(buffer));
}

static void queries(void) {
    static const DWORD ACCESS[] = {0x1, 0x800};
    int a, kind;
    HANDLE policy;
    void *buffer = NULL;
    for (a = 0; a < 2; a++) {
        line("access", ACCESS[a]);
        policy = open_policy(ACCESS[a]);
        for (kind = 0; kind <= 16; kind++) {
            query(policy, kind);
        }
        LsaClose(policy);
    }
    line("null policy", (DWORD)LsaQueryInformationPolicy(NULL, 5, &buffer));
    line("closed policy", (DWORD)LsaQueryInformationPolicy(policy, 5, &buffer));
}

static void rights(HANDLE policy, const char *name, const unsigned char *account) {
    UNICODE *list = (UNICODE *)(void *)1;
    DWORD count = 0x5555, i;
    LONG status;
    put(name);
    put("\r\n");
    SetLastError(0x1234);
    status = LsaEnumerateAccountRights(policy, account, &list, &count);
    line(" status", (DWORD)status);
    line(" error", GetLastError());
    line(" list", list == NULL ? 0 : list == (UNICODE *)(void *)1 ? 1 : 2);
    line(" count", count);
    if (status == 0) {
        for (i = 0; i < count; i++) {
            text(" right", &list[i]);
        }
        line(" free", (DWORD)LsaFreeMemory(list));
    }
}

static const unsigned char USERS[] = {1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 33, 2, 0, 0};
static const unsigned char ADMINISTRATORS[] = {1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0};
static const unsigned char EVERYONE[] = {1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0};
static const unsigned char SYSTEM_SID[] = {1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0};
static const unsigned char SERVICE[] = {1, 1, 0, 0, 0, 0, 0, 5, 6, 0, 0, 0};
static const unsigned char MEDIUM[] = {1, 1, 0, 0, 0, 0, 0, 16, 0, 32, 0, 0};
static const unsigned char UNKNOWN[] = {1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 231, 3, 0, 0};
static const unsigned char STRANGE[] = {1, 1, 0, 0, 0, 0, 0, 9, 7, 0, 0, 0};

static void enumerations(void) {
    static const DWORD ACCESS[] = {0x800, 0x1, 0x801};
    int a;
    for (a = 0; a < 3; a++) {
        HANDLE policy;
        line("access", ACCESS[a]);
        policy = open_policy(ACCESS[a]);
        rights(policy, "users", USERS);
        rights(policy, "administrators", ADMINISTRATORS);
        rights(policy, "everyone", EVERYONE);
        rights(policy, "system", SYSTEM_SID);
        rights(policy, "service", SERVICE);
        rights(policy, "unknown", UNKNOWN);
        LsaClose(policy);
        rights(policy, "closed", USERS);
    }
    rights(NULL, "null", USERS);
}

static void referenced(const DOMAINS *domains) {
    DWORD i;
    if (domains == NULL) {
        line(" domains", 0xFFFFFFFF);
        return;
    }
    line(" domains", domains->entries);
    for (i = 0; i < domains->entries; i++) {
        text(" domain", &domains->domains[i].name);
        sid(" domain sid", domains->domains[i].sid);
    }
}

static void unicode(UNICODE *to, WCHAR *from) {
    DWORD n = units(from);
    to->buffer = from;
    to->length = (unsigned short)(n * 2);
    to->room = (unsigned short)(n * 2 + 2);
}

static void names_of(HANDLE policy, const UNICODE *names, DWORD count, int second) {
    DOMAINS *domains = (DOMAINS *)(void *)1;
    void *sids = (void *)1;
    DWORD i;
    LONG status;
    SetLastError(0x1234);
    if (second) {
        status = LsaLookupNames2(policy, 0, count, names, &domains, (TRANSLATED_SID2 **)&sids);
    } else {
        status = LsaLookupNames(policy, count, names, &domains, (TRANSLATED_SID **)&sids);
    }
    line(" status", (DWORD)status);
    line(" error", GetLastError());
    line(" domains given", domains == NULL ? 0 : domains == (DOMAINS *)(void *)1 ? 1 : 2);
    line(" sids given", sids == NULL ? 0 : sids == (void *)1 ? 1 : 2);
    if (domains != NULL && domains != (DOMAINS *)(void *)1) {
        referenced(domains);
        if (sids != NULL && sids != (void *)1) {
            for (i = 0; i < count; i++) {
                line(" index", i);
                if (second) {
                    const TRANSLATED_SID2 *found = (const TRANSLATED_SID2 *)sids + i;
                    line(" use", found->use);
                    line(" domain", (DWORD)found->domain);
                    line(" flags", found->flags);
                    sid(" sid", found->sid);
                } else {
                    const TRANSLATED_SID *found = (const TRANSLATED_SID *)sids + i;
                    line(" use", found->use);
                    line(" domain", (DWORD)found->domain);
                    line(" rid", found->rid);
                }
            }
            LsaFreeMemory(sids);
        }
        LsaFreeMemory(domains);
    }
}

static WCHAR qualified[320];

static void lookups(void) {
    static WCHAR users[] = L"Users", builtin[] = L"BUILTIN", full[] = L"builtin\\administrators", everyone[] = L"Everyone",
                 system_name[] = L"SYSTEM", authority[] = L"NT AUTHORITY\\SYSTEM", nothing[] = L"no-such-name", empty[] = L"",
                 medium[] = L"Medium Mandatory Level", nt[] = L"NT AUTHORITY", service[] = L"SERVICE", guest[] = L"Guest";
    WCHAR *all[] = {users, builtin, full, everyone, system_name, authority, nothing, empty, medium, nt, service, computer, guest, qualified};
    UNICODE names[14];
    HANDLE policy, limited;
    DWORD i, n, j;
    int second;
    for (n = 0; computer[n] != 0; n++) {
        qualified[n] = computer[n];
    }
    qualified[n++] = L'\\';
    for (j = 0; guest[j] != 0; j++) {
        qualified[n++] = guest[j];
    }
    for (i = 0; i < 14; i++) {
        unicode(&names[i], all[i]);
    }
    policy = open_policy(0x800);
    limited = open_policy(0x1);
    for (second = 0; second < 2; second++) {
        line("lookup names", (DWORD)second);
        for (i = 0; i < 14; i++) {
            line("name", i);
            names_of(policy, &names[i], 1, second);
        }
        line("all", 0);
        names_of(policy, names, 14, second);
        line("two found", 0);
        names_of(policy, names, 2, second);
        line("none found", 0);
        names_of(policy, names + 6, 1, second);
        line("zero count", 0);
        names_of(policy, names, 0, second);
        line("limited", 0);
        names_of(limited, names, 1, second);
        line("null policy", 0);
        names_of(NULL, names, 1, second);
    }
    LsaClose(policy);
    LsaClose(limited);
}

static void accounts_of(HANDLE policy, const void *const *sids, DWORD count) {
    DOMAINS *domains = (DOMAINS *)(void *)1;
    TRANSLATED_NAME *names = (TRANSLATED_NAME *)(void *)1;
    DWORD i;
    LONG status;
    SetLastError(0x1234);
    status = LsaLookupSids(policy, count, sids, &domains, &names);
    line(" status", (DWORD)status);
    line(" error", GetLastError());
    line(" domains given", domains == NULL ? 0 : domains == (DOMAINS *)(void *)1 ? 1 : 2);
    line(" names given", names == NULL ? 0 : names == (TRANSLATED_NAME *)(void *)1 ? 1 : 2);
    if (domains != NULL && domains != (DOMAINS *)(void *)1) {
        referenced(domains);
        if (names != NULL && names != (TRANSLATED_NAME *)(void *)1) {
            for (i = 0; i < count; i++) {
                line(" index", i);
                line(" use", names[i].use);
                line(" domain", (DWORD)names[i].domain);
                text(" name", &names[i].name);
            }
            LsaFreeMemory(names);
        }
        LsaFreeMemory(domains);
    }
}

static void sid_lookups(void) {
    static unsigned char own[28], unmapped[28];
    const void *all[11] = {USERS, ADMINISTRATORS, EVERYONE, SYSTEM_SID, SERVICE, MEDIUM, UNKNOWN, STRANGE, machine, own, unmapped};
    HANDLE policy, limited;
    DWORD i;
    for (i = 0; i < 24; i++) {
        own[i] = machine[i];
        unmapped[i] = machine[i];
    }
    /* 組み込みの Guest (501) と、居ない利用者 (999999)。CI の実行する利用者は 500 なので避ける。 */
    own[1] = unmapped[1] = 5;
    *(DWORD *)(own + 24) = 501;
    *(DWORD *)(unmapped + 24) = 999999;
    policy = open_policy(0x800);
    limited = open_policy(0x1);
    for (i = 0; i < 11; i++) {
        line("sid", i);
        accounts_of(policy, &all[i], 1);
    }
    line("all", 0);
    accounts_of(policy, all, 11);
    line("none found", 0);
    accounts_of(policy, all + 7, 1);
    line("zero count", 0);
    accounts_of(policy, all, 0);
    line("limited", 0);
    accounts_of(limited, all, 1);
    line("null policy", 0);
    accounts_of(NULL, all, 1);
    LsaClose(policy);
    LsaClose(limited);
}

/* 後の組で使う機械の SID を読む。 */
static void learn_machine(void) {
    HANDLE policy = open_policy(0x1);
    TRUST *info = NULL;
    if (LsaQueryInformationPolicy(policy, 5, (void **)&info) == 0 && info->sid != NULL && info->sid[1] == 4) {
        DWORD i;
        for (i = 0; i < 24; i++) {
            machine[i] = info->sid[i];
        }
        LsaFreeMemory(info);
    }
    LsaClose(policy);
}

void entry(void) {
    DWORD size = 64;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetComputerNameExW(0, computer, &size);
    computer_length = units(computer);
    size = 260;
    GetUserNameW(user, &size);
    user_length = units(user);
    learn_machine();
    queries();
    enumerations();
    lookups();
    sid_lookups();
    put("finished\r\n");
    ExitProcess(42);
}
