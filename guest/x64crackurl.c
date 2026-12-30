/* x64 の InternetCrackUrlA の分解 (URL_COMPONENTS は 104 バイト)。部分の並びを一通り持つ URL だけを分ける (広い範囲は guest/crackurl.c)。 */
#include "crackurl.h"

static const char *const urls[] = {"http://example.com", "HTTP://Example.COM:8080/a/b.php?x=1&y=2#frag",
    "https://user:pw@host.test/p%20q?z=%41#h", "ftp://anonymous@ftp.test:21/dir/file", "file:///C:/dir/file.txt",
    "file://server/share/f", "mailto:someone@host.test", "custom-scheme+x.y://h/p", "http://[::1]:8080/x", "relative/path"};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (unsigned i = 0; i < sizeof(urls) / sizeof(urls[0]); i++) {
        put("u "); put(urls[i]); put("\r\n");
        crack(urls[i], 0, 0, "222222", 100);
        crack(urls[i], 0, 0, "111111", 100);
    }
    ExitProcess(0);
}
