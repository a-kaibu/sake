/*
 * ミキサーの W 版 (mixerGetLineInfoW・mixerGetLineControlsW・mixerGetControlDetailsW) と mixerGetID を測るゲスト。
 * 線とコントロールは mixer.c と同じ順に全て引き、名前は 0 までの後ろのバイトも書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned int UINT;
typedef unsigned short WORD;
typedef void *HMIXER;
/* DWORD_PTR と UINT_PTR (番地の幅の整数)。 */
typedef __SIZE_TYPE__ WORD_PTR;

IMPORT UINT WINAPI mixerOpen(HMIXER *mixer, UINT id, WORD_PTR callback, WORD_PTR instance, DWORD flags);
IMPORT UINT WINAPI mixerClose(HMIXER mixer);
IMPORT UINT WINAPI mixerGetLineInfoW(HMIXER mixer, void *line, DWORD flags);
IMPORT UINT WINAPI mixerGetLineControlsW(HMIXER mixer, void *controls, DWORD flags);
IMPORT UINT WINAPI mixerGetControlDetailsW(HMIXER mixer, void *details, DWORD flags);
IMPORT UINT WINAPI mixerGetID(HMIXER mixer, UINT *id, DWORD flags);

typedef struct {
    WORD tag, channels;
    DWORD rate, bytes;
    WORD align, bits, extra;
} FORMAT;
IMPORT UINT WINAPI waveOutOpen(HMIXER *handle, UINT device, const FORMAT *format, WORD_PTR callback, WORD_PTR instance, DWORD flags);
IMPORT UINT WINAPI waveOutClose(HMIXER handle);
/* sake の midiOut は 32 ビットだけなので、x64 では MIDI のハンドルを作らない。 */
#ifdef _WIN64
#define midiOutOpen(handle, device, callback, instance, flags) (*(handle) = NULL)
#define midiOutClose(handle) ((void)(handle))
#else
IMPORT UINT WINAPI midiOutOpen(HMIXER *handle, UINT device, WORD_PTR callback, WORD_PTR instance, DWORD flags);
IMPORT UINT WINAPI midiOutClose(HMIXER handle);
#endif

#define MARK 1234u
/* MIXERLINEW は 1 バイト詰めで、x64 では dwUser が 8 バイト。書かれた後は上の 4 バイトを抜いて 32 ビットと同じ並びにして読む。 */
#ifdef _WIN64
#define LINE_BYTES 284
#else
#define LINE_BYTES 280
#endif
#define LINE_WORDS (LINE_BYTES / 4)
#define DESTINATION 0u
#define SOURCE 1u
#define LINEID 2u
#define CONTROL_BYTES 228
#define CONTROL_WORDS (CONTROL_BYTES / 4)
#define MAX_CONTROLS 4

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void error_line(void) {
    put_value(" error", GetLastError());
    put("\r\n");
}

/* 0 で終わる UTF-16 の名前 (`room` 文字まで) と、0 の後ろの文字 (全て同じなら「値x数」) を書く。 */
static void put_text(const char *name, const WORD *text, int room) {
    char copy[72];
    int i;
    int same = 1;
    for (i = 0; i < room && text[i] != 0 && i < 71; i++) {
        copy[i] = (text[i] >= 0x20 && text[i] < 0x7F) ? (char)text[i] : '?';
    }
    copy[i] = 0;
    put(name);
    put("=\"");
    put(copy);
    put("\" rest=");
    i++;
    if (i >= room) {
        put("none");
    } else {
        int from = i;
        for (; i < room; i++) {
            same = same && text[i] == text[from];
        }
        if (same) {
            put_hex(text[from]);
            put("x");
            put_hex(room - from);
        } else {
            for (i = from; i < room; i++) {
                put_hex(text[i]);
                put(i + 1 < room ? "," : "");
            }
        }
    }
}

static void put_words(const DWORD *words, int from, int to) {
    int i;
    for (i = from; i < to; i++) {
        put_hex(words[i]);
        put(i + 1 < to ? "," : "");
    }
}

static void put_line(const char *name, const DWORD *words) {
    const char *bytes = (const char *)words;
    put(name);
    put(" words=");
    put_words(words, 0, 10);
    put_text(" short", (const WORD *)(bytes + 40), 16);
    put_text(" name", (const WORD *)(bytes + 72), 64);
    put(" target=");
    put_words(words, 50, 54);
    put_text(" pname", (const WORD *)(bytes + 216), 32);
    put("\r\n");
}

static void put_control(const DWORD *words) {
    const char *bytes = (const char *)words;
    put("      control words=");
    put_words(words, 0, 5);
    put_text(" short", (const WORD *)(bytes + 20), 16);
    put_text(" name", (const WORD *)(bytes + 52), 64);
    put(" bounds=");
    put_words(words, 45, 51);
    put(" metrics=");
    put_words(words, 51, 57);
    put("\r\n");
}

static UINT line_info(HMIXER mixer, DWORD *words, DWORD flags, DWORD destination, DWORD source, DWORD id) {
    int i;
    UINT result;
    for (i = 0; i < LINE_WORDS; i++) {
        words[i] = 0xCCCCCCCCu;
    }
    words[0] = LINE_BYTES;
    words[1] = destination;
    words[2] = source;
    words[3] = id;
    SetLastError(MARK);
    result = mixerGetLineInfoW(mixer, words, flags);
#ifdef _WIN64
    if (result == 0) {
        DWORD error = GetLastError();
        if (words[6] != 0) {
            put_value("user.high", words[6]);
            put("\r\n");
        }
        for (i = 6; i < LINE_WORDS - 1; i++) {
            words[i] = words[i + 1];
        }
        SetLastError(error);
    }
#endif
    return result;
}

/* MIXERCONTROLDETAILS (24 バイト、x64 では 32 バイト) を作る。番地の欄は 8 バイトの境目にある。 */
#ifdef _WIN64
#define DETAILS_WORDS 8
#else
#define DETAILS_WORDS 6
#endif
static void details_block(DWORD *block, DWORD id, DWORD multiple, DWORD *value) {
    int i;
    for (i = 0; i < DETAILS_WORDS; i++) {
        block[i] = 0;
    }
    block[0] = DETAILS_WORDS * 4;
    block[1] = id;
    block[2] = 1;
    block[3] = multiple;
#ifdef _WIN64
    block[5] = 4;
    block[6] = (DWORD)(WORD_PTR)value;
    block[7] = (DWORD)((WORD_PTR)value >> 32);
#else
    block[4] = 4;
    block[5] = (DWORD)value;
#endif
}

static UINT details(HMIXER mixer, DWORD id, DWORD multiple, DWORD *value) {
    DWORD block[DETAILS_WORDS];
    details_block(block, id, multiple, value);
    SetLastError(MARK);
    return mixerGetControlDetailsW(mixer, block, 0);
}

static void controls(HMIXER mixer, const DWORD *line, DWORD flags, DWORD type, DWORD count) {
    DWORD list[7];
    static DWORD array[MAX_CONTROLS * CONTROL_WORDS];
    DWORD value;
    UINT result;
    DWORD i;
    for (i = 0; i < MAX_CONTROLS * CONTROL_WORDS; i++) {
        array[i] = 0xCCCCCCCCu;
    }
#ifdef _WIN64
    list[0] = 28;
    list[5] = (DWORD)(WORD_PTR)array;
    list[6] = (DWORD)((WORD_PTR)array >> 32);
#else
    list[0] = 24;
    list[5] = (DWORD)array;
#endif
    list[1] = line[3];
    list[2] = type;
    list[3] = count;
    list[4] = CONTROL_BYTES;
    SetLastError(MARK);
    result = mixerGetLineControlsW(mixer, list, flags);
    put_value("      controls", result);
    put_value(" count", list[3]);
    error_line();
    if (result != 0) {
        return;
    }
    for (i = 0; i < count; i++) {
        const DWORD *control = array + i * CONTROL_WORDS;
        put_control(control);
        value = 0xCCCCCCCCu;
        result = details(mixer, control[1], control[4], &value);
        put_value("      details", result);
        put_value(" value", value);
        error_line();
    }
}

static void all_controls(HMIXER mixer, const DWORD *line) {
    DWORD count = line[9] < MAX_CONTROLS ? line[9] : MAX_CONTROLS;
    controls(mixer, line, 0, 0, count);
    controls(mixer, line, 2, 0x50030001u, 1);
}

static void get_id(const char *label, HMIXER object, DWORD flags, int null) {
    UINT id = 9;
    UINT result;
    SetLastError(MARK);
    result = mixerGetID(object, null ? NULL : &id, flags);
    put(label);
    put_value(" result", result);
    put_value(" id", id);
    error_line();
}

/* 物の種類と、指すものの組。結果と番号だけを一行に並べる。 */
static void ids(HMIXER mixer) {
    static const DWORD flags[] = {0, 0x10000000u, 0x20000000u, 0x30000000u, 0x40000000u, 0x50000000u, 0x60000000u, 0x70000000u,
        0x80000000u, 0x90000000u, 0xA0000000u, 0xB0000000u, 0xC0000000u, 0xD0000000u, 0xE0000000u, 0xF0000000u, 1, 0x100u, 0x01000000u, 0x80000001u};
    static const FORMAT format = {1, 1, 8000, 8000, 1, 8, 0};
    HMIXER wave = NULL;
    HMIXER midi = NULL;
    HMIXER objects[7];
    DWORD f;
    DWORD o;
    /* 最初の呼び出しはエラー値が読み込みの跡で揺れるので、一度呼んでおく。 */
    {
        UINT id;
        mixerGetID((HMIXER)(WORD_PTR)0xFFFFFFFFu, &id, 0x10000000u);
    }
    get_id("none.waveout.mapper", (HMIXER)(WORD_PTR)0xFFFFFFFFu, 0x10000000u, 0);
    get_id("none.midiout.mapper", (HMIXER)(WORD_PTR)0xFFFFFFFFu, 0x30000000u, 0);
    waveOutOpen(&wave, 0xFFFFFFFFu, &format, 0, 0, 0);
    midiOutOpen(&midi, 0xFFFFFFFFu, 0, 0, 0);
    get_id("mapper.hwaveout", wave, 0x90000000u, 0);
    get_id("mapper.hmidiout", midi, 0xB0000000u, 0);
    get_id("mapper.waveout", (HMIXER)0, 0x10000000u, 0);
    waveOutClose(wave);
    midiOutClose(midi);
    get_id("closed.hwaveout", wave, 0x90000000u, 0);
    waveOutOpen(&wave, 0, &format, 0, 0, 0);
    midiOutOpen(&midi, 0, 0, 0, 0);
    objects[0] = (HMIXER)0;
    objects[1] = (HMIXER)(WORD_PTR)1;
    objects[2] = mixer;
    objects[3] = (HMIXER)(WORD_PTR)0x1234;
    objects[4] = wave;
    objects[5] = midi;
    objects[6] = (HMIXER)(WORD_PTR)0xFFFFFFFFu;
    for (f = 0; f < sizeof flags / sizeof flags[0]; f++) {
        for (o = 0; o < 7; o++) {
            UINT id = 9;
            UINT result;
            SetLastError(MARK);
            result = mixerGetID(objects[o], &id, flags[f]);
            put_value("flags", flags[f]);
            put_value(" object", o);
            put_value(" result", result);
            put_value(" id", id);
            error_line();
        }
        SetLastError(MARK);
        put_value("  null", mixerGetID((HMIXER)0, NULL, flags[f]));
        error_line();
    }
    waveOutClose(wave);
    midiOutClose(midi);
}

void entry(void) {
    HMIXER mixer = NULL;
    static DWORD line[LINE_WORDS];
    static DWORD source_line[LINE_WORDS];
    UINT result;
    DWORD d;
    DWORD s;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put_value("open", mixerOpen(&mixer, 0, 0, 0, 0));
    put("\r\n");
    for (d = 0; d < 2; d++) {
        result = line_info(mixer, line, DESTINATION, d, 0, 0);
        put_value("dest", d);
        put_value(" result", result);
        error_line();
        if (result != 0) {
            continue;
        }
        put_line("  line", line);
        all_controls(mixer, line);
        for (s = 0; s < line[8] && s < 4; s++) {
            result = line_info(mixer, source_line, SOURCE, d, s, 0);
            put_value("  source", s);
            put_value(" result", result);
            error_line();
            if (result != 0) {
                continue;
            }
            put_line("    line", source_line);
            all_controls(mixer, source_line);
            {
                static DWORD again[LINE_WORDS];
                result = line_info(mixer, again, LINEID, 0, 0, source_line[3]);
                put_value("    byid", result);
                put_value(" source", again[2]);
                error_line();
            }
        }
        result = line_info(mixer, source_line, SOURCE, d, 99, 0);
        put_value("  source.out", result);
        error_line();
    }
    result = line_info(mixer, line, LINEID, 0, 0, 0x12345678u);
    put_value("byid.out", result);
    error_line();
    get_id("id.number", (HMIXER)0, 0, 0);
    get_id("id.number.out", (HMIXER)(WORD_PTR)1, 0, 0);
    get_id("id.number.null", (HMIXER)0, 0, 1);
    get_id("id.handle", mixer, 0x80000000u, 0);
    get_id("id.handle.no-flag", mixer, 0, 0);
    get_id("id.handle.null", mixer, 0x80000000u, 1);
    get_id("id.handle.bad", (HMIXER)(WORD_PTR)0x1234, 0x80000000u, 0);
    get_id("id.waveout", (HMIXER)0, 0x10000000u, 0);
    get_id("id.wavein", (HMIXER)0, 0x20000000u, 0);
    get_id("id.bad-flags", (HMIXER)0, 0x00000005u, 0);
    ids(mixer);
    mixerClose(mixer);
    get_id("id.closed", mixer, 0x80000000u, 0);
    ExitProcess(42);
}
