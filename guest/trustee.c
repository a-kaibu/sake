/*
 * TRUSTEE と EXPLICIT_ACCESS を組み立てる関数 (advapi32)。0xCC で埋めた所に書かせて、語を書き出す。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT void WINAPI BuildTrusteeWithSidA(void *trustee, void *sid);
IMPORT void WINAPI BuildTrusteeWithSidW(void *trustee, void *sid);
IMPORT void WINAPI BuildTrusteeWithNameA(void *trustee, const char *name);
IMPORT void WINAPI BuildTrusteeWithNameW(void *trustee, const WCHAR *name);
IMPORT void WINAPI BuildExplicitAccessWithNameA(void *entry, const char *name, DWORD mask, DWORD mode, DWORD inheritance);
IMPORT void WINAPI BuildExplicitAccessWithNameW(void *entry, const WCHAR *name, DWORD mask, DWORD mode, DWORD inheritance);

static DWORD buffer[16];
static unsigned char name[4] = {'x', 0, 0, 0};

static void fill(void) {
    for (int i = 0; i < 16; i++)
        ((volatile DWORD *)buffer)[i] = 0xCCCCCCCCu;
}

/* 語を並べる。渡した番地の語は name と書く (番地そのものは走るたびに違う)。 */
static void dump(const char *title) {
    line(title, GetLastError());
    for (int i = 0; i < 16; i++) {
        if (buffer[i] == (DWORD)(unsigned long long)name) {
            put(" name");
            /* x64 の番地は二語。上の語は読み込んだ場所で決まるので書かない。 */
            i += sizeof(void *) / sizeof(DWORD) - 1;
        } else {
            put(" ");
            put_hex(buffer[i]);
        }
    }
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(1234);
    fill();
    BuildTrusteeWithSidA(buffer, name);
    dump("sid_a");
    fill();
    BuildTrusteeWithSidW(buffer, 0);
    dump("sid_w_null");
    fill();
    BuildTrusteeWithNameA(buffer, (const char *)name);
    dump("name_a");
    fill();
    BuildTrusteeWithNameW(buffer, (const WCHAR *)name);
    dump("name_w");
    fill();
    BuildExplicitAccessWithNameA(buffer, (const char *)name, 0x1F, 2, 3);
    dump("access_a");
    fill();
    BuildExplicitAccessWithNameW(buffer, (const WCHAR *)name, 0x80000000u, 99, 0xFFFFFFFFu);
    dump("access_w");
    ExitProcess(42);
}
