/*
 * wininet の Cookie: InternetSetCookie と InternetGetCookie の読み方と順、HTTP の返事の Set-Cookie と次の要求の Cookie、日時の読み方。
 */
#include "httpserver.h"

#define PORT 38875
#define FRESH 0x84000000u /* INTERNET_FLAG_RELOAD | INTERNET_FLAG_NO_CACHE_WRITE */
#define NO_COOKIES 0x00080000u
#define BASE "http://127.0.0.1:38875"

typedef unsigned short wchar;
typedef void *(WINAPI *Open)(const char *agent, DWORD type, const char *proxy, const char *bypass, DWORD flags);
typedef void *(WINAPI *OpenUrl)(void *net, const char *url, const char *headers, DWORD length, DWORD flags, DWORD context);
typedef BOOL(WINAPI *Shut)(void *handle);
typedef BOOL(WINAPI *Set)(const char *url, const char *name, const char *data);
typedef BOOL(WINAPI *SetWide)(const wchar *url, const wchar *name, const wchar *data);
typedef DWORD(WINAPI *SetEx)(const char *url, const char *name, const char *data, DWORD flags, void *reserved);
typedef BOOL(WINAPI *Get)(const char *url, const char *name, char *buffer, DWORD *size);
typedef BOOL(WINAPI *GetWide)(const wchar *url, const wchar *name, wchar *buffer, DWORD *size);
typedef BOOL(WINAPI *GetEx)(const char *url, const char *name, char *buffer, DWORD *size, DWORD flags, void *reserved);
typedef BOOL(WINAPI *Time)(const char *text, WORD *fields, DWORD reserved);
typedef BOOL(WINAPI *TimeWide)(const wchar *text, WORD *fields, DWORD reserved);

static Open internet_open;
static OpenUrl open_url;
static Shut close_handle;
static Set set_cookie;
static SetWide set_cookie_wide;
static SetEx set_cookie_ex;
static Get get_cookie;
static GetWide get_cookie_wide;
static GetEx get_cookie_ex;
static Time to_time;
static TimeWide to_time_wide;
static void *net;
static char text[8192];
static char long_data[5200];

static const char *answer_of(const char *path) {
    if (has(path, "/set ")) {
        return "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n"
               "Set-Cookie: s1=a\r\nSet-Cookie: s2=b; path=/set\r\nSet-Cookie: s3=c; HttpOnly\r\nSet-Cookie: s4=d; Secure\r\n"
               "Set-Cookie: s5=e; Max-Age=0\r\nSet-Cookie: s6=f; domain=other.test\r\nSet-Cookie: s7=g, h=i\r\n\r\nok";
    }
    if (has(path, "/redir ")) return "HTTP/1.1 302 Moved\r\nLocation: /to\r\nSet-Cookie: r=1; path=/\r\nContent-Length: 0\r\n\r\n";
    return "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok";
}

static int closes(const char *path) {
    (void)path;
    return 0;
}

static void result(const char *name, DWORD ok) {
    DWORD error = GetLastError();
    add_text(name);
    add('=');
    add_number(ok);
    add_error(error);
    finish();
}

static void set(const char *label, const char *url, const char *data) {
    SetLastError(MARK);
    result(label, (DWORD)set_cookie(url, NULL, data));
}

static void get_into(const char *label, const char *url, DWORD room, int buffer) {
    DWORD size = room;
    SetLastError(MARK);
    BOOL ok = get_cookie(url, NULL, buffer ? text : NULL, &size);
    DWORD error = GetLastError();
    add_text(label);
    add('=');
    add_number((DWORD)ok);
    add_error(error);
    add_text(" size=");
    add_number(size);
    if (ok && buffer) {
        add_text(" ");
        add_bytes(text, size);
    }
    finish();
}

static void get(const char *label, const char *url) {
    get_into(label, url, sizeof(text), 1);
}

static void get_flags(const char *label, const char *url, DWORD flags) {
    DWORD size = sizeof(text);
    SetLastError(MARK);
    BOOL ok = get_cookie_ex(url, NULL, text, &size, flags, NULL);
    result(label, (DWORD)ok);
    if (ok) {
        add_bytes(text, size);
        finish();
    }
}

static void set_flags(const char *label, const char *url, const char *data, DWORD flags) {
    SetLastError(MARK);
    result(label, set_cookie_ex(url, NULL, data, flags, NULL));
}

static void api_cookies(void) {
    static const char page[] = "http://www.sake-cookie.test/dir/page";
    get("empty", page);
    set("first", page, "a=1");
    set("second", page, "b=2");
    get("two", page);
    get_into("null", page, 0, 0);
    get_into("small", page, 3, 1);
    get_into("almost", page, 8, 1);
    get_into("exact", page, 9, 1);
    set("replace", page, "a=3");
    SetLastError(MARK);
    result("named", (DWORD)set_cookie(page, "n", "v; path=/dir/"));
    set("nameless", page, "lonely");
    set("spaces", page, "  d  =  e f  ;  path=/  ");
    set("gone", page, "b=; expires=Mon, 01-Jan-1602 00:00:00 GMT");
    set("kept", page, "k=1; expires=Fri, 31 Dec 9999 23:59:59 GMT");
    set("max age", page, "m=1; max-age=100");
    set("max age zero", page, "m=1; max-age=0");
    set("max age junk", page, "j=1; max-age=1x");
    get("after", page);
    get("elsewhere", "http://www.sake-cookie.test/other");
    get("name ignored", page);
    set("reject domain", page, "r=1; domain=test");
    set("reject other", page, "r=1; domain=other.test");
    set("reject path", page, "r=1; path=rel");
    set("parent", page, "p=1; domain=.sake-cookie.test; path=/");
    set("suffix", "http://a.co.uk/", "r=1; domain=co.uk");
    set("wildcard", "http://a.kobe.jp/", "r=1; domain=kobe.jp");
    set("exception", "http://a.city.kobe.jp/", "x=1; domain=city.kobe.jp");
    get("exception get", "http://city.kobe.jp/");
    get("parent get", "http://sake-cookie.test/dir/x");
    get("child get", "http://x.www.sake-cookie.test/dir/x");
    set("ip", "http://10.1.2.3/", "i=1; domain=1.2.3");
    set("secure", "https://sec.sake-cookie.test/", "se=1; secure");
    get("secure http", "http://sec.sake-cookie.test/");
    get("secure https", "https://sec.sake-cookie.test/");
    set("httponly", "http://ho.sake-cookie.test/", "ho=1; HttpOnly");
    set_flags("httponly ex", "http://ho.sake-cookie.test/", "ho=1; HttpOnly", 0);
    set_flags("httponly flag", "http://ho.sake-cookie.test/", "ho=1; HttpOnly", 0x2000);
    set("httponly overwrite", "http://ho.sake-cookie.test/", "ho=2");
    set_flags("httponly overwrite ex", "http://ho.sake-cookie.test/", "ho=3", 0);
    set("httponly delete", "http://ho.sake-cookie.test/", "ho=2; max-age=0");
    set_flags("httponly delete ex", "http://ho.sake-cookie.test/", "ho=2; max-age=0", 0);
    get("httponly hidden", "http://ho.sake-cookie.test/");
    get_flags("httponly shown", "http://ho.sake-cookie.test/", 0x2000);
    set_flags("secure flag", "http://sf.sake-cookie.test/", "sf=1", 1);
    set_flags("reject ex", "http://sf.sake-cookie.test/", "sf=1; path=rel", 0);
    get("secure flag get", "http://sf.sake-cookie.test/");
    set("no scheme", "localhost", "a=1");
    set("ftp", "ftp://sake-cookie.test/", "a=1");
    set("no host", "http://", "a=1");
    set("null url", NULL, "a=1");
    set("null data", "http://nd.sake-cookie.test/", NULL);
    get("null data get", "http://nd.sake-cookie.test/");
    SetLastError(MARK);
    result("null data named", (DWORD)set_cookie("http://nd.sake-cookie.test/", "n", NULL));
    set("empty data", "http://nd.sake-cookie.test/", "");
    get("empty data get", "http://nd.sake-cookie.test/");
    set("empty url", "", "a=1");
    get("null url get", NULL);
    get("empty url get", "");
    get("no scheme get", "localhost");
    get("ftp get", "ftp://sake-cookie.test/");
    SetLastError(MARK);
    result("no size", (DWORD)get_cookie(page, NULL, NULL, NULL));
    for (int i = 0; i < 5117; i++) {
        long_data[i] = 'v';
    }
    long_data[5117] = 0;
    set("longest", "http://long.sake-cookie.test/", long_data);
    long_data[5117] = 'v';
    long_data[5118] = 0;
    set("too long", "http://long.sake-cookie.test/", long_data);
    for (int i = 0; i < 182; i++) {
        static char one[8] = "c000=1";
        one[1] = (char)('0' + i / 100);
        one[2] = (char)('0' + i / 10 % 10);
        one[3] = (char)('0' + i % 10);
        set_cookie("http://many.sake-cookie.test/", NULL, one);
    }
    get("many", "http://many.sake-cookie.test/");

    static wchar wide[32];
    SetLastError(MARK);
    result("set wide", (DWORD)set_cookie_wide(L"http://wide.sake-cookie.test/", L"w", L"1"));
    for (DWORD room = 8; room <= 9; room++) {
        DWORD size = room;
        SetLastError(MARK);
        BOOL ok = get_cookie_wide(L"http://wide.sake-cookie.test/", NULL, wide, &size);
        DWORD error = GetLastError();
        add_text("get wide=");
        add_number((DWORD)ok);
        add_error(error);
        add_text(" size=");
        add_number(size);
        if (ok) {
            add_text(" ");
            add_bytes((const char *)wide, size * 2);
        }
        finish();
    }
    DWORD needed = 100;
    SetLastError(MARK);
    result("get wide null", (DWORD)get_cookie_wide(L"http://wide.sake-cookie.test/", NULL, NULL, &needed));
    add_number(needed);
    finish();
}

static void times(void) {
    static const char *const texts[] = {
        "x", "Xyz, 5 Feb 2021", "Mon, 5 Feb 2021", "Mon, 5 Feb 2021 6:7:8 +0900", "Mon Feb  5 06:07:08 2021", "Monday, 05-Feb-21 06:07:08 GMT",
        "Mon 2 5 2021", "Mon, 5 Feb 79", "Mon, 5 Feb 80", "Mon, 5 Feb 65536", "Mon, 5th Feb 2021", "Mon, 5 Feb 2021 gmt", "Mon, 99 Feb 2021",
        "Mon, 5 Februaryx 2021 12", "Sun, 06 Nov 1994 08:49:37 UTC", "Mon, 5 Feb 2021 6:7:8 9 x",
    };
    static WORD fields[8];
    for (DWORD i = 0; i < sizeof(texts) / sizeof(texts[0]) + 1; i++) {
        int wide = i == sizeof(texts) / sizeof(texts[0]);
        for (int j = 0; j < 8; j++) {
            fields[j] = 0xeeee;
        }
        SetLastError(MARK);
        BOOL ok = wide ? to_time_wide(L"Tue, 9 Mar 2021 1:2:3", fields, 0) : to_time(texts[i], fields, 0);
        DWORD error = GetLastError();
        add_text("time ");
        add_number((DWORD)ok);
        add_error(error);
        for (int j = 0; j < 8; j++) {
            add(' ');
            add_number(fields[j]);
        }
        finish();
    }
    SetLastError(MARK);
    result("time reserved", (DWORD)to_time("Mon, 5 Feb 2021", fields, 1));
    SetLastError(MARK);
    result("time no output", (DWORD)to_time("Mon, 5 Feb 2021", NULL, 0));
    SetLastError(MARK);
    result("time null", (DWORD)to_time(NULL, fields, 0));
    add_number(fields[0] >= 1601);
    finish();
}

static void request(const char *label, const char *url, const char *headers, DWORD flags) {
    add_text("== ");
    add_text(label);
    finish();
    received_used = 0;
    SetLastError(MARK);
    void *opened = open_url(net, url, headers, headers != NULL ? (DWORD)-1 : 0, flags, 0);
    result("open", opened != NULL);
    add_text("request=");
    add_bytes(received, received_used);
    finish();
    close_handle(opened);
}

static void load(void) {
    load_sockets();
    HMODULE web = LoadLibraryA("wininet.dll");
    internet_open = (Open)proc(web, "InternetOpenA");
    open_url = (OpenUrl)proc(web, "InternetOpenUrlA");
    close_handle = (Shut)proc(web, "InternetCloseHandle");
    set_cookie = (Set)proc(web, "InternetSetCookieA");
    set_cookie_wide = (SetWide)proc(web, "InternetSetCookieW");
    set_cookie_ex = (SetEx)proc(web, "InternetSetCookieExA");
    get_cookie = (Get)proc(web, "InternetGetCookieA");
    get_cookie_wide = (GetWide)proc(web, "InternetGetCookieW");
    get_cookie_ex = (GetEx)proc(web, "InternetGetCookieExA");
    to_time = (Time)proc(web, "InternetTimeToSystemTimeA");
    to_time_wide = (TimeWide)proc(web, "InternetTimeToSystemTimeW");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    load();
    api_cookies();
    times();
    SOCKET listening = serve_on(PORT);
    net = internet_open("sake test", 1, NULL, NULL, 0);
    request("set", BASE "/set", NULL, FRESH);
    get("stored", BASE "/");
    get("stored set", BASE "/set/x");
    request("sent", BASE "/set/x", NULL, FRESH);
    request("own header", BASE "/a", "X-A: 1\r\nCookie: mine=1\r\nX-B: 2", FRESH);
    request("no cookies", BASE "/a", "Cookie: mine=1", FRESH | NO_COOKIES);
    request("keep", BASE "/a", NULL, FRESH | 0x00400000u);
    request("redirect", BASE "/redir", NULL, FRESH);
    request("no store", BASE "/redir", NULL, FRESH | NO_COOKIES | 0x00200000u);
    set("api", BASE "/", "api=9");
    request("api", BASE "/a", NULL, FRESH);
    close_handle(net);
    close_socket(listening);
    ExitProcess(42);
}
