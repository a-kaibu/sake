/* InternetCrackUrlA の求め方の組合せ・長さ・拒む引数。 実機の記録は guest/crackurl3.golden。 */
#include "crackurl.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    static const char *const two[] = {"https://user:pw@host.test:8443/p%20q/r?z=%41#h", "file:///C:/a%20b/c?d", "mailto:a@b?c"};
    static const char *const more[] = {"222223", "000010", "111110", "000001", "222202", "000000", "222212", "020000"};
    for (unsigned i = 0; i < 3; i++) {
        put("u "); put(two[i]); put("\r\n");
        crack(two[i], 0, 0x10000000u, "222222", 100);
        for (unsigned w = 0; w < sizeof(more) / sizeof(more[0]); w++) {
            crack(two[i], 0, 0, more[w], 100);
            crack(two[i], 0, 0x10000000u, more[w], 100);
        }
    }
    static const char *const cut[] = {"http://ex.test/abc?d", "http://h/abc", "http://h/abc#d", "http://h?d", "file:///C:/a?b", "news:ab", "mailto:a@b", "about:x?y", "x:ab"};
    for (unsigned i = 0; i < sizeof(cut) / sizeof(cut[0]); i++) {
        put("u "); put(cut[i]); put("\r\n");
        DWORD n = 0;
        while (cut[i][n]) n++;
        DWORD colon = 0;
        while (cut[i][colon] != ':') colon++;
        /* スキームの途中で切る長さは、Windows が URL の外まで読むので除く */
        for (DWORD length = colon + 1; length <= n + 4; length++) crack(cut[i], length, 0, "222222", 100);
        crack(cut[i], n + 1, 0, "111111", 100);
        wide_of(cut[i], n - 1, 0, 0, 100);
    }
    put("refused\r\n");
    refused("size0", "http://h/", 0, 0, "1");
    refused("size56", "http://h/", 56, 0, "1");
    refused("size64", "http://h/", 64, 0, "1");
    refused("null", 0, sizeof(URL), 0, "1");
    refused("flag1", "http://h/", sizeof(URL), 1, "1");
    refused("flag02", "http://h/", sizeof(URL), 0x02000000u, "1");
    refused("flag04", "http://h/", sizeof(URL), 0x04000000u, "1");
    refused("flag20", "http://h/", sizeof(URL), 0x20000000u, "1");
    refused("decode_pointer", "http://h/", sizeof(URL), 0x10000000u, "1");
    refused("nothing", "http://h/", sizeof(URL), 0, "0");
    ExitProcess(0);
}
