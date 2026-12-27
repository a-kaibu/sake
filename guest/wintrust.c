/*
 * WinVerifyTrust (WINTRUST_ACTION_GENERIC_VERIFY_V2) の答え。署名の無いファイル・信頼されていない根の署名・中身や署名を
 * 書き換えたファイル・読めないファイルで、戻り値と最後のエラーと状態のハンドルを出す。番地は出さない。
 */
#include "signed.h"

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
/* CertQueryObject と違い、WinVerifyTrust はファイルの道を UTF-16 で受ける。 */
static unsigned char copy[8192];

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

static DWORD word(const unsigned char *at) {
    return (DWORD)at[0] | (DWORD)at[1] << 8 | (DWORD)at[2] << 16 | (DWORD)at[3] << 24;
}

/* SIGNED の写しの `at` の 1 バイトを反転して `name` に書く。 */
static void flipped(const char *name, DWORD at) {
    for (DWORD i = 0; i < sizeof SIGNED; i++) {
        copy[i] = SIGNED[i];
    }
    copy[at] ^= 0xffu;
    write_file(name, copy, sizeof SIGNED);
}

/* SIGNED の中で `bytes` が最後に現れる位置。 */
static DWORD last_of(const unsigned char *bytes, DWORD count) {
    DWORD found = 0;
    for (DWORD at = 0; at + count <= sizeof SIGNED; at++) {
        DWORD same = 0;
        while (same < count && SIGNED[at + same] == bytes[same]) {
            same++;
        }
        if (same == count) {
            found = at;
        }
    }
    return found;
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
    write_file("plain.exe", PLAIN, sizeof PLAIN);
    write_file("signed.exe", SIGNED, sizeof SIGNED);
    write_file("chained.exe", CHAINED, sizeof CHAINED);
    write_file("text.exe", (const unsigned char *)"text", 4);
    write_file("empty.exe", copy, 0);
    /* データディレクトリの 4 番目 (証明書の表) はファイルの中の位置と大きさ。 */
    DWORD header = word(SIGNED + 0x3c);
    DWORD table = word(SIGNED + header + 24 + 96 + 4 * 8);
    DWORD length = word(SIGNED + table);
    flipped("body.exe", 0x10u);
    flipped("signature.exe", table + length - 16u);
    /* messageDigest の属性 (1.2.840.113549.1.9.4) の値の中。 */
    static const unsigned char DIGEST_ATTRIBUTE[] = {0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04};
    flipped("attribute.exe", last_of(DIGEST_ATTRIBUTE, sizeof DIGEST_ATTRIBUTE) + 20u);
    /* 署名者の名前は証明書と SignerInfo にある。最後より前の写しは証明書の中で、書き換えると証明書の署名が合わない。 */
    static const unsigned char NAME[] = {'t', 'e', 's', 't', ' ', 's', 'i', 'g', 'n', 'e', 'r'};
    flipped("certificate.exe", last_of(NAME, sizeof NAME));
    for (DWORD i = 0; i < sizeof SIGNED; i++) {
        copy[i] = SIGNED[i];
    }
    copy[sizeof SIGNED] = 0x41u;
    write_file("appended.exe", copy, sizeof SIGNED + 1u);
    loaded("before");
    verify("plain", L"plain.exe", 0);
    loaded("after_plain");
    verify("signed", L"signed.exe", 0);
    verify("signed_state", L"signed.exe", 1u);
    verify("plain_state", L"plain.exe", 1u);
    verify("chained", L"chained.exe", 0);
    verify("body", L"body.exe", 0);
    verify("signature", L"signature.exe", 0);
    verify("text", L"text.exe", 0);
    verify("empty", L"empty.exe", 0);
    verify("missing", L"missing.exe", 0);
    verify("attribute", L"attribute.exe", 0);
    verify("certificate", L"certificate.exe", 0);
    verify("appended", L"appended.exe", 0);
    loaded("after");
    DeleteFileA("plain.exe");
    DeleteFileA("signed.exe");
    DeleteFileA("chained.exe");
    DeleteFileA("text.exe");
    DeleteFileA("empty.exe");
    DeleteFileA("body.exe");
    DeleteFileA("signature.exe");
    DeleteFileA("attribute.exe");
    DeleteFileA("certificate.exe");
    DeleteFileA("appended.exe");
    ExitProcess(42);
}
