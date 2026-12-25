/*
 * Direct3D 9 のクエリの規則 (d3d9): 作れる種類、答える大きさと中身、開いて閉じる順、隠れた面を数える値。
 */
#include "d3d9guard.h"

IMPORT void WINAPI Sleep(DWORD ms);

static DWORD what(void *made) {
    return made == NULL ? 0u : (made == (void *)0xCCCCCCCCu ? 2u : 1u);
}

static void key(const char *name, const DWORD *words, DWORD count) {
    DWORD i;
    put(name);
    for (i = 0; i < count; i++) {
        put(".");
        put_hex(words[i]);
    }
}

static void query(DWORD kind) {
    void *made = (void *)0xCCCCCCCCu;
    void *owner = NULL;
    static DWORD words[256];
    DWORD hr = SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, kind, (DWORD)&made);
    DWORD size, i;
    key("query", &kind, 1);
    line("", hr);
    line(" out", what(made));
    try_line(" probe", dev, DEVICE9_CREATE_QUERY, 2, kind, 0, 0, 0);
    if (hr != 0) {
        return;
    }
    size = SLOT(CALL0, made, QUERY9_GET_DATA_SIZE)(made);
    line(" type", SLOT(CALL0, made, QUERY9_GET_TYPE)(made));
    line(" size", size);
    line(" dev.refs", count_of(dev));
    line(" device", SLOT(CALL1, made, QUERY9_GET_DEVICE)(made, (DWORD)&owner));
    line(" same", owner == dev);
    d3d_release(" device.release", owner);
    d3d_fill(words, 256, 0xCCCCCCCCu);
    line(" data.fresh", SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size, 0));
    line(" issue.none", SLOT(CALL1, made, QUERY9_ISSUE)(made, 0));
    line(" issue.both", SLOT(CALL1, made, QUERY9_ISSUE)(made, 3));
    line(" issue.begin", SLOT(CALL1, made, QUERY9_ISSUE)(made, 2));
    line(" issue.begin.again", SLOT(CALL1, made, QUERY9_ISSUE)(made, 2));
    line(" data.open", SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size, 0));
    line(" issue.end", SLOT(CALL1, made, QUERY9_ISSUE)(made, 1));
    line(" issue.end.again", SLOT(CALL1, made, QUERY9_ISSUE)(made, 1));
    for (i = 0; i < 100000 && (hr = SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size, 1)) == 1; i++) {
        Sleep(1);
    }
    line(" data", hr);
    try_line(" data.null", made, QUERY9_GET_DATA, 3, 0, 0, 1, 0);
    try_line(" data.null.size", made, QUERY9_GET_DATA, 3, 0, size, 1, 0);
    d3d_fill(words, 256, 0xCCCCCCCCu);
    line(" data.short", SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size - 1, 1));
    line(" data.long", SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size + 4, 1));
    line(" data.flag", SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size, 2));
    line(" untouched", words[(size + 3) / 4] == 0xCCCCCCCCu);
    d3d_release(" release", made);
}

static const char *const DIGITS[10] = {"0", "1", "2", "3", "4", "5", "6", "7", "8", "9"};

/* 種類 `kind` の答えの中身。開いて閉じる前と、閉じた後の長さごとの、書いた所と書いた値。
 * 変わる値 (メモリーの混み具合の段も機械の様子で変わる) と、種類の大きさより後ろ (Windows の作業領域の残り) は、書いた所だけ。 */
static void contents(DWORD kind) {
    static const BYTE FILLS[2] = {0xCC, 0x33};
    static const DWORD SIZES[] = {24, 0, 1, 2, 3, 4, 5, 7, 8, 9, 16, 17, 19, 20, 21, 24, 32};
    BYTE bytes[2][32];
    void *made = NULL;
    DWORD k, i, step, size, hr = 1;
    if (SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, kind, (DWORD)&made) != 0) {
        return;
    }
    size = SLOT(CALL0, made, QUERY9_GET_DATA_SIZE)(made);
    for (step = 0; step < sizeof(SIZES) / sizeof(SIZES[0]); step++) {
        for (k = 0; k < 2; k++) {
            for (i = 0; i < 32; i++) {
                bytes[k][i] = FILLS[k];
            }
            if (step != 0) {
                SLOT(CALL1, made, QUERY9_ISSUE)(made, 1);
            }
            for (i = 0; i < 100000 && (hr = SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)bytes[k], SIZES[step], 1)) == 1; i++) {
                Sleep(1);
            }
        }
        key(step == 0 ? "fresh" : "contents", &kind, 1);
        put(".");
        put_hex(SIZES[step]);
        put("=");
        put_hex(hr);
        put(" ");
        for (i = 0; i < 32; i++) {
            if (bytes[0][i] == FILLS[0] && bytes[1][i] == FILLS[1]) {
                put("-");
            } else if (i >= size || (step != 0 && (kind == 10 || kind == 12 || (kind == 19 && (i < 8 || i == 16))))) {
                put("#");
            } else if (bytes[0][i] != bytes[1][i]) {
                put("?");
            } else {
                put(bytes[0][i] == 0xDD ? "D" : (bytes[0][i] < 10 ? DIGITS[bytes[0][i]] : "+"));
            }
        }
        put("\r\n");
    }
    d3d_release(" release", made);
}

IMPORT BOOL WINAPI QueryPerformanceFrequency(DWORD *frequency);
IMPORT BOOL WINAPI QueryPerformanceCounter(DWORD *counter);

static DWORD take(void *made, DWORD *words, DWORD size) {
    DWORD i, hr = 1;
    for (i = 0; i < 100000 && (hr = SLOT(CALL3, made, QUERY9_GET_DATA)(made, (DWORD)words, size, 1)) == 1; i++) {
        Sleep(1);
    }
    return hr;
}

/* 時刻の種類の値と、システムの時計の比べ。 */
static void clocks(void) {
    void *stamp = NULL;
    void *rate = NULL;
    void *broken = NULL;
    DWORD first[2] = {0, 0}, second[2] = {0, 0}, rates[2] = {0, 0}, system[2] = {0, 0}, before[2] = {0, 0}, after[2] = {0, 0};
    DWORD flag = 7;
    SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, 10, (DWORD)&stamp);
    SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, 11, (DWORD)&broken);
    SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, 12, (DWORD)&rate);
    SLOT(CALL1, broken, QUERY9_ISSUE)(broken, 2);
    SLOT(CALL1, rate, QUERY9_ISSUE)(rate, 1);
    QueryPerformanceCounter(before);
    SLOT(CALL1, stamp, QUERY9_ISSUE)(stamp, 1);
    line("clock.first", take(stamp, first, 8));
    Sleep(20);
    SLOT(CALL1, stamp, QUERY9_ISSUE)(stamp, 1);
    line("clock.second", take(stamp, second, 8));
    QueryPerformanceCounter(after);
    SLOT(CALL1, broken, QUERY9_ISSUE)(broken, 1);
    line("clock.rate", take(rate, rates, 8));
    line("clock.broken", take(broken, &flag, 4));
    line(" value", flag);
    QueryPerformanceFrequency(system);
    line("clock.rate.same", rates[0] == system[0] && rates[1] == system[1]);
    line("clock.forward", second[1] > first[1] || (second[1] == first[1] && second[0] > first[0]));
    line("clock.after", first[1] > before[1] || (first[1] == before[1] && first[0] >= before[0]));
    line("clock.before", second[1] < after[1] || (second[1] == after[1] && second[0] <= after[0]));
    d3d_release("clock.release", stamp);
    d3d_release("clock.release", broken);
    d3d_release("clock.release", rate);
}

static void *counting[2];

static void issue(DWORD which, DWORD flags) {
    SLOT(CALL1, counting[which], QUERY9_ISSUE)(counting[which], flags);
}

static void counted(const char *name) {
    DWORD words[2] = {0xCCCCCCCCu, 0xCCCCCCCCu};
    DWORD hr = take(counting[0], &words[0], 4);
    take(counting[1], &words[1], 4);
    put("count.");
    d3d_words(name, hr, words, 2);
}

static void box(float left, float top, float right, float bottom, DWORD color) {
    static const float TEX[4] = {0, 0, 1, 1};
    float place[4];
    place[0] = left;
    place[1] = top;
    place[2] = right;
    place[3] = bottom;
    draw_quad(place, TEX, color);
}

/* 隠れた面を数えるクエリが、どの描画の画素を数えるか。 */
static void counts(void) {
    static const DWORD VIEW[6] = {0, 0, 8, 6, 0, 0x3F800000u};
    static const DWORD WHOLE[6] = {0, 0, 64, 48, 0, 0x3F800000u};
    CORNER slope[3];
    DWORD words[1];
    DWORD i;
    for (i = 0; i < 2; i++) {
        SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, 9, (DWORD)&counting[i]);
    }
    counted("fresh");
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    box(0, 0, 5, 5, ~0u);
    issue(0, 1);
    counted("end.only");
    issue(0, 2);
    box(0, 0, 4, 3, ~0u);
    issue(1, 2);
    box(0, 0, 2, 2, ~0u);
    issue(0, 1);
    box(0, 0, 10, 1, ~0u);
    issue(1, 1);
    counted("overlap");
    issue(0, 2);
    box(0, 0, 4, 3, ~0u);
    issue(0, 2);
    box(0, 0, 2, 2, ~0u);
    issue(0, 1);
    counted("again");
    box(0, 0, 7, 7, ~0u);
    issue(0, 1);
    counted("end.twice");
    issue(0, 3);
    box(0, 0, 3, 1, ~0u);
    issue(0, 1);
    counted("both");
    issue(0, 2);
    box(0, 0, 3, 1, ~0u);
    issue(0, 0);
    box(0, 0, 3, 1, ~0u);
    issue(0, 1);
    counted("none");
    issue(0, 2);
    box(0, 0, 4, 3, ~0u);
    issue(0, 3);
    box(0, 0, 2, 2, ~0u);
    counted("both.open");
    issue(0, 1);
    counted("both.closed");
    for (i = 4; i < 8; i++) {
        issue(0, 2);
        box(0, 0, 4, 3, ~0u);
        line("count.issue", SLOT(CALL1, counting[0], QUERY9_ISSUE)(counting[0], i));
        box(0, 0, 2, 2, ~0u);
        issue(0, 1);
        counted("flags");
    }
    issue(0, 2);
    words[0] = 0xCCCCCCCCu;
    line("count.open", SLOT(CALL3, counting[0], QUERY9_GET_DATA)(counting[0], (DWORD)words, 4, 1));
    line(" untouched", words[0] == 0xCCCCCCCCu);
    line("count.open.null", SLOT(CALL3, counting[0], QUERY9_GET_DATA)(counting[0], 0, 0, 1));
    try_line("count.open.null.size", counting[0], QUERY9_GET_DATA, 3, 0, 4, 1, 0);
    issue(0, 1);
    take(counting[0], words, 4);
    try_line("count.null.wild", counting[0], QUERY9_GET_DATA, 3, 8, 0, 1, 0);
    issue(0, 2);
    clear_target(0xFF112233u);
    issue(0, 1);
    counted("clear");
    issue(0, 2);
    SLOT(CALL3, dev, DEVICE9_COLOR_FILL)(dev, (DWORD)target, 0, 0);
    issue(0, 1);
    counted("fill");
    issue(0, 2);
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)VIEW);
    box(-5, -5, 50, 40, ~0u);
    SLOT(CALL1, dev, DEVICE9_SET_VIEWPORT)(dev, (DWORD)WHOLE);
    issue(0, 1);
    counted("viewport");
    issue(0, 2);
    render_state(27, 1);
    render_state(19, 5);
    render_state(20, 6);
    box(0, 0, 4, 3, 0x00FFFFFFu);
    render_state(27, 0);
    issue(0, 1);
    counted("transparent");
    issue(0, 2);
    corner(&slope[0], 1.25f, 0.5f, ~0u, 0, 0);
    corner(&slope[1], 30.75f, 9.125f, ~0u, 0, 0);
    corner(&slope[2], 3.5f, 40.0f, ~0u, 0, 0);
    draw(4, 1, slope, 3);
    issue(0, 1);
    counted("slope");
    issue(0, 2);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    box(0, 0, 4, 3, ~0u);
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    issue(0, 1);
    counted("scenes");
    for (i = 0; i < 2; i++) {
        d3d_release("count.release", counting[i]);
    }
    line("dev.refs", count_of(dev));
}

static void interfaces(void) {
    static const DWORD UNKNOWN[4] = {0, 0, 0x000000C0u, 0x46000000u};
    static const DWORD QUERY[4] = {0xD9771460u, 0x4F26A695u, 0xB827D3BBu, 0xCC41B540u};
    static const DWORD OTHER[4] = {0xD0223B96u, 0x43FDBF7Au, 0x3BA4BD92u, 0xEBB9820Du};
    const DWORD *ids[3];
    void *made = NULL;
    void *seen;
    DWORD i, hr;
    ids[0] = UNKNOWN;
    ids[1] = QUERY;
    ids[2] = OTHER;
    SLOT(CALL2, dev, DEVICE9_CREATE_QUERY)(dev, 8, (DWORD)&made);
    for (i = 0; i < 3; i++) {
        seen = (void *)0xCCCCCCCCu;
        hr = SLOT(CALL2, made, 0)(made, (DWORD)ids[i], (DWORD)&seen);
        line("interface", hr);
        line(" same", seen == made);
        line(" out", what(seen));
        if (hr == 0) {
            d3d_release(" release", seen);
        }
    }
    try_line("query.device.null", made, QUERY9_GET_DEVICE, 1, 0, 0, 0, 0);
    line("query.device.answer", trying.answer);
    line("open", SLOT(CALL1, made, QUERY9_ISSUE)(made, 2));
    d3d_release("open.release", made);
}

void entry(void) {
    static const DWORD KINDS[] = {8, 9, 10, 11, 12, 19};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9query: start\r\n");
    open_device(64, 48);
    for (i = 0; i < 21; i++) {
        query(i);
    }
    for (i = 0; i < sizeof(KINDS) / sizeof(KINDS[0]); i++) {
        contents(KINDS[i]);
    }
    clocks();
    counts();
    interfaces();
    close_device();
    put("d3d9query: end\r\n");
    ExitProcess(42);
}
