/*
 * wininet の非同期の送受信 (INTERNET_FLAG_ASYNC): 戻り値と ERROR_IO_PENDING、裏のスレッドの知らせと INTERNET_STATUS_REQUEST_COMPLETE、
 * 待っている操作のあるハンドルを閉じる順、呼び出し側の値や手続きの無いハンドル、InternetOpenUrl。
 */
#define CONCURRENT
#define AFTER_REPLY
#include "wininettold.h"

#define PORT 38889
#define ASYNC 0x10000000u

IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL initial, const char *name);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT DWORD WINAPI GetCurrentThreadId(void);

static HANDLE completed;
static HANDLE closed;
static HANDLE release;
static DWORD main_thread;
/* 完了の戻り値がハンドルの操作 (InternetOpenUrl) の途中か。 */
static int result_is_handle;
static void *opened_by_completion;

static void told_more(void *handle, DWORD status, void *info) {
    (void)handle;
    if (status == 100) {
        const SIZE_T *result = (const SIZE_T *)info;
        add_text(" result=");
        if (result_is_handle && result[0] != 0) {
            opened_by_completion = (void *)result[0];
            name(opened_by_completion);
        } else {
            add_number((DWORD)result[0]);
        }
        add_text(" error=");
        add_number(*(const DWORD *)(result + 1));
    }
    add_text(GetCurrentThreadId() == main_thread ? " same" : " other");
}

static void told_done(DWORD status) {
    if (status == 100) {
        SetEvent(completed);
    } else if (status == 70) {
        SetEvent(closed);
    }
}

static const char *answer_of(const char *path) {
    if (has(path, "/slow")) return "HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nabc";
    if (has(path, "/wait")) {
        WaitForSingleObject(release, 20000);
        return "HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nwaited";
    }
    return "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
}

static void after_reply(SOCKET accepted, const char *path) {
    if (has(path, "/slow")) {
        WaitForSingleObject(release, 20000);
        send_to(accepted, "def", 3, 0);
    }
}

static int closes(const char *path) {
    (void)path;
    return 0;
}

/* 呼び出しの戻り値と最後のエラー。裏のスレッドの知らせと混ざらないように、待った後で書く。 */
static DWORD value_of_call;
static DWORD error_of_call;

#define CALL(what) (SetLastError(MARK), value_of_call = (DWORD)(SIZE_T)(what), error_of_call = GetLastError())

static void report(const char *what) {
    add_text(what);
    add('=');
    add_number(value_of_call);
    add_error(error_of_call);
    finish();
}

/* 待っている操作の完了まで待ってから、呼び出しの結果を書く。 */
static void complete(const char *what) {
    if (value_of_call == 0 && error_of_call == 997) {
        DWORD waited = WaitForSingleObject(completed, 20000);
        /* 完了の後の知らせを書き終わるまで待つ */
        Sleep(200);
        report(what);
        add_text("waited=");
        add_number(waited);
        finish();
    } else {
        report(what);
    }
}

static DWORD count_of_read;

static void read_into(const char *what, void *request, DWORD room) {
    count_of_read = 0xffffffffu;
    CALL(read_file(request, text, room, &count_of_read));
    complete(what);
    add_text("count=");
    add_number(count_of_read);
    if (count_of_read != 0xffffffffu && count_of_read != 0) {
        add(' ');
        add_bytes(text, count_of_read);
    }
    finish();
}

static void *make_request(const char *path, DWORD context) {
    return open_request(host, "GET", path, NULL, NULL, NULL, RELOAD | NO_COOKIES, context);
}

static void send_it(void *request) {
    CALL(send_request(request, NULL, 0, NULL, 0));
    complete("send");
}

typedef BOOL(WINAPI *Available)(void *request, DWORD *count, DWORD flags, SIZE_T context);
static Available available;

/* 前の場面の残した完了と閉じた印を消してから、場面の名前を書く。 */
static void section(const char *what) {
    ResetEvent(completed);
    ResetEvent(closed);
    label(what);
}

static void sends(void) {
    section("send");
    void *request = make_request("/ok", 0x22);
    send_it(request);
    read_into("read", request, 1024);
    read_into("eof", request, 1024);
    close_handle(request);
    section("slow read");
    request = make_request("/slow", 0x23);
    send_it(request);
    read_into("first", request, 3);
    CALL(read_file(request, text, 100, &count_of_read));
    SetEvent(release);
    complete("second");
    add_text("count=");
    add_number(count_of_read);
    add(' ');
    add_bytes(text, count_of_read <= 100 ? count_of_read : 0);
    finish();
    read_into("eof", request, 100);
    close_handle(request);
    section("slow available");
    request = make_request("/slow", 0x24);
    send_it(request);
    read_into("first", request, 3);
    DWORD there = 0xffffffffu;
    CALL(available(request, &there, 0, 0));
    SetEvent(release);
    complete("available");
    add_text("there=");
    add_number(there);
    finish();
    CALL(available(request, &there, 0, 0));
    complete("again");
    add_text("there=");
    add_number(there);
    finish();
    read_into("rest", request, 100);
    close_handle(request);
}

static void cancels(void) {
    section("close during read");
    void *request = make_request("/slow", 0x25);
    send_it(request);
    read_into("first", request, 3);
    CALL(read_file(request, text, 100, &count_of_read));
    DWORD value = value_of_call, error = error_of_call;
    CALL(shut(request));
    DWORD waited = WaitForSingleObject(closed, 20000);
    Sleep(500);
    report("close");
    value_of_call = value;
    error_of_call = error;
    report("read");
    add_text("waited=");
    add_number(waited);
    finish();
    forget(request);
    SetEvent(release);
    section("close during send");
    request = make_request("/wait", 0x26);
    CALL(send_request(request, NULL, 0, NULL, 0));
    value = value_of_call;
    error = error_of_call;
    Sleep(500);
    CALL(shut(request));
    waited = WaitForSingleObject(closed, 20000);
    Sleep(500);
    report("close");
    value_of_call = value;
    error_of_call = error;
    report("send");
    add_text("waited=");
    add_number(waited);
    finish();
    forget(request);
    SetEvent(release);
}

/* 知らせの無いハンドルは、終わりを待ってから読む。 */
static void silent(const char *what, DWORD context) {
    section(what);
    void *request = make_request("/ok", context);
    CALL(send_request(request, NULL, 0, NULL, 0));
    Sleep(1000);
    report("send");
    read_into("read", request, 1024);
    close_handle(request);
}

static void urls(void) {
    section("url");
    result_is_handle = 1;
    opened_by_completion = NULL;
    CALL(open_url(net, "http://127.0.0.1:38889/ok", NULL, 0, RELOAD | NO_COOKIES, 0x44));
    complete("open");
    result_is_handle = 0;
    void *opened = opened_by_completion;
    if (opened != NULL) {
        read_into("read", opened, 1024);
        close_handle(opened);
    }
    forget(made_under);
    section("url refused");
    result_is_handle = 1;
    CALL(open_url(net, "http://127.0.0.2:38889/ok", NULL, 0, RELOAD | NO_COOKIES, 0x45));
    complete("open");
    result_is_handle = 0;
    Sleep(500);
    forget(made_under);
}

static void load(void) {
    load_sockets();
    HMODULE web = LoadLibraryA("wininet.dll");
    load_wininet(web);
    available = (Available)proc(web, "InternetQueryDataAvailable");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    load();
    main_thread = GetCurrentThreadId();
    completed = CreateEventA(NULL, FALSE, FALSE, NULL);
    closed = CreateEventA(NULL, FALSE, FALSE, NULL);
    release = CreateEventA(NULL, FALSE, FALSE, NULL);
    SOCKET listening = serve_on(PORT);
    label("open");
    net = internet_open("sake test", 1, NULL, NULL, ASYNC);
    set_status(net, told);
    CALL(internet_connect(net, "127.0.0.1", PORT, NULL, NULL, 3, 0, 0x11) != NULL);
    host = internet_connect(net, "127.0.0.1", PORT, NULL, NULL, 3, 0, 0x12);
    report("connect");
    sends();
    cancels();
    silent("no context", 0);
    set_status(net, NULL);
    void *told_host = host;
    host = internet_connect(net, "127.0.0.1", PORT, NULL, NULL, 3, 0, 0x13);
    silent("no callback", 0x27);
    host = told_host;
    set_status(net, told);
    urls();
    close_socket(listening);
    ExitProcess(42);
}
