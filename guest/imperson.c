/*
 * なりすましのトークン (advapi32 の ImpersonateSelf・OpenThreadToken・RevertToSelf・DuplicateToken・DuplicateTokenEx)。
 *
 * なりすます前後のスレッドのトークン、水準ごとの ImpersonateSelf、別のスレッド、複製したトークンの種類 (TokenType) と
 * 水準 (TokenImpersonationLevel)、権利の足りないハンドルへの答えを書く。
 */
#include "out.h"

IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI OpenThreadToken(HANDLE thread, DWORD access, BOOL self, HANDLE *token);
IMPORT BOOL WINAPI GetTokenInformation(HANDLE token, DWORD kind, void *buffer, DWORD length, DWORD *written);
IMPORT BOOL WINAPI ImpersonateSelf(DWORD level);
IMPORT BOOL WINAPI RevertToSelf(void);
IMPORT BOOL WINAPI DuplicateToken(HANDLE token, DWORD level, HANDLE *duplicate);
IMPORT BOOL WINAPI DuplicateTokenEx(HANDLE token, DWORD access, void *attributes, DWORD level, DWORD kind, HANDLE *duplicate);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetCurrentThread(void);
IMPORT HANDLE WINAPI CreateEventA(void *attributes, BOOL manual, BOOL state, const char *name);
IMPORT HANDLE WINAPI CreateThread(void *attributes, DWORD stack, DWORD (WINAPI *start)(void *), void *arg, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *attributes, DWORD disposition, DWORD flags, HANDLE model);
IMPORT BOOL WINAPI AdjustTokenPrivileges(HANDLE token, BOOL all, void *state, DWORD length, void *previous, DWORD *needed);
IMPORT BOOL WINAPI DuplicateHandle(HANDLE from, HANDLE handle, HANDLE to, HANDLE *out, DWORD access, BOOL inherit, DWORD options);

#define MARK 1234u
#define FILL 0xCDCDCDCDu
#define TOKEN_DUPLICATE 0x2u
#define TOKEN_QUERY 0x8u
#define TOKEN_TYPE 8u
#define TOKEN_LEVEL 9u

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void verdict(const char *name, BOOL got) {
    DWORD error = GetLastError();
    put(name);
    field("returned", (DWORD)got);
    field("error", error);
}

/* 種類と水準を問うた答え。 */
static void describe(const char *name, HANDLE token) {
    static const DWORD kinds[2] = {TOKEN_TYPE, TOKEN_LEVEL};
    int i;
    for (i = 0; i < 2; i++) {
        DWORD value = FILL, written = FILL;
        BOOL got;
        SetLastError(MARK);
        got = GetTokenInformation(token, kinds[i], &value, 4, &written);
        verdict(name, got);
        field("kind", kinds[i]);
        field("value", value);
        field("written", written);
        put("\r\n");
    }
}

/* 開いた答えと、受け取り先の様子 (2 は開いたハンドル)。 */
static void opened(const char *name, BOOL got, HANDLE token) {
    verdict(name, got);
    field("token", token == (HANDLE)FILL ? 0xCDu : token == NULL ? 0u : 2u);
    put("\r\n");
    if (got) {
        describe(name, token);
        CloseHandle(token);
    }
}

static void thread_token(const char *name, HANDLE thread, DWORD access, BOOL self) {
    HANDLE token = (HANDLE)FILL;
    BOOL got;
    SetLastError(MARK);
    got = OpenThreadToken(thread, access, self, &token);
    opened(name, got, token);
}

static void duplicate(const char *name, HANDLE from, DWORD level) {
    HANDLE token = (HANDLE)FILL;
    BOOL got;
    SetLastError(MARK);
    got = DuplicateToken(from, level, &token);
    opened(name, got, token);
}

static void duplicate_ex(const char *name, HANDLE from, DWORD access, DWORD level, DWORD kind) {
    HANDLE token = (HANDLE)FILL;
    BOOL got;
    SetLastError(MARK);
    got = DuplicateTokenEx(from, access, NULL, level, kind, &token);
    field("level", level);
    field("type", kind);
    put("\r\n");
    opened(name, got, token);
}

static void revert(const char *name) {
    SetLastError(MARK);
    verdict(name, RevertToSelf());
    put("\r\n");
}

static void short_query(const char *name, HANDLE token, DWORD kind, DWORD length) {
    DWORD value = FILL, written = FILL;
    BOOL got;
    SetLastError(MARK);
    got = GetTokenInformation(token, kind, &value, length, &written);
    verdict(name, got);
    field("kind", kind);
    field("value", value);
    field("written", written);
    put("\r\n");
}

static DWORD WINAPI idle_thread(void *arg) {
    (void)arg;
    return 0;
}

static DWORD WINAPI other_thread(void *arg) {
    (void)arg;
    thread_token("other", GetCurrentThread(), TOKEN_QUERY, 0);
    return 0;
}

void entry(void) {
    static const DWORD levels[6] = {0, 1, 2, 3, 4, 0xFFFFFFFFu};
    HANDLE process = NULL, narrow = NULL, held = NULL, identify = NULL, event, thread;
    DWORD id, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imperson: start\r\n");
    event = CreateEventA(NULL, 1, 0, NULL);
    thread_token("none", GetCurrentThread(), TOKEN_QUERY, 0);
    thread_token("none.self", GetCurrentThread(), TOKEN_QUERY, 1);
    thread_token("none.null", NULL, TOKEN_QUERY, 0);
    thread_token("none.event", event, TOKEN_QUERY, 0);
    revert("revert.none");

    for (i = 0; i < 6; i++) {
        SetLastError(MARK);
        verdict("impersonate", ImpersonateSelf(levels[i]));
        field("level", levels[i]);
        put("\r\n");
        thread_token("after", GetCurrentThread(), TOKEN_QUERY, 0);
        thread_token("after.self", GetCurrentThread(), TOKEN_QUERY, 1);
        revert("revert");
    }

    ImpersonateSelf(2);
    thread_token("access.none", GetCurrentThread(), 0, 0);
    thread_token("thread.event", event, TOKEN_QUERY, 0);
    thread_token("thread.null", NULL, TOKEN_QUERY, 0);
    thread = CreateThread(NULL, 0, other_thread, NULL, 0, &id);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 0, &held);
    revert("revert.held");
    describe("held", held);
    thread_token("reverted", GetCurrentThread(), TOKEN_QUERY, 0);

    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &process);
    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &narrow);
    describe("process", process);
    for (i = 0; i < 6; i++) {
        field("level", levels[i]);
        put("\r\n");
        duplicate("duplicate", process, levels[i]);
    }
    duplicate("duplicate.narrow", narrow, 2);
    duplicate("duplicate.event", event, 2);
    duplicate("duplicate.null", NULL, 2);
    CloseHandle(narrow);
    duplicate("duplicate.closed", narrow, 2);

    for (i = 0; i < 4; i++) {
        duplicate_ex("ex.kind", process, 0, 2, i);
    }
    duplicate_ex("ex.level", process, 0, 4, 2);
    duplicate_ex("ex.level.primary", process, 0, 4, 1);
    duplicate_ex("ex.query", process, TOKEN_QUERY, 2, 2);
    duplicate_ex("ex.narrow", process, TOKEN_DUPLICATE, 2, 2);
    duplicate_ex("ex.event", event, 0, 2, 2);

    DuplicateTokenEx(process, 0, NULL, 1, 2, &identify);
    duplicate("from.identify.up", identify, 2);
    duplicate("from.identify.same", identify, 1);
    duplicate("from.identify.down", identify, 0);
    duplicate_ex("from.identify.primary", identify, 0, 0, 1);
    /* 調べる順。 */
    thread_token("order.none.access", GetCurrentThread(), 0, 0);
    ImpersonateSelf(1);
    thread_token("order.identify.access", GetCurrentThread(), 0, 0);
    thread_token("order.identify.event", event, TOKEN_QUERY, 0);
    revert("revert.order");
    ImpersonateSelf(0);
    thread_token("order.anonymous.access", GetCurrentThread(), 0, 0);
    revert("revert.order");
    duplicate("order.event.level", event, 4);
    CloseHandle(process);
    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &narrow);
    duplicate("order.narrow.level", narrow, 4);
    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &process);
    duplicate_ex("order.event.kind", event, 0, 4, 3);
    duplicate_ex("order.level.kind", process, 0, 4, 3);
    duplicate_ex("order.narrow.kind", narrow, 0, 2, 3);
    duplicate_ex("order.identify.kind", identify, 0, 2, 3);
    duplicate_ex("order.identify.primary", identify, 0, 2, 1);
    duplicate_ex("impersonation.primary", process, 0, 2, 2);
    {
        HANDLE full = NULL;
        DuplicateTokenEx(process, 0, NULL, 2, 2, &full);
        duplicate_ex("from.impersonation.primary", full, 0, 0, 1);
        duplicate("from.impersonation.up", full, 3);
        CloseHandle(full);
    }

    short_query("short.type", process, TOKEN_TYPE, 3);
    short_query("short.type.zero", process, TOKEN_TYPE, 0);
    short_query("short.level.primary", process, TOKEN_LEVEL, 0);
    short_query("short.level", identify, TOKEN_LEVEL, 3);
    short_query("short.type.narrow", GetCurrentProcess(), TOKEN_TYPE, 4);
    {
        HANDLE copy = NULL;
        DuplicateTokenEx(process, TOKEN_DUPLICATE, NULL, 2, 2, &copy);
        short_query("short.denied", copy, TOKEN_TYPE, 0);
        CloseHandle(copy);
    }

    /* 本物のスレッドのハンドル。 */
    ImpersonateSelf(2);
    thread = CreateThread(NULL, 0, idle_thread, NULL, 0, &id);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    thread_token("ended.thread", thread, TOKEN_QUERY, 0);
    {
        static const DWORD accesses[4] = {0x100000u, 0x40u, 0x800u, 0x1u};
        HANDLE copy = NULL;
        DuplicateHandle(GetCurrentProcess(), GetCurrentThread(), GetCurrentProcess(), &copy, 0, 0, 2);
        thread_token("self.handle", copy, TOKEN_QUERY, 0);
        CloseHandle(copy);
        thread_token("self.closed", copy, TOKEN_QUERY, 0);
        for (i = 0; i < 4; i++) {
            copy = NULL;
            DuplicateHandle(GetCurrentProcess(), GetCurrentThread(), GetCurrentProcess(), &copy, accesses[i], 0, 0);
            field("access", accesses[i]);
            put("\r\n");
            thread_token("self.limited", copy, TOKEN_QUERY, 0);
            CloseHandle(copy);
        }
    }
    revert("revert.end");
    /* なりすましの失敗と重ね掛け。 */
    ImpersonateSelf(2);
    SetLastError(MARK);
    verdict("again.bad", ImpersonateSelf(4));
    put("\r\n");
    thread_token("again.kept", GetCurrentThread(), TOKEN_QUERY, 0);
    for (i = 0; i < 2; i++) {
        HANDLE mine = NULL, made;
        revert("revert.under");
        ImpersonateSelf(i);
        field("level", i);
        put("\r\n");
        SetLastError(MARK);
        verdict("under.process", OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mine));
        put("\r\n");
        SetLastError(MARK);
        made = CreateEventA(NULL, 1, 0, NULL);
        verdict("under.event", made != NULL);
        put("\r\n");
        SetLastError(MARK);
        made = CreateFileA("imperson.tmp", 0x40000000u, 0, NULL, 2, 0x80u, NULL);
        verdict("under.file", made != (HANDLE)0xFFFFFFFFu);
        put("\r\n");
        if (made != (HANDLE)0xFFFFFFFFu) {
            CloseHandle(made);
        }
        SetLastError(MARK);
        verdict("under.again", ImpersonateSelf(2));
        put("\r\n");
        thread_token("under.after", GetCurrentThread(), TOKEN_QUERY, 0);
    }
    revert("revert.under");

    /* 権利の読み替え。 */
    {
        static const DWORD asked[5] = {0x02000000u, 0x80000000u, 0x40000000u, 0x20000000u, 0x10000000u};
        for (i = 0; i < 5; i++) {
            HANDLE wide = NULL;
            field("asked", asked[i]);
            SetLastError(MARK);
            verdict(" open", OpenProcessToken(GetCurrentProcess(), asked[i], &wide));
            put("\r\n");
            short_query("asked.query", wide, TOKEN_TYPE, 4);
            duplicate("asked.duplicate", wide, 2);
            {
                DWORD none[3] = {0, 0, 0};
                SetLastError(MARK);
                verdict("asked.adjust", AdjustTokenPrivileges(wide, 0, none, 0, NULL, NULL));
                put("\r\n");
            }
            CloseHandle(wide);
        }
    }
    {
        HANDLE copy = NULL;
        DuplicateToken(process, 2, &copy);
        duplicate("again.copy", copy, 2);
        duplicate_ex("again.copy.primary", copy, 0, 2, 1);
        CloseHandle(copy);
    }

    /* 疑似ハンドル。 */
    for (i = 4; i < 7; i++) {
        HANDLE pseudo = (HANDLE)(0u - i);
        field("pseudo", i);
        put("\r\n");
        short_query("pseudo.type", pseudo, TOKEN_TYPE, 4);
        ImpersonateSelf(2);
        short_query("pseudo.impersonating.type", pseudo, TOKEN_TYPE, 4);
        short_query("pseudo.impersonating.level", pseudo, TOKEN_LEVEL, 4);
        duplicate("pseudo.duplicate", pseudo, 2);
        revert("revert.pseudo");
    }
    put("imperson: end\r\n");
    ExitProcess(42);
}
