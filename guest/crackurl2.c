/* InternetCrackUrlA のフラグと小さいバッファ。 実機の記録は guest/crackurl2.golden。 */
#include "crackurl.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    static const char *const flagged[] = {"http://u%41:p@h%42/a%43?d%44#e",
        "file:///C:/a%20b?x%41",
        "file://s%41/x?y",
        "mailto:a@b/c%41?d",
        "news:a%41?b",
        "https://user:pw@host.test:8443/p%20q/r?z=%41&w=+#h",
        "http://h%41st/a%2Fb%00c?d=%zz",
        "file:///C:/x%41y",
        "file://h%41/s%42"};
    static const DWORD flags[] = {0x10000000u, 0x80000000u, 0x90000000u};
    static const char *const wants[] = {"222222", "222220", "222221", "111122", "222211", "000022", "000002", "000020"};
    for (unsigned i = 0; i < sizeof(flagged) / sizeof(flagged[0]); i++) {
        put("u "); put(flagged[i]); put("\r\n");
        for (unsigned f = 0; f < 3; f++) for (unsigned w = 0; w < sizeof(wants) / sizeof(wants[0]); w++) crack(flagged[i], 0, flags[f], wants[w], 100);
        for (unsigned f = 0; f < 3; f++) for (DWORD r = 0; r <= 12; r++) crack(flagged[i], 0, flags[f], "222222", r);
        for (DWORD r = 0; r <= 12; r++) crack(flagged[i], 0, 0, "222222", r);
    }
    ExitProcess(0);
}
