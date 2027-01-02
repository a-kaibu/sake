/*
 * winmm の midiOut の関数の答え・コールバックの順・ヘッダの旗を測るゲスト。
 */
#include "winmm.h"
#include "out.h"

typedef void *HMIDIOUT;
typedef struct midihdr {
    char *data;
    DWORD buffer_length;
    DWORD bytes_recorded;
    DWORD_PTR user;
    DWORD flags;
    struct midihdr *next;
    DWORD_PTR reserved;
    DWORD offset;
    DWORD_PTR more[8];
} MIDIHDR;

IMPORT UINT WINAPI midiOutGetNumDevs(void);
IMPORT MMRESULT WINAPI midiOutGetDevCapsA(DWORD_PTR device, void *caps, UINT size);
IMPORT MMRESULT WINAPI midiOutGetDevCapsW(DWORD_PTR device, void *caps, UINT size);
IMPORT MMRESULT WINAPI midiOutOpen(HMIDIOUT *out_handle, UINT device, DWORD_PTR callback, DWORD_PTR instance, DWORD flags);
IMPORT MMRESULT WINAPI midiOutClose(HMIDIOUT handle);
IMPORT MMRESULT WINAPI midiOutShortMsg(HMIDIOUT handle, DWORD message);
IMPORT MMRESULT WINAPI midiOutLongMsg(HMIDIOUT handle, MIDIHDR *header, UINT size);
IMPORT MMRESULT WINAPI midiOutPrepareHeader(HMIDIOUT handle, MIDIHDR *header, UINT size);
IMPORT MMRESULT WINAPI midiOutUnprepareHeader(HMIDIOUT handle, MIDIHDR *header, UINT size);
IMPORT MMRESULT WINAPI midiOutReset(HMIDIOUT handle);
IMPORT MMRESULT WINAPI midiOutGetVolume(HMIDIOUT handle, DWORD *volume);
IMPORT MMRESULT WINAPI midiOutSetVolume(HMIDIOUT handle, DWORD volume);
IMPORT MMRESULT WINAPI midiOutGetID(HMIDIOUT handle, UINT *device);
IMPORT DWORD WINAPI midiOutMessage(HMIDIOUT handle, UINT message, DWORD_PTR first, DWORD_PTR second);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD ms);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL initial, const char *name);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT DWORD WINAPI GetCurrentThreadId(void);

static unsigned char caps[128];
static char buffer[64];
static MIDIHDR header;
static volatile UINT messages[32];
static volatile UINT count;
static DWORD main_thread;
static volatile DWORD other_thread;

static void CALLBACK on_midi(HMIDIOUT handle, UINT message, DWORD_PTR instance, DWORD_PTR first, DWORD_PTR second) {
    (void)handle;
    (void)second;
    if (count < 32) {
        UINT word = message;
        if (instance == 7) {
            word |= 0x10000u;
        }
        if (first == (DWORD_PTR)&header) {
            word |= 0x20000u;
        }
        if (GetCurrentThreadId() != main_thread) {
            other_thread++;
        }
        messages[count] = word;
        count++;
    }
}

static void seen(const char *label) {
    UINT i;
    line(label, count);
    for (i = 0; i < count; i++) {
        line("  message", messages[i]);
    }
    count = 0;
}

static void clear(void) {
    unsigned char *bytes = (unsigned char *)&header;
    DWORD i;
    for (i = 0; i < sizeof header; i++) {
        bytes[i] = 0;
    }
    /* GM のシステムオンの SysEx。 */
    static const unsigned char reset[] = {0xF0, 0x7E, 0x7F, 0x09, 0x01, 0xF7};
    for (i = 0; i < sizeof reset; i++) {
        buffer[i] = (char)reset[i];
    }
    header.data = buffer;
    header.buffer_length = sizeof reset;
}

/* `caps` の `at` からの 32 ビットの語。 */
static DWORD word_at(DWORD at) {
    return (DWORD)caps[at] | ((DWORD)caps[at + 1] << 8) | ((DWORD)caps[at + 2] << 16) | ((DWORD)caps[at + 3] << 24);
}

/* 番号と版、NUL までの名前 (その後ろは毎回変わる)、名前の後の語。`unit` は名前の一文字のバイト数。 */
static void dump(const char *label, DWORD unit) {
    char name[64];
    DWORD i;
    DWORD tail = 8 + 32 * unit;
    for (i = 0; i < 31 && caps[8 + i * unit] != 0 && caps[8 + i * unit] != 0xCC; i++) {
        name[i] = (char)caps[8 + i * unit];
    }
    name[i] = 0;
    put(label);
    put(" ");
    put_hex(word_at(0));
    put(" ");
    put_hex(word_at(4));
    put(" \"");
    put(name);
    put("\"");
    for (i = tail; i < tail + 16; i += 4) {
        put(" ");
        put_hex(word_at(i));
    }
    put("\r\n");
}

static void fill(void) {
    DWORD i;
    for (i = 0; i < sizeof caps; i++) {
        caps[i] = 0xCC;
    }
}

static void devices(void) {
    static const DWORD ids[] = {0, 0xFFFFFFFFu, 1, 5};
    static const UINT sizes[] = {0, 10, 52, 84, 100};
    DWORD i;
    line("devices", midiOutGetNumDevs());
    for (i = 0; i < 4; i++) {
        fill();
        line("caps.a.id", ids[i]);
        line("  result", midiOutGetDevCapsA(ids[i], caps, 52));
        dump("  caps", 1);
        fill();
        line("  wide", midiOutGetDevCapsW(ids[i], caps, 84));
        dump("  caps", 2);
    }
    for (i = 0; i < 5; i++) {
        fill();
        line("caps.a.size", sizes[i]);
        line("  result", midiOutGetDevCapsA(0, caps, sizes[i]));
        dump("  caps", 1);
    }
    line("caps.null", midiOutGetDevCapsA(0, NULL, 52));
    line("caps.bad.null", midiOutGetDevCapsA(9, NULL, 52));
}

static void invalid(HMIDIOUT handle) {
    DWORD volume = 0x1234;
    UINT id = 9;
    line("  close", midiOutClose(handle));
    line("  short", midiOutShortMsg(handle, 0x403C90));
    line("  reset", midiOutReset(handle));
    clear();
    line("  prepare", midiOutPrepareHeader(handle, &header, sizeof header));
    line("  long", midiOutLongMsg(handle, &header, sizeof header));
    line("  unprepare", midiOutUnprepareHeader(handle, &header, sizeof header));
    line("  getvolume", midiOutGetVolume(handle, &volume));
    line("  volume", volume);
    line("  setvolume", midiOutSetVolume(handle, 0xFFFFFFFFu));
    line("  getid", midiOutGetID(handle, &id));
    line("  id", id);
}

static void headers(HMIDIOUT handle) {
    clear();
    line("long.unprepared", midiOutLongMsg(handle, &header, sizeof header));
    line("unprepare.unprepared", midiOutUnprepareHeader(handle, &header, sizeof header));
    line("prepare.small", midiOutPrepareHeader(handle, &header, 16));
    line("  flags", header.flags);
    line("prepare.null", midiOutPrepareHeader(handle, NULL, sizeof header));
    header.flags = 0x100;
    line("prepare.extra-flag", midiOutPrepareHeader(handle, &header, sizeof header));
    line("  flags", header.flags);
    clear();
    line("prepare", midiOutPrepareHeader(handle, &header, sizeof header));
    line("  flags", header.flags);
    line("prepare.again", midiOutPrepareHeader(handle, &header, sizeof header));
    line("  flags", header.flags);
    line("long.small", midiOutLongMsg(handle, &header, 16));
    line("long", midiOutLongMsg(handle, &header, sizeof header));
    line("  flags", header.flags);
    seen("  at-once");
    Sleep(300);
    line("  flags-later", header.flags);
    seen("  later");
    line("long.again", midiOutLongMsg(handle, &header, sizeof header));
    Sleep(300);
    seen("  later");
    line("unprepare", midiOutUnprepareHeader(handle, &header, sizeof header));
    line("  flags", header.flags);
    clear();
    header.buffer_length = 0;
    line("prepare.empty", midiOutPrepareHeader(handle, &header, sizeof header));
    line("long.empty", midiOutLongMsg(handle, &header, sizeof header));
    Sleep(300);
    seen("  later");
    midiOutUnprepareHeader(handle, &header, sizeof header);
}

static void shorts(HMIDIOUT handle) {
    static const DWORD words[] = {0x00403C90, 0x00003C80, 0x403C, 0x000000C0, 0x0000007F, 0, 0xFFFFFFFF, 0x000000F0, 0x000000F8, 0x000000FF, 0x7F7F90, 0x12345678};
    DWORD i;
    for (i = 0; i < 12; i++) {
        line("short.word", words[i]);
        line("  result", midiOutShortMsg(handle, words[i]));
    }
    line("reset", midiOutReset(handle));
    seen("  messages");
}

static void volumes(HMIDIOUT handle) {
    DWORD volume = 0;
    UINT id = 9;
    line("getvolume", midiOutGetVolume(handle, &volume));
    line("  volume", volume);
    line("setvolume", midiOutSetVolume(handle, 0x80004000u));
    line("getvolume", midiOutGetVolume(handle, &volume));
    line("  volume", volume);
    line("getvolume.null", midiOutGetVolume(handle, NULL));
    midiOutSetVolume(handle, volume == 0x80004000u ? 0xFFFFFFFFu : volume);
    line("getid", midiOutGetID(handle, &id));
    line("  id", id);
    line("getid.null", midiOutGetID(handle, NULL));
    line("message.unknown", midiOutMessage(handle, 0x7000, 0, 0));
}

/* 列に入った winmm のメッセージを書く。 */
static void posted(const char *label) {
    MSG msg;
    DWORD found = 0;
    while (PeekMessageA(&msg, NULL, 0x3C0, 0x3CF, 1)) {
        line(label, msg.message);
        line("  handle", msg.wparam != 0);
        line("  header", msg.lparam == (LPARAM)&header);
        found++;
    }
    line("  posted", found);
}

static void queued(DWORD_PTR target, DWORD flags) {
    HMIDIOUT handle = NULL;
    line("open.queued", midiOutOpen(&handle, 0, target, 7, flags));
    posted("  open.message");
    clear();
    midiOutPrepareHeader(handle, &header, sizeof header);
    line("  long", midiOutLongMsg(handle, &header, sizeof header));
    posted("  long.message");
    midiOutUnprepareHeader(handle, &header, sizeof header);
    line("  close", midiOutClose(handle));
    posted("  close.message");
}

static void targets(void) {
    HMIDIOUT handle = NULL;
    HMIDIOUT other = NULL;
    HWND window = CreateWindowExA(0, "STATIC", "midiout", 0, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    line("open.bad-window", midiOutOpen(&handle, 0, 0x7777, 0, CALLBACK_WINDOW));
    queued((DWORD_PTR)window, CALLBACK_WINDOW);
    queued(GetCurrentThreadId(), 0x00020000u);
    line("open.device", midiOutOpen(&handle, 0, 0, 0, 0));
    line("open.mapper-too", midiOutOpen(&other, 0xFFFFFFFFu, 0, 0, 0));
    if (other != NULL) {
        midiOutClose(other);
    }
    midiOutClose(handle);
    handle = NULL;
    other = NULL;
    line("open.mapper", midiOutOpen(&handle, 0xFFFFFFFFu, 0, 0, 0));
    line("open.mapper-again", midiOutOpen(&other, 0xFFFFFFFFu, 0, 0, 0));
    if (other != NULL) {
        midiOutClose(other);
    }
    other = NULL;
    line("open.device-too", midiOutOpen(&other, 0, 0, 0, 0));
    if (other != NULL) {
        midiOutClose(other);
    }
    midiOutClose(handle);
}

static void opening(void) {
    HMIDIOUT handle = NULL;
    HMIDIOUT second = NULL;
    HANDLE event;
    DWORD result;
    line("open.null-out", midiOutOpen(NULL, 0, 0, 0, 0));
    handle = (HMIDIOUT)(DWORD_PTR)0x55;
    line("open.bad-id", midiOutOpen(&handle, 9, 0, 0, 0));
    line("  handle", (DWORD)(DWORD_PTR)handle);
    line("open.bad-flags", midiOutOpen(&handle, 0, 0, 0, 0x00000001));
    line("  handle", (DWORD)(DWORD_PTR)handle);
    if (handle != (HMIDIOUT)(DWORD_PTR)0x55) {
        midiOutClose(handle);
    }
    handle = NULL;
    result = midiOutOpen(&handle, 0, (DWORD_PTR)on_midi, 7, CALLBACK_FUNCTION);
    line("open.function", result);
    seen("  at-once");
    Sleep(300);
    seen("  later");
    line("open.twice", midiOutOpen(&second, 0, 0, 0, 0));
    if (second != NULL) {
        line("  close", midiOutClose(second));
    }
    volumes(handle);
    headers(handle);
    shorts(handle);
    clear();
    midiOutPrepareHeader(handle, &header, sizeof header);
    midiOutLongMsg(handle, &header, sizeof header);
    line("close.after-long", midiOutClose(handle));
    seen("  at-once");
    Sleep(300);
    seen("  later");
    line("  flags", header.flags);
    line("unprepare.closed", midiOutUnprepareHeader(handle, &header, sizeof header));
    line("closed", 0);
    invalid(handle);
    line("null", 0);
    invalid(NULL);
    event = CreateEventA(NULL, 0, 0, NULL);
    handle = NULL;
    line("open.event", midiOutOpen(&handle, 0xFFFFFFFFu, (DWORD_PTR)event, 0, CALLBACK_EVENT));
    line("  signaled", WaitForSingleObject(event, 500));
    clear();
    midiOutPrepareHeader(handle, &header, sizeof header);
    line("  prepare.signaled", WaitForSingleObject(event, 0));
    midiOutLongMsg(handle, &header, sizeof header);
    line("  long.signaled", WaitForSingleObject(event, 500));
    midiOutUnprepareHeader(handle, &header, sizeof header);
    volumes(handle);
    ResetEvent(event);
    line("  close", midiOutClose(handle));
    line("  close.signaled", WaitForSingleObject(event, 500));
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    main_thread = GetCurrentThreadId();
    devices();
    opening();
    targets();
    line("other-thread", other_thread != 0);
    ExitProcess(42);
}
