/*
 * DirectShow の MPEG-1 の分け手と復号器が決める時刻の測定 (体験版 47d8): 同じ動画の書かれた時刻をずらした形、終わりの符号を
 * 足した形、映像か音だけの形、つないで長くした形を、時計を待たない描き手で受け、長さ・標本の時刻・知らせを書く。
 */
#include "dsscene.h"

static PART source, video, sound;
static BYTE work[1 << 20];

typedef struct {
    const char *name;
    DWORD resource;
    DWORD pack, picture, voice; /* 書かれた時刻 (90 kHz) に足す数: パック、映像、音。 */
    BOOL closed;                /* 映像の並びの終わりの符号を足すか。 */
    BOOL silent, blind;         /* 音か映像の組を詰め物にするか。 */
    DWORD copies;               /* つなぐ数。 */
    DWORD speed;                /* 並びの頭の絵の速さの符号。0 なら替えない。 */
} FORM;
static const FORM forms[] = {
    {"clip", 1, 0, 0, 0, FALSE, FALSE, FALSE, 1, 0},
    {"clip all+1", 1, 1, 1, 1, FALSE, FALSE, FALSE, 1, 0},
    {"clip all+4", 1, 4, 4, 4, FALSE, FALSE, FALSE, 1, 0},
    {"clip all+90007", 1, 90007, 90007, 90007, FALSE, FALSE, FALSE, 1, 0},
    {"clip pack+700", 1, 700, 0, 0, FALSE, FALSE, FALSE, 1, 0},
    {"clip sound+5002", 1, 0, 0, 5002, FALSE, FALSE, FALSE, 1, 0},
    {"clip sound+982", 1, 0, 0, 982, FALSE, FALSE, FALSE, 1, 0},
    {"clip picture+3001", 1, 0, 3001, 0, FALSE, FALSE, FALSE, 1, 0},
    {"clip closed", 1, 0, 0, 0, TRUE, FALSE, FALSE, 1, 0},
    {"clip silent", 1, 0, 0, 0, FALSE, TRUE, FALSE, 1, 0},
    {"clip silent closed", 1, 0, 0, 0, TRUE, TRUE, FALSE, 1, 0},
    {"clip blind", 1, 0, 0, 0, FALSE, FALSE, TRUE, 1, 0},
    {"clip five", 1, 0, 0, 0, FALSE, FALSE, FALSE, 5, 0},
    {"clip five closed", 1, 0, 0, 0, TRUE, FALSE, FALSE, 5, 0},
    {"colours", 3, 0, 0, 0, FALSE, FALSE, FALSE, 1, 0},
    {"coefficients", 2, 0, 0, 0, FALSE, FALSE, FALSE, 1, 0},
    {"clip speed 1", 1, 0, 0, 0, FALSE, FALSE, FALSE, 1, 1},
    {"clip speed 2", 1, 0, 0, 0, FALSE, FALSE, FALSE, 1, 2},
    {"clip speed 3", 1, 0, 0, 0, FALSE, FALSE, FALSE, 1, 3},
    {"clip speed 5", 1, 0, 0, 0, FALSE, FALSE, FALSE, 1, 5},
    {"clip speed 6", 1, 0, 0, 0, FALSE, FALSE, FALSE, 1, 6},
    {"clip speed 7", 1, 0, 0, 0, FALSE, FALSE, FALSE, 1, 7},
    {"clip speed 8", 1, 0, 0, 0, FALSE, FALSE, FALSE, 1, 8},
};
/* つなぐときの一つの長さ (映像 45 枚と音 58 枠の長い方、90 kHz)。 */
#define SPAN 136360u

static DWORD read_ticks(const BYTE *b) { return (DWORD)(b[0] >> 1 & 3) << 30 | (DWORD)b[1] << 22 | (DWORD)(b[2] >> 1) << 15 | (DWORD)b[3] << 7 | (DWORD)b[4] >> 1; }
static void add_ticks(BYTE *b, DWORD by) {
    DWORD v = read_ticks(b) + by;
    b[0] = (BYTE)((b[0] & 0xf0) | (v >> 30) << 1 | 1);
    b[1] = (BYTE)(v >> 22);
    b[2] = (BYTE)(v >> 15 << 1 | 1);
    b[3] = (BYTE)(v >> 7);
    b[4] = (BYTE)(v << 1 | 1);
}
/* 一つの写しの時刻をずらし、消す組を詰め物に替える。 */
static void shift(BYTE *b, DWORD size, const FORM *form, DWORD more) {
    DWORD at = 0;
    while (at + 6 <= size) {
        BYTE id = b[at + 3];
        if (id == 0xba) { add_ticks(b + at + 4, form->pack + more); at += 12; continue; }
        if (id == 0xb9) { break; }
        if ((id == 0xe0 && form->blind) || (id == 0xc0 && form->silent)) { b[at + 3] = 0xbe; }
        if (id == 0xe0 || id == 0xc0) {
            DWORD by = (id == 0xe0 ? form->picture : form->voice) + more, p = at + 6;
            while (b[p] == 0xff) { p++; }
            if (b[p] >> 6 == 1) { p += 2; }
            if (b[p] >> 4 == 2 || b[p] >> 4 == 3) { add_ticks(b + p, by); }
            if (b[p] >> 4 == 3) { add_ticks(b + p + 5, by); }
        }
        at += 6 + ((DWORD)b[at + 4] << 8 | b[at + 5]);
    }
}
/* 並びの頭 (00 00 01 B3) の絵の速さの符号を替える。頭は組の境をまたがない。 */
static void hasten(BYTE *b, DWORD size, DWORD speed) {
    DWORD i;
    for (i = 0; i + 8 <= size; i++) {
        if (b[i] == 0 && b[i + 1] == 0 && b[i + 2] == 1 && b[i + 3] == 0xb3) { b[i + 7] = (BYTE)((b[i + 7] & 0xf0) | speed); }
    }
}
static void build(const FORM *form) {
    static const BYTE ending[] = {0, 0, 1, 0xe0, 0, 5, 0x0f, 0, 0, 1, 0xb7};
    HANDLE resource = FindResourceA(NULL, (LPCSTR)form->resource, (LPCSTR)10);
    const BYTE *data = LockResource(LoadResource(NULL, resource));
    DWORD size = SizeofResource(NULL, resource), body = size, i;
    if (body >= 4 && data[body - 1] == 0xb9 && data[body - 2] == 1) { body -= 4; }
    movie_size = 0;
    for (i = 0; i < form->copies; i++) {
        memcpy(work + movie_size, data, body);
        shift(work + movie_size, body, form, i * SPAN);
        if (form->speed != 0) { hasten(work + movie_size, body, form->speed); }
        movie_size += body;
    }
    if (form->closed) { memcpy(work + movie_size, ending, sizeof ending); movie_size += sizeof ending; }
    memcpy(work + movie_size, data + body, size - body);
    movie_size += size - body;
    movie = work;
}

static BOOL rgb(const MEDIA *type) { return same(&type->major, &TYPE_VIDEO) && same(&type->sub, &SUB_RGB24) && same(&type->format, &FORMAT_VIDEO); }
static BOOL pcm(const MEDIA *type) { return same(&type->major, &TYPE_AUDIO) && same(&type->sub, &SUB_PCM); }
/* 初めの三つと、その後は 40 個ごとと、短い標本の時刻。 */
static void stamp(PART *part, void *sample, TIME from) {
    TIME start = 0, to = 0;
    DWORD size = (DWORD)CALL1(sample, 11);
    static DWORD usual;
    HRESULT hr = CALL3(sample, 5, &start, &to);
    if (part->count == 1) { usual = size; }
    if (part->count > 3 && part->count % 40 != 0 && size == usual) { return; }
    f(part->channel, "at", part->count); f(part->channel, "hr", (DWORD)hr); f64(part->channel, "from", from); f64(part->channel, "to", to);
    f(part->channel, "bytes", size); f(part->channel, "sync", (DWORD)CALL1(sample, 7)); f(part->channel, "gap", (DWORD)CALL1(sample, 15)); end(part->channel);
}

static void play(const FORM *form) {
    void *media_filter = NULL;
    say(form->name);
    only_accepted = form->resource == 1;
    build(form);
    f(MAIN, "size", movie_size); end(MAIN);
    prepare(&source, "source", SOURCE);
    prepare(&video, "video", VIDEO);
    prepare(&sound, "sound", AUDIO);
    video.accepts = rgb; video.shown = stamp;
    sound.accepts = pcm; sound.shown = stamp;
    open_graph();
    if (!form->blind) { res("AddFilter video", CALL3(graph, 3, &video.face[FILTER], L"Pictures")); }
    if (!form->silent && form->resource == 1) { res("AddFilter sound", CALL3(graph, 3, &sound.face[FILTER], L"Sounds")); }
    res("AddFilter source", CALL3(graph, 3, &source.face[FILTER], NULL));
    res("Render", CALL2(graph, 12, &source.face[PIN]));
    CALL3(graph, 0, &IID_MEDIA_FILTER, &media_filter);
    if (media_filter != NULL) { res("SetSyncSource", CALL2(media_filter, 8, NULL)); RELEASE(media_filter); }
    res("SetNotifyWindow", CALL4(event, 13, window, WM_GRAPH, 0x77));
    positions("before");
    res("Run", CALL1(control, 7));
    until_finished();
    positions("after");
    res("Stop", CALL1(control, 9));
    settle();
    drain();
    positions("stopped");
    close_graph();
    retire(&video); retire(&sound); retire(&source);
    flush_all();
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    InitializeCriticalSection(&guard);
    make_window();
    CoInitialize(NULL);
    for (i = 0; i < sizeof forms / sizeof forms[0]; i++) { play(&forms[i]); }
    CoUninitialize();
    ExitProcess(42);
}
