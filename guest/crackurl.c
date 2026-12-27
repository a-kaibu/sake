/* InternetCrackUrlA の分解: 様々な URL をバッファとポインタで。 実機の記録は guest/crackurl.golden。 */
#include "crackurl.h"

static const char *const urls[] = {"http://example.com", "http://example.com/", "HTTP://Example.COM:8080/a/b.php?x=1&y=2#frag",
    "https://user:pw@host.test/p%20q?z=%41#h", "ftp://anonymous@ftp.test:21/dir/file", "file:///C:/dir/file.txt",
    "file://server/share/f", "gopher://g.test/0/x", "mailto:someone@host.test", "news:comp.lang.c",
    "http://host.test:80", "https://host.test:443/", "http://host.test:0/x", "http://host.test:65535/",
    "http://host.test:65536/", "http://host.test:abc/", "http://host.test:/x", "http://:80/x",
    "http:///x", "http://", "http:", "http", "", "example.com/x", "//host/x", "/relative/path",
    "c:\\dir\\f", "\\\\server\\share", "http:\\\\host.test\\a\\b", "http://host.test\\a?b\\c",
    "http://[::1]:8080/x", "http://a@b@c/", "http://a:b:c@d/",
    "http://host.test/a b c", "  http://host.test/  ", "http://host.test/?", "http://host.test/#",
    "http://host.test?q=1", "http://host.test#f", "http://host.test;p/x", "ws://h/x", "wss://h/x",
    "socks://h:1/", "about:blank", "javascript:alert(1)", "res://mod.dll/#1", "ms-its:c.chm::/x.htm",
    "custom-scheme+x.y://h/p", "1abc://h/", "ht tp://h/", "http://h:8 0/", "http://h%41st/%zz",
    "http://[::1/x", "http://h:00080/", "HtTpS://H/", "http://host.test./x", "http:/single/slash",
    "https:host/x", "ht%41p://u%41:p%42@h%43st/p%44?q=%45#f%46", "http://u%41:p%42@h%43st:%38/p",
    "http://h/%41%00b%zz%4", "http://h/a?x%00y#z", "http://h%00x/p", "http://h%2Fx/p", "http://h%3A81/p", "http://u%40v@h/", "http://h%25%341/",
    "file:///C:/x%41y", "file://h%41/s%42", "file:/C:/x", "file:C:\\x", "file:\\\\C:\\x", "file:////server/s", "file:///C|/x", "file:///dir/f?q#f", "file://localhost/C:/x",
    "ftp://h/%41;type=a", "gopher://u@h:7/%41", "mailto:a%41@b%42", "mailto:a@b:25/x?s#f", "news:a%41/b?c", "ftp:path", "ftp:/path", "file:", "mailto:",
    "http://h/./a/../b//c", "http://H/A B\tC", "http://h:81?x", "http://h:81#x", "http://h:81", "http://@h/", "http://:@h/", "http://u:@h/", "http://:p@h/",
    "http://[v1.x]y/", "http://h]/", "about:%41", "x:%41//y", "http://h\\", "ftp://h\\a\\b", "res:\\\\x\\y", "http://h;x@y/", "http://a:b:c@d/", "http://a:1:2@d/", "http://a:1@d:2/", "http://a:b@h", "http://a@b:c@d/", "http://u@h:1:2/", "http://h:1:2/", "http://h:x@y/", "http://[::1]:x/", "http://[::1]a/", "http://u@[::1]:5/", "http://[::1]", "http://u:[p]@h/",
    "http://a/@b", "http://a?@b", "http://a#@b:c", "http://@/", "http://u@/", "http://h:65536@y/", "ftp://u:p@:1/", "ws:///x", "ftp:///x", "gopher:///", "res:///x", "news:///x", "mailto:///x", "javascript:///x",
    "ftp:x", "gopher:x", "http:x/y", "res:x", "socks:x", "vbscript:a@b:1/c?d", "vbscript:", "javascript:", "javascript://h:1/p", "javascript:a/b", "mailto://a@b/c", "mailto:a b", "mailto:x:y", "mailto:/p", "news://h/p", "news:", "news:?x", "news:#x",
    "about:", "about:a?b#c", "x:/p?q", "x:?q", "x:#f", "x:", ":x", "a/b:c", "?a:b", "x://", "x://h:abc/", "x://:5/", "file://", "file:///", "res://", "VBScript:x", "MailTo:a@b", "h%zz://h%zz/", "http://h%4", "http://h%4a%4A/", "http://%41/", "http://%/", "x://", "news://", "gopher://", "ftp://", "https://", "file://", "://", "://h", "//", "http://?x", "http://#x", "http:///", "mailto://", "javascript://h", "socks://", "gopher:x", "res:x", "res://x", "file:x",
    "http://u%zz@h/", "http://u:p%@h/", "http://u%00@h/", "http://h:%zz/", "http://h:%/", "http://h:%00/", "http://h:8%30/",
    "file://s", "file://C:/x", "file://C:\\x", "file:///C:", "file:////", "file:///////a", "file://localhost", "file://localhost/x", "file://LOCALHOST/C:/x", "file://127.0.0.1/x", "file://u@s/x", "file://s:9/x", "file:///a\\b//c/", "file://///s/x", "file:///%43:/x", "file:///c|/", "file://s?q", "file://#f", "file:///?q", "http://h%41:x/", "file://////a/b", "file:////a", "file:///a/../b/./c", "file:///C:/a%2541", "vbscript://a", "socks://x", "news://a?b", "x://h:1/", "file://h#f?q", "file://?q", "http://a:@h:/p", "http://[%41]/", "http://%5b::1]/"};
void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (unsigned i = 0; i < sizeof(urls) / sizeof(urls[0]); i++) {
        put("u "); put(urls[i]); put("\r\n");
        crack(urls[i], 0, 0, "222222", 100);
        crack(urls[i], 0, 0, "111111", 100);
    }
    ExitProcess(0);
}
