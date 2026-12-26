/*
 * WinVerifyTrust (WINTRUST_ACTION_GENERIC_VERIFY_V2) の答え。署名の無いファイル・信頼されていない根の署名・中身や署名を
 * 書き換えたファイル・読めないファイルで、戻り値と最後のエラーと状態のハンドルを出す。番地は出さない。
 */
#include "out.h"
typedef unsigned short WCHAR16;

typedef struct {
    DWORD size;
    const WCHAR16 *path;
    HANDLE file;
    const void *subject;
} FILE_INFO;
typedef struct {
    DWORD size;
    void *policy_data;
    void *sip_data;
    DWORD ui;
    DWORD revocation;
    DWORD choice;
    const FILE_INFO *file;
    DWORD state_action;
    HANDLE state;
    const WCHAR16 *url;
    DWORD flags;
    DWORD context;
} TRUST_DATA;
typedef struct {
    DWORD a;
    unsigned short b, c;
    unsigned char d[8];
} ACTION;

IMPORT long WINAPI WinVerifyTrust(HANDLE window, const ACTION *action, TRUST_DATA *data);

static const ACTION GENERIC_VERIFY_V2 = {0x00aac56bu, 0xcd44, 0x11d0, {0x8c, 0xc2, 0x00, 0xc0, 0x4f, 0xc2, 0x95, 0xee}};
static void verify(const char *name, const WCHAR16 *path, DWORD state_action) {
    FILE_INFO file = {sizeof file, path, NULL, NULL};
    /* WTD_UI_NONE・WTD_REVOKE_NONE・WTD_CHOICE_FILE・WTD_CACHE_ONLY_URL_RETRIEVAL。 */
    TRUST_DATA data = {sizeof data, NULL, NULL, 2u, 0, 1u, &file, state_action, NULL, NULL, 0x1000u, 0};
    SetLastError(0x55u);
    long result = WinVerifyTrust(NULL, &GENERIC_VERIFY_V2, &data);
    DWORD error = GetLastError();
    put(name);
    put("\r\n");
    line(" result", (DWORD)result);
    line(" error", error);
    line(" state", data.state != NULL);
    if (state_action == 1u) {
        data.state_action = 2u;
        SetLastError(0x55u);
        line(" close", (DWORD)WinVerifyTrust(NULL, &GENERIC_VERIFY_V2, &data));
        line(" close_error", GetLastError());
        line(" close_state", data.state != NULL);
    }
}

/* WinVerifyTrust が読み込む DLL (呼ぶ前後で読み込まれているもの)。 */
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

static void loaded(const char *when) {
    static const char *const NAMES[] = {
        "advapi32.dll", "bcrypt.dll", "bcryptprimitives.dll", "crypt32.dll", "cryptbase.dll", "cryptnet.dll", "cryptsp.dll",
        "gdi32.dll", "imagehlp.dll", "msasn1.dll", "mssign32.dll", "mssip32.dll", "msvcrt.dll", "ncrypt.dll", "ntasn1.dll",
        "ole32.dll", "rpcrt4.dll", "rsaenh.dll", "sechost.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "user32.dll",
        "userenv.dll", "wintrust.dll",
    };
    put(when);
    for (DWORD i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        if (GetModuleHandleA(NAMES[i]) != NULL) {
            put(" ");
            put(NAMES[i]);
        }
    }
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    loaded("before");
    verify("pwsh", L"C:\\Program Files\\PowerShell\\7\\pwsh.exe", 0);
    verify("git", L"C:\\Program Files\\Git\\cmd\\git.exe", 0);
    verify("node", L"C:\\Program Files\\nodejs\\node.exe", 0);
    verify("dotnet", L"C:\\Program Files\\dotnet\\dotnet.exe", 0);
    verify("explorer", L"C:\\Windows\\explorer.exe", 0);
    loaded("after");
    verify("pwsh_state", L"C:\\Program Files\\PowerShell\\7\\pwsh.exe", 1u);
    verify("git_state", L"C:\\Program Files\\Git\\cmd\\git.exe", 1u);
    ExitProcess(42);
}
