/* InternetCrackUrlW。 実機の記録は guest/crackurl4.golden。 */
#include "crackurl.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    static const char *const ascii[] = {"http://u%41:p%42@h%43st:%38/p%44?q=%45", "file:///C:/x%41y?z", "file://s%41/x", "mailto:a%41@b", "http://[::1]:5/a b", "news:a?b", "ftp://h\\a",
        "http://h%C3%A9/%C3%A9?%C3%A9", "file:///C:/%C3%A9", "http://h%ff/%ff", "http:x", "http://:1/", "file:///"};
    for (unsigned i = 0; i < sizeof(ascii) / sizeof(ascii[0]); i++) {
        put("u "); put(ascii[i]); put("\r\n");
        wide_of(ascii[i], 0, 0, 0, 100);
        wide_of(ascii[i], 0, 0, 1, 100);
        wide_of(ascii[i], 0, 0x10000000u, 0, 100);
        wide_of(ascii[i], 0, 0x80000000u, 0, 100);
        wide_of(ascii[i], 0, 0, 0, 3);
    }
    static const char *const narrow[] = {"http://us:pw@host.test:81/dir/a?q=1", "http://h", "http://abcdefgh/", "abcdefgh://h/", "http://h?abcdefgh", "http://abcdefgh:123@h/", "file:///C:/abcde", "news:abc?de"};
    static const char *const one[] = {"200000", "020000", "000020", "000002", "002000", "220000", "020020", "222222"};
    for (unsigned i = 0; i < sizeof(narrow) / sizeof(narrow[0]); i++) {
        put("u "); put(narrow[i]); put("\r\n");
        for (DWORD r = 0; r <= 11; r++) wide_of(narrow[i], 0, 0, 0, r);
        for (unsigned w = 0; w < sizeof(one) / sizeof(one[0]); w++) for (DWORD r = 1; r <= 3; r++) some(narrow[i], one[w], r);
    }
    static const unsigned short w1[] = {'h','t','t','p',':','/','/',0xe9,0x3042,'h','/',0xe9,'%','4','1','?',0x3042,0};
    static const unsigned short w2[] = {'f','i','l','e',':','/','/','/','C',':','/',0xe9,0x3042,'%','4','1',0};
    static const unsigned short w3[] = {'h','t','t','p',':','/','/','u',0x3042,':',0x3042,'@',0x3042,'/',0};
    static const unsigned short w4[] = {0x3042,':','x',0};
    static const unsigned short w5[] = {'h','t','t','p',':','/','/',0xd800,'/',0xd800,0};
    const unsigned short *const all[] = {w1, w2, w3, w4, w5};
    for (unsigned i = 0; i < 5; i++) {
        put("w"); num(i); put("\r\n");
        wide(all[i], 0, 0, 0, 100); wide(all[i], 0, 0, 1, 100); wide(all[i], 0, 0x10000000u, 0, 100); wide(all[i], 0, 0x80000000u, 0, 100);
        wide(all[i], 9, 0, 0, 100); wide(all[i], 0, 0, 0, 2);
    }
    ExitProcess(0);
}
