/*
 * ミキサーの縦断シナリオ (winmm の mixerGetNumDevs・mixerOpen・mixerGetDevCapsA・mixerGetLineInfoA・mixerClose)。NScripter は
 * 起動でミキサーを全て開き、行き先 (destination) ごとの源 (source) の行から CD の音量を探す。
 *
 * CI の Windows の仮想の音声装置 (Scream 3.6) で:
 * - 装置の数、開く (番号 0、範囲の外の番号)、能力 (MIXERCAPSA の 48 バイト、小さい大きさ)。
 * - 行き先ごとに MIXERLINEA (168 バイト) を、その源ごとにも MIXERLINEA を書く。範囲の外の行き先と源、線の番号での引き直し。
 * - 線ごとに mixerGetLineControlsA (全て、MIXERCONTROLA 148 バイト) と、各コントロールの mixerGetControlDetailsA (値、1 チャンネル)。
 * - CD の線の音量を mixerSetControlDetails で変えて読み直し、元に戻す。ハンドルを番号の代わりに渡す mixerGetDevCapsA。
 * - 閉じる (二度目)。
 * ハンドルの数値は書かず、NULL かだけを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned int UINT;
typedef void *HMIXER;

IMPORT UINT WINAPI mixerGetNumDevs(void);
IMPORT UINT WINAPI mixerOpen(HMIXER *mixer, UINT id, DWORD callback, DWORD instance, DWORD flags);
IMPORT UINT WINAPI mixerGetDevCapsA(UINT id, void *caps, UINT size);
IMPORT UINT WINAPI mixerGetLineInfoA(HMIXER mixer, void *line, DWORD flags);
IMPORT UINT WINAPI mixerClose(HMIXER mixer);
IMPORT UINT WINAPI mixerGetLineControlsA(HMIXER mixer, void *controls, DWORD flags);
IMPORT UINT WINAPI mixerGetControlDetailsA(HMIXER mixer, void *details, DWORD flags);
IMPORT UINT WINAPI mixerSetControlDetails(HMIXER mixer, void *details, DWORD flags);

#define MARK 1234u
#define LINE_BYTES 168
#define LINE_WORDS (LINE_BYTES / 4)
#define DESTINATION 0u
#define SOURCE 1u
#define LINEID 2u
#define CONTROL_BYTES 148
#define CONTROL_WORDS (CONTROL_BYTES / 4)
#define MAX_CONTROLS 4
#define VOLUME 0x50030001u

static DWORD cd_control;
static DWORD cd_volume;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void error_line(void) {
    put_value(" error", GetLastError());
    put("\r\n");
}

/* 0 で終わる名前 (長さ `room` まで) を書く。表せない文字は ? にする。続けて 0 の後ろの残りのバイトを、全て同じなら「値x数」、違えば全てを書く。 */
static void put_text(const char *name, const char *text, int room) {
    char copy[72];
    int i;
    int end;
    int same = 1;
    for (i = 0; i < room && text[i] != 0 && i < 71; i++) {
        copy[i] = (text[i] >= 0x20 && text[i] < 0x7F) ? text[i] : '?';
    }
    copy[i] = 0;
    end = i + 1;
    put(name);
    put("=\"");
    put(copy);
    put("\" rest=");
    for (i = end; i < room; i++) {
        same = same && text[i] == text[end];
    }
    if (end >= room) {
        put("none");
    } else if (same) {
        put_hex((unsigned char)text[end]);
        put("x");
        put_hex(room - end);
    } else {
        for (i = end; i < room; i++) {
            put_hex((unsigned char)text[i]);
            put(i + 1 < room ? "," : "");
        }
    }
}

/* 0 で終わる名前だけを書く (MIXERCAPSA の szPname の 0 の後ろは Windows の内側の入れ物の残りで、ポインタのような値が実行ごとに変わる)。 */
static void put_name(const char *name, const char *text, int room) {
    char copy[72];
    int i;
    for (i = 0; i < room && text[i] != 0 && i < 71; i++) {
        copy[i] = (text[i] >= 0x20 && text[i] < 0x7F) ? text[i] : '?';
    }
    copy[i] = 0;
    put(name);
    put("=\"");
    put(copy);
    put("\"");
}

/* MIXERLINEA: 数の欄 (10 語)、短い名前、名前、Target (dwType・dwDeviceID・wMid と wPid・vDriverVersion・szPname)。 */
static void put_line(const char *name, const DWORD *words) {
    const char *bytes = (const char *)words;
    int i;
    put(name);
    put(" words=");
    for (i = 0; i < 10; i++) {
        put_hex(words[i]);
        put(i < 9 ? "," : "");
    }
    put_text(" short", bytes + 40, 16);
    put_text(" name", bytes + 56, 64);
    put(" target=");
    for (i = 30; i < 34; i++) {
        put_hex(words[i]);
        put(i < 33 ? "," : "");
    }
    put_text(" pname", bytes + 136, 32);
    put("\r\n");
}

static UINT line_info(HMIXER mixer, DWORD *words, DWORD flags, DWORD destination, DWORD source, DWORD id) {
    int i;
    for (i = 0; i < LINE_WORDS; i++) {
        words[i] = 0xCCCCCCCCu;
    }
    words[0] = LINE_BYTES;
    words[1] = destination;
    words[2] = source;
    words[3] = id;
    SetLastError(MARK);
    return mixerGetLineInfoA(mixer, words, flags);
}

/* MIXERCONTROLA: 数の欄 (5 語)、短い名前、名前、Bounds (6 語)、Metrics (6 語)。 */
static void put_control(const DWORD *words) {
    const char *bytes = (const char *)words;
    int i;
    put("      control words=");
    for (i = 0; i < 5; i++) {
        put_hex(words[i]);
        put(i < 4 ? "," : "");
    }
    put_text(" short", bytes + 20, 16);
    put_text(" name", bytes + 36, 64);
    put(" bounds=");
    for (i = 25; i < 31; i++) {
        put_hex(words[i]);
        put(i < 30 ? "," : "");
    }
    put(" metrics=");
    for (i = 31; i < 37; i++) {
        put_hex(words[i]);
        put(i < 36 ? "," : "");
    }
    put("\r\n");
}

/* MIXERCONTROLDETAILS (24 バイト) を作って値を 1 つ読む。 */
static UINT details(HMIXER mixer, DWORD id, DWORD multiple, DWORD *value) {
    DWORD block[6];
    block[0] = 24;
    block[1] = id;
    block[2] = 1;
    block[3] = multiple;
    block[4] = 4;
    block[5] = (DWORD)value;
    SetLastError(MARK);
    return mixerGetControlDetailsA(mixer, block, 0);
}

static UINT set_details(HMIXER mixer, DWORD id, DWORD *value) {
    DWORD block[6];
    block[0] = 24;
    block[1] = id;
    block[2] = 1;
    block[3] = 0;
    block[4] = 4;
    block[5] = (DWORD)value;
    SetLastError(MARK);
    return mixerSetControlDetails(mixer, block, 0);
}

/* 線のコントロールを全て書き、各コントロールの値を読む。 */
static void controls(HMIXER mixer, const DWORD *line) {
    DWORD list[6];
    DWORD array[MAX_CONTROLS * CONTROL_WORDS];
    DWORD count = line[9] < MAX_CONTROLS ? line[9] : MAX_CONTROLS;
    DWORD value;
    UINT result;
    DWORD i;
    for (i = 0; i < MAX_CONTROLS * CONTROL_WORDS; i++) {
        array[i] = 0xCCCCCCCCu;
    }
    list[0] = 24;
    list[1] = line[3];
    list[2] = 0;
    list[3] = count;
    list[4] = CONTROL_BYTES;
    list[5] = (DWORD)array;
    SetLastError(MARK);
    result = mixerGetLineControlsA(mixer, list, 0);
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
        if (line[6] == 0x1005 && control[2] == VOLUME) {
            cd_control = control[1];
            cd_volume = value;
        }
    }
}

void entry(void) {
    HMIXER mixer = NULL;
    DWORD caps[12];
    DWORD line[LINE_WORDS];
    DWORD source_line[LINE_WORDS];
    UINT result;
    DWORD destinations;
    DWORD d;
    DWORD s;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mixer: start\r\n");
    SetLastError(MARK);
    put_value("devs", mixerGetNumDevs());
    error_line();
    SetLastError(MARK);
    put_value("devs.again", mixerGetNumDevs());
    error_line();

    SetLastError(MARK);
    result = mixerOpen(&mixer, 7, 0, 0, 0);
    put_value("open.bad", result);
    error_line();
    SetLastError(MARK);
    result = mixerOpen(&mixer, 0, 0, 0, 0);
    put_value("open", result);
    put_value(" handle", mixer != NULL);
    error_line();
    SetLastError(MARK);
    put_value("open.close", mixerClose(mixer));
    error_line();
    SetLastError(MARK);
    result = mixerOpen(&mixer, 0, 0, 0, 0);
    put_value("open.again", result);
    put_value(" handle", mixer != NULL);
    error_line();

    {
        int i;
        for (i = 0; i < 12; i++) {
            caps[i] = 0xCCCCCCCCu;
        }
    }
    SetLastError(MARK);
    result = mixerGetDevCapsA(0, caps, 4);
    put_value("caps.small", result);
    put_value(" word0", caps[0]);
    put_value(" word1", caps[1]);
    error_line();
    SetLastError(MARK);
    result = mixerGetDevCapsA(0, caps, sizeof(caps));
    put_value("caps", result);
    put_value(" ids", caps[0]);
    put_value(" version", caps[1]);
    put_name(" pname", (const char *)caps + 8, 32);
    put_value(" support", caps[10]);
    put_value(" destinations", caps[11]);
    error_line();
    destinations = caps[11];

    for (d = 0; d <= destinations; d++) {
        result = line_info(mixer, line, DESTINATION, d, 0, 0);
        put_value("dest", d);
        put_value(" result", result);
        error_line();
        if (result != 0) {
            continue;
        }
        put_line("  line", line);
        controls(mixer, line);
        for (s = 0; s <= line[8]; s++) {
            result = line_info(mixer, source_line, SOURCE, d, s, 0);
            put_value("  source", s);
            put_value(" result", result);
            error_line();
            if (result == 0) {
                DWORD id = source_line[3];
                put_line("    line", source_line);
                controls(mixer, source_line);
                result = line_info(mixer, source_line, LINEID, 0, 0, id);
                put_value("    byid", result);
                put_value(" source", source_line[2]);
                put_value(" same", result == 0 && source_line[3] == id);
                error_line();
            }
        }
        result = line_info(mixer, source_line, LINEID, 0, 0, line[3]);
        put_value("  byid", result);
        put_value(" same", result == 0 && source_line[1] == line[1] && source_line[3] == line[3]);
        error_line();
    }

    {
        DWORD value = 0x1234;
        DWORD back = 0xCCCCCCCCu;
        UINT set = set_details(mixer, cd_control, &value);
        put_value("set", set);
        error_line();
        result = details(mixer, cd_control, 0, &back);
        put_value("set.read", result);
        put_value(" value", back);
        error_line();
        value = 0x12345678;
        put_value("set.big", set_details(mixer, cd_control, &value));
        error_line();
        back = 0xCCCCCCCCu;
        result = details(mixer, cd_control, 0, &back);
        put_value("set.big.read", result);
        put_value(" value", back);
        error_line();
        value = cd_volume;
        put_value("set.back", set_details(mixer, cd_control, &value));
        error_line();
        put_value("details.bad", details(mixer, 0x7777, 0, &back));
        error_line();
        result = line_info(mixer, line, LINEID, 0, 0, 0x12345);
        put_value("byid.bad", result);
        error_line();
    }

    {
        DWORD i;
        for (i = 0; i < 12; i++) {
            caps[i] = 0xCCCCCCCCu;
        }
        SetLastError(MARK);
        result = mixerGetDevCapsA((UINT)mixer, caps, sizeof(caps));
        put_value("caps.handle", result);
        put_value(" ids", caps[0]);
        put_value(" destinations", caps[11]);
        error_line();
    }

    {
        DWORD value = 0x2345;
        DWORD back = 0xCCCCCCCCu;
        put_value("keep.set", set_details(mixer, cd_control, &value));
        error_line();
        SetLastError(MARK);
        put_value("keep.close", mixerClose(mixer));
        error_line();
        SetLastError(MARK);
        put_value("keep.open", mixerOpen(&mixer, 0, 0, 0, 0));
        error_line();
        result = details(mixer, cd_control, 0, &back);
        put_value("keep.read", result);
        put_value(" value", back);
        error_line();
        value = cd_volume;
        put_value("keep.back", set_details(mixer, cd_control, &value));
        error_line();
    }

    SetLastError(MARK);
    put_value("close", mixerClose(mixer));
    error_line();
    SetLastError(MARK);
    put_value("close.again", mixerClose(mixer));
    error_line();
    put("mixer: end\r\n");
    ExitProcess(42);
}
