#include "out.h"

/* CryptoAPI: 名前の無い提供者の SHA-1 (CryptAcquireContextA) と CryptGenRandom。 */

typedef __UINTPTR_TYPE__ HCRYPT;
IMPORT BOOL WINAPI CryptAcquireContextA(HCRYPT *provider, LPCSTR container, LPCSTR name, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptCreateHash(HCRYPT provider, DWORD algorithm, HCRYPT key, DWORD flags, HCRYPT *hash);
IMPORT BOOL WINAPI CryptHashData(HCRYPT hash, const void *data, DWORD length, DWORD flags);
IMPORT BOOL WINAPI CryptGetHashParam(HCRYPT hash, DWORD param, void *data, DWORD *length, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyHash(HCRYPT hash);
IMPORT BOOL WINAPI CryptReleaseContext(HCRYPT provider, DWORD flags);
IMPORT BOOL WINAPI CryptGenRandom(HCRYPT provider, DWORD length, void *buffer);

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

static void hash(HCRYPT provider, DWORD algorithm, const char *text, DWORD pieces) {
    HCRYPT made = 0;
    DWORD bytes[8], length = 32, size = 0, four = 4, i, n = 0;
    while (text[n] != 0) {
        n++;
    }
    for (i = 0; i < 8; i++) {
        bytes[i] = 0xCCCCCCCCu;
    }
    line("algorithm", algorithm);
    SetLastError(1234u);
    result("  create", (DWORD)CryptCreateHash(provider, algorithm, 0, 0, &made));
    for (i = 0; i < pieces; i++) {
        result("  data", (DWORD)CryptHashData(made, text, n, 0));
    }
    result("  size", (DWORD)CryptGetHashParam(made, 4, &size, &four, 0));
    line("  bytes", size);
    result("  value", (DWORD)CryptGetHashParam(made, 2, bytes, &length, 0));
    line("  length", length);
    for (i = 0; i < 8; i++) {
        line("  word", bytes[i]);
    }
    length = 5;
    SetLastError(1234u);
    result("  short", (DWORD)CryptGetHashParam(made, 2, bytes, &length, 0));
    line("  length", length);
    SetLastError(1234u);
    result("  destroy", (DWORD)CryptDestroyHash(made));
}

void entry(void) {
    HCRYPT provider = 0;
    unsigned char random[80];
    DWORD i, changed = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crypta: start\r\n");
    SetLastError(1234u);
    result("acquire", (DWORD)CryptAcquireContextA(&provider, NULL, NULL, 1, 0xF0000000u));
    line("  made", provider != 0);
    hash(provider, 0x8004, "", 1);
    hash(provider, 0x8004, "abc", 1);
    hash(provider, 0x8004, "The quick brown fox jumps over the lazy dog, twice over the hills.", 3);
    hash(provider, 0x8003, "abc", 1);
    for (i = 0; i < 80; i++) {
        random[i] = 0;
    }
    SetLastError(1234u);
    result("random", (DWORD)CryptGenRandom(provider, 64, random));
    for (i = 0; i < 64; i++) {
        changed += random[i] != 0;
    }
    line("  changed", changed > 40);
    line("  beyond", random[64]);
    result("random.none", (DWORD)CryptGenRandom(provider, 0, random));
    result("random.closed", (DWORD)CryptGenRandom(0, 4, random));
    result("release", (DWORD)CryptReleaseContext(provider, 0));
    put("crypta: end\r\n");
    ExitProcess(42);
}
