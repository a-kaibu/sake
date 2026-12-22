/*
 * OpenSSL の乱数の種の縦断シナリオ (体験版 35b2 の mono): CryptAcquireContextW の RSA の確かめ用の提供者と、機械に無い提供者の名前、
 * CryptGenRandom、CryptReleaseContext。乱数の値は書かない。閉じた提供者の値は返したメモリの番地なので使わない。
 */
#include "out.h"
#include "win.h"

IMPORT BOOL WINAPI CryptAcquireContextW(DWORD *provider, const unsigned short *container, const unsigned short *name, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptGenRandom(DWORD provider, DWORD len, void *data);
IMPORT BOOL WINAPI CryptReleaseContext(DWORD provider, DWORD flags);

static void answer(const char *name, BOOL ok) {
    DWORD error = GetLastError();
    put(name);
    line(" ok", (DWORD)ok);
    line("  error", error);
}

static void take(const char *name, const unsigned short *provider, DWORD type, DWORD flags) {
    DWORD made = 0xCCCCCCCCu;
    BOOL ok;
    SetLastError(1234u);
    ok = CryptAcquireContextW(&made, NULL, provider, type, flags);
    answer(name, ok);
    line("  made", made == 0xCCCCCCCCu ? 2 : made != 0);
    if (ok) {
        SetLastError(1234u);
        answer("  release", CryptReleaseContext(made, 0));
    }
}

void entry(void) {
    static unsigned char data[72];
    DWORD provider = 0, i, touched = 0, beyond = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptw: start\r\n");
    SetLastError(1234u);
    answer("acquire", CryptAcquireContextW(&provider, NULL, NULL, 1, 0xF0000000u));
    for (i = 0; i < 72; i++) {
        data[i] = 0xCC;
    }
    SetLastError(1234u);
    answer("random", CryptGenRandom(provider, 64, data));
    for (i = 0; i < 64; i++) {
        touched += data[i] != 0xCC;
    }
    for (; i < 72; i++) {
        beyond += data[i] != 0xCC;
    }
    line("  touched", touched > 48);
    line("  beyond", beyond);
    SetLastError(1234u);
    answer("random.none", CryptGenRandom(provider, 0, data));
    SetLastError(1234u);
    answer("random.null", CryptGenRandom(0, 8, data));
    SetLastError(1234u);
    answer("release.flag", CryptReleaseContext(provider, 1));
    SetLastError(1234u);
    answer("release.null", CryptReleaseContext(0, 0));
    take("again", NULL, 1, 0xF0000000u);
    take("intel", L"Intel Hardware Cryptographic Service Provider", 0x16, 0);
    take("intel.again", L"Intel Hardware Cryptographic Service Provider", 0x16, 0);
    take("intel.verify", L"Intel Hardware Cryptographic Service Provider", 0x16, 0xF0000000u);
    take("absent", L"No Such Provider", 1, 0xF0000000u);
    take("type", NULL, 0x16, 0xF0000000u);
    take("type.none", NULL, 0, 0xF0000000u);
    take("type.great", NULL, 1000, 0xF0000000u);
    take("flags", NULL, 1, 0xF0000001u);
    take("null.keys", NULL, 0x16, 0);
    put("cryptw: end\r\n");
    ExitProcess(42);
}
