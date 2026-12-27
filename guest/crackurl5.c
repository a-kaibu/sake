/* InternetCrackUrlA のフラグと小さいバッファ。 実機の記録は guest/crackurl5.golden。 */
#include "crackurl.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    static const char *const flagged[] = {"http://h/a%3Fb%23c%2Fd",
        "http://h/a%0d%0a%ff%80",
        "http://h%3F%23/p",
        "http://u%3A%40:p%40@h/",
        "file:///C:/a%3Fb",
        "file:///C:/a%2541",
        "http://h/p%44?q=%41%42",
        "news:%41%42%43",
        "http://host.test/a b?c d#e f"};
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
