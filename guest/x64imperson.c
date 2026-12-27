/*
 * x64 のなりすましのトークン (ImpersonateSelf・OpenThreadToken・RevertToSelf・DuplicateToken・DuplicateTokenEx)。
 * トークンのハンドルの受け取り先は 8 バイトで、SECURITY_ATTRIBUTES は記述子が 8 バイト目から。
 * ハンドルの値は実行ごとに違うので、受け取り先に書かれたか (そのまま・0・ほかの値) だけを書く。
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

#define MARK 1234u
#define UNTOUCHED ((HANDLE)(__UINTPTR_TYPE__)0xCDCDCDCDCDCDCDCDull)
#define TOKEN_ALL 0xF01FFu
#define TOKEN_QUERY 0x8u
#define TOKEN_TYPE 8u
#define TOKEN_LEVEL 9u

typedef struct {
    DWORD length;
    void *descriptor;
    BOOL inherit;
} Attributes;

static void verdict(const char *name, BOOL got) {
    DWORD error = GetLastError();
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void received(const char *name, BOOL got, HANDLE token) {
    DWORD kinds[2] = {TOKEN_TYPE, TOKEN_LEVEL};
    DWORD i;
    verdict(name, got);
    line("  receiver", token == UNTOUCHED ? 1u : token == NULL ? 0u : 2u);
    if (token == UNTOUCHED || token == NULL) {
        return;
    }
    for (i = 0; i < 2; i++) {
        DWORD value = 0xCDCDCDCDu, written = 0xCDCDCDCDu;
        SetLastError(MARK);
        verdict("  query", GetTokenInformation(token, kinds[i], &value, 4, &written));
        line("  value", value);
        line("  written", written);
    }
}

static void thread_token(const char *name, DWORD access) {
    HANDLE token = UNTOUCHED;
    BOOL got;
    SetLastError(MARK);
    got = OpenThreadToken(GetCurrentThread(), access, TRUE, &token);
    received(name, got, token);
}

static void copy(const char *name, HANDLE from, DWORD level) {
    HANDLE token = UNTOUCHED;
    BOOL got;
    SetLastError(MARK);
    got = DuplicateToken(from, level, &token);
    received(name, got, token);
}

static void copy_ex(const char *name, HANDLE from, void *attributes, DWORD kind) {
    HANDLE token = UNTOUCHED;
    BOOL got;
    SetLastError(MARK);
    got = DuplicateTokenEx(from, 0, attributes, 2, kind, &token);
    received(name, got, token);
}

void entry(void) {
    static Attributes attributes = {sizeof(Attributes), NULL, FALSE};
    HANDLE process = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64imperson: start\r\n");
    OpenProcessToken(GetCurrentProcess(), TOKEN_ALL, &process);
    thread_token("none", TOKEN_QUERY);
    copy("copy", process, 2);
    copy("copy.badlevel", process, 4);
    copy("copy.badhandle", NULL, 2);
    copy_ex("ex", process, NULL, 1);
    copy_ex("ex.attributes", process, &attributes, 2);
    SetLastError(MARK);
    verdict("impersonate.bad", ImpersonateSelf(4));
    SetLastError(MARK);
    verdict("impersonate", ImpersonateSelf(2));
    thread_token("worn", TOKEN_QUERY);
    thread_token("worn.noaccess", 0);
    SetLastError(MARK);
    verdict("revert", RevertToSelf());
    thread_token("reverted", TOKEN_QUERY);
    put("x64imperson: end\r\n");
    ExitProcess(42);
}
