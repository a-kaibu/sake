/*
 * waveOutOpen の知らせ方 (CALLBACK_THREAD・CALLBACK_WINDOW・CALLBACK_EVENT) の、外れた値を含む答え。
 */
#include "winmm.h"
#include "out.h"

#define CALLBACK_THREAD 0x00020000u

/* x64 の user32 の表に PeekMessageA はまだ無いので、x64 では W を呼ぶ (知らせの欄は同じ)。 */
#ifdef _WIN64
IMPORT BOOL WINAPI PeekMessageW(MSG *msg, HWND hwnd, UINT first, UINT last, UINT remove);
#define PeekMessageA PeekMessageW
IMPORT int WINAPI GetSystemMetrics(int index);
#endif
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT void WINAPI Sleep(DWORD milliseconds);
/* x64 の表の CreateMutexA はまだ無いので、x64 では名前なしの W を呼ぶ。 */
#ifdef _WIN64
IMPORT HANDLE WINAPI CreateMutexW(void *attributes, BOOL owned, const unsigned short *name);
#define CreateMutexA CreateMutexW
#else
IMPORT HANDLE WINAPI CreateMutexA(void *attributes, BOOL owned, LPCSTR name);
#endif

static short samples[800];
static WAVEFORMATEX format = {1, 1, 8000, 16000, 2, 16, 0};
static HWAVEOUT wave;
static WAVEHDR header;

static void drain(const char *name) {
    MSG msg;
    int count = 0;
    while (count < 8 && PeekMessageA(&msg, 0, 0, 0, 1)) {
        count++;
        line("  message", msg.message);
        line("    hwnd", msg.hwnd != 0);
        line("    wparam", msg.wparam == (WPARAM)wave);
        line("    lparam", msg.lparam == 0 ? 0 : msg.lparam == (LPARAM)&header ? 1 : 2);
    }
    put("  ");
    put(name);
    line(".count", (DWORD)count);
}

/* 開いて、区画を一つ鳴らし、閉じる。知らせは呼んだスレッドの列に届くものを読む。 */
static void play(const char *name, DWORD_PTR callback, DWORD flags) {
    MMRESULT opened;
    put(name);
    put("\r\n");
    wave = 0;
    SetLastError(1234);
    opened = waveOutOpen(&wave, 0xFFFFFFFFu, &format, callback, 0x55, flags);
    line("  open", opened);
    line("  error", GetLastError());
    if (opened != 0) {
        return;
    }
    drain("opened");
    header.data = (char *)samples;
    header.buffer_length = sizeof samples;
    header.flags = 0;
    header.loops = 0;
    line("  prepare", waveOutPrepareHeader(wave, &header, sizeof header));
    line("  write", waveOutWrite(wave, &header, sizeof header));
    Sleep(250);
    line("  flags", header.flags);
    drain("done");
    waveOutUnprepareHeader(wave, &header, sizeof header);
    line("  close", waveOutClose(wave));
    Sleep(50);
    drain("closed");
}

static volatile DWORD other_count, other_first;
static HANDLE ready, go;

/* 開くまで列を持たないスレッド。 */
static DWORD WINAPI later(void *unused) {
    MSG msg;
    (void)unused;
    SetEvent(ready);
    WaitForSingleObject(go, 2000);
    while (other_count < 8 && PeekMessageA(&msg, 0, 0, 0, 1)) {
        if (other_count == 0) {
            other_first = msg.message;
        }
        other_count++;
    }
    return 0;
}

static void foreign(const char *name) {
    DWORD id = 0;
    HANDLE thread;
    put(name);
    put("\r\n");
    other_count = 0;
    other_first = 0;
    ready = CreateEventA(NULL, FALSE, FALSE, NULL);
    go = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, later, NULL, 0, &id);
    WaitForSingleObject(ready, 2000);
    wave = 0;
    line("  open", waveOutOpen(&wave, 0xFFFFFFFFu, &format, id, 0, CALLBACK_THREAD));
    SetEvent(go);
    WaitForSingleObject(thread, 3000);
    line("  count", other_count);
    line("  first", other_first);
    if (wave != 0) {
        waveOutClose(wave);
    }
    line("  exited.open", waveOutOpen(&wave, 0xFFFFFFFFu, &format, id, 0, CALLBACK_THREAD));
    CloseHandle(thread);
    CloseHandle(ready);
    CloseHandle(go);
}

/* メッセージの関数を一度も呼んでいないスレッドが、自分の番号を渡して開く。 */
static DWORD WINAPI fresh(void *unused) {
    MSG msg;
    (void)unused;
    line("  open", waveOutOpen(&wave, 0xFFFFFFFFu, &format, GetCurrentThreadId(), 0, CALLBACK_THREAD));
    other_count = 0;
    while (other_count < 8 && PeekMessageA(&msg, 0, 0, 0, 1)) {
        other_count++;
    }
    line("  count", other_count);
    waveOutClose(wave);
    return 0;
}

static volatile DWORD called;
static void CALLBACK heard(HWAVEOUT device, UINT message, DWORD_PTR user, DWORD_PTR one, DWORD_PTR two) {
    (void)device;
    (void)message;
    (void)user;
    (void)one;
    (void)two;
    called++;
}

/* `kind` の知らせ方の番号で、`callback` に手続き・スレッド・窓・イベントのどれを渡すと何が起こるか。 */
static void typed(const char *name, DWORD kind, DWORD_PTR callback, HANDLE event) {
    MSG msg;
    DWORD posted = 0, windowed = 0, user = 0, opened;
    while (PeekMessageA(&msg, 0, 0, 0, 1)) {
    }
    called = 0;
    if (event) {
        ResetEvent(event);
    }
    put(name);
    put(" ");
    put_hex(kind);
    put("\r\n");
    wave = 0;
    opened = waveOutOpen(&wave, 0xFFFFFFFFu, &format, callback, 0, kind << 16);
    line("  open", opened);
    if (opened != 0) {
        return;
    }
    header.data = (char *)samples;
    header.buffer_length = sizeof samples;
    header.flags = 0;
    waveOutPrepareHeader(wave, &header, sizeof header);
    waveOutWrite(wave, &header, sizeof header);
    Sleep(250);
    waveOutUnprepareHeader(wave, &header, sizeof header);
    waveOutClose(wave);
    Sleep(50);
    while (PeekMessageA(&msg, 0, 0, 0, 1)) {
        if (msg.message >= 0x3BB && msg.message <= 0x3BD) {
            posted++;
            windowed += msg.hwnd != 0;
        } else if (msg.message == 0x400) {
            user++;
        }
    }
    line("  posted", posted);
    line("  windowed", windowed);
    line("  user", user);
    line("  called", called);
    line("  event", event ? WaitForSingleObject(event, 0) == 0 : 2);
}

void entry(void) {
    MSG msg;
    HWND window;
    HANDLE mutex, closed, event, thread;
    DWORD i, kind, id;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
#ifdef _WIN64
    /* PeekMessageW の後のプロセスで初めての GetSystemMetrics は sake がまだ測っていないので、先に呼ぶ。 */
    GetSystemMetrics(0);
#endif
    put("waveopen: start\r\n");
    foreign("thread.noqueue");
    put("thread.fresh\r\n");
    thread = CreateThread(NULL, 0, fresh, NULL, 0, &id);
    WaitForSingleObject(thread, 3000);
    CloseHandle(thread);
    PeekMessageA(&msg, 0, 0, 0, 0);
    play("thread.self", GetCurrentThreadId(), CALLBACK_THREAD);
    play("thread.zero", 0, CALLBACK_THREAD);
    play("thread.bogus", 0x12345678u, CALLBACK_THREAD);
    play("window.null", 0, CALLBACK_WINDOW);
    play("window.bogus", 0x12345678u, CALLBACK_WINDOW);
    play("event.null", 0, CALLBACK_EVENT);
    play("event.bogus", 0x1234u, CALLBACK_EVENT);
    mutex = CreateMutexA(NULL, FALSE, NULL);
    play("event.mutex", (DWORD_PTR)mutex, CALLBACK_EVENT);
    closed = CreateEventA(NULL, FALSE, FALSE, NULL);
    CloseHandle(closed);
    play("event.closed", (DWORD_PTR)closed, CALLBACK_EVENT);
    play("function.null", 0, CALLBACK_FUNCTION);
    window = CreateWindowExA(0, "STATIC", "w", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    line("window", window != 0);
    event = CreateEventA(NULL, TRUE, FALSE, NULL);
    for (kind = 0; kind < 8; kind++) {
        typed("function", kind, (DWORD_PTR)heard, 0);
        /* 手続きの知らせ方に番地でない値を渡すと、そこを呼んで落ちる。 */
        if (kind == 3) {
            continue;
        }
        /* 窓の知らせ方は IsWindow で見るので、番号の小さい値は他のプロセスの窓に当たることがある。 */
        if (kind != 1) {
            typed("thread", kind, GetCurrentThreadId(), 0);
        }
        typed("window", kind, (DWORD_PTR)window, 0);
        if (kind != 1) {
            typed("event", kind, (DWORD_PTR)event, event);
        }
    }
    for (i = 1; i < 32; i++) {
        if (i >= 16 && i <= 18) {
            continue;
        }
        put("flags ");
        put_hex(1u << i);
        put("\r\n");
        wave = 0;
        line("  open", waveOutOpen(&wave, 0xFFFFFFFFu, &format, 0, 0, 1u << i));
        line("  handle", wave != 0);
        if (wave != 0) {
            waveOutClose(wave);
        }
        line("  query", waveOutOpen(NULL, 0xFFFFFFFFu, &format, 0, 0, (1u << i) | 1));
    }
    put("mapped\r\n");
    wave = 0;
    line("  device0", waveOutOpen(&wave, 0, &format, 0, 0, 0x4u));
    if (wave != 0) {
        waveOutClose(wave);
    }
    line("  device0.query", waveOutOpen(NULL, 0, &format, 0, 0, 0x5u));
    line("  device5", waveOutOpen(&wave, 5, &format, 0, 0, 0x4u));
    /* 受けない指定と、他の誤りが重なったときの順。 */
    put("order\r\n");
    line("  device", waveOutOpen(&wave, 5, &format, 0, 0, 0x200u));
    line("  mapped", waveOutOpen(&wave, 0xFFFFFFFFu, &format, 0, 0, 0x204u));
    line("  window", waveOutOpen(&wave, 0xFFFFFFFFu, &format, 0x12345678u, 0, 0x10200u));
    line("  handle", waveOutOpen(NULL, 0xFFFFFFFFu, &format, 0, 0, 0x200u));
    format.format_tag = 0x7777;
    line("  format", waveOutOpen(&wave, 0xFFFFFFFFu, &format, 0, 0, 0x200u));
    line("  format.window", waveOutOpen(&wave, 0xFFFFFFFFu, &format, 0x12345678u, 0, 0x10000u));
    format.format_tag = 1;
    line("  device.window", waveOutOpen(&wave, 5, &format, 0x12345678u, 0, 0x10000u));
    line("  query.window", waveOutOpen(NULL, 0xFFFFFFFFu, &format, 0x12345678u, 0, 0x10001u));
    put("waveopen: end\r\n");
    ExitProcess(42);
}
