/*
 * waveOutOpen の知らせ方 (CALLBACK_THREAD・CALLBACK_WINDOW・CALLBACK_EVENT) の、外れた値を含む答え。
 */
#include "winmm.h"
#include "out.h"

#define CALLBACK_THREAD 0x00020000u

IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HANDLE WINAPI CreateMutexA(void *attributes, BOOL owned, LPCSTR name);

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
static void play(const char *name, DWORD callback, DWORD flags) {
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

static void foreign(const char *name, int queued) {
    DWORD id = 0;
    HANDLE thread;
    MSG msg;
    put(name);
    put("\r\n");
    (void)queued;
    (void)msg;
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

void entry(void) {
    MSG msg;
    HANDLE mutex, closed;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("waveopen: start\r\n");
    foreign("thread.noqueue", 0);
    PeekMessageA(&msg, 0, 0, 0, 0);
    play("thread.self", GetCurrentThreadId(), CALLBACK_THREAD);
    play("thread.zero", 0, CALLBACK_THREAD);
    play("thread.bogus", 0x12345678u, CALLBACK_THREAD);
    play("window.null", 0, CALLBACK_WINDOW);
    play("window.bogus", 0x12345678u, CALLBACK_WINDOW);
    play("event.null", 0, CALLBACK_EVENT);
    play("event.bogus", 0x1234u, CALLBACK_EVENT);
    mutex = CreateMutexA(NULL, FALSE, NULL);
    play("event.mutex", (DWORD)mutex, CALLBACK_EVENT);
    closed = CreateEventA(NULL, FALSE, FALSE, NULL);
    CloseHandle(closed);
    play("event.closed", (DWORD)closed, CALLBACK_EVENT);
    play("function.null", 0, CALLBACK_FUNCTION);
    {
        static const DWORD FLAGS[] = {0x40000u, 0x60000u, 0x70000u, 0x2u, 0x4u, 0x8u, 0x80u, 0x100u, 0x80000u, 0x80000000u};
        for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
            put("flags ");
            put_hex(FLAGS[i]);
            put("\r\n");
            wave = 0;
            line("  open", waveOutOpen(&wave, 0xFFFFFFFFu, &format, 0, 0, FLAGS[i]));
            line("  handle", wave != 0);
            if (wave != 0) {
                waveOutClose(wave);
            }
            line("  query", waveOutOpen(NULL, 0xFFFFFFFFu, &format, 0, 0, FLAGS[i] | 1));
        }
    }
    put("waveopen: end\r\n");
    ExitProcess(42);
}
