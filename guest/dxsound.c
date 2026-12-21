/*
 * 音の圧縮の駆動部 (msacm32) の列挙と、ウィンドウへ知らせるミキサー (winmm の mixerOpen の CALLBACK_WINDOW) の縦断シナリオ。
 * 体験版 4907 は acmDriverEnum で駆動部を順に開いて形式の番号 0x11 (IMA ADPCM) を探し、無ければ終わる。続けて
 * mixerOpen(CALLBACK_WINDOW) で開く。
 *
 * 駆動部ごとに ACMDRIVERDETAILSA と形式の ACMFORMATTAGDETAILSA を書く。ハンドルの数値は書かない。ミキサーは問うだけなら
 * メッセージが届かないことを確かめる (音量を変えたときの知らせは、音の装置の側の都合で数と順が変わるので測らない)。
 */
#include "out.h"
#include "user.h"

typedef BOOL(CALLBACK *DRIVERENUM)(HANDLE id, DWORD instance, DWORD support);

IMPORT UINT WINAPI acmDriverEnum(DRIVERENUM callback, DWORD instance, DWORD flags);
IMPORT UINT WINAPI acmDriverOpen(HANDLE *driver, HANDLE id, DWORD flags);
IMPORT UINT WINAPI acmDriverClose(HANDLE driver, DWORD flags);
IMPORT UINT WINAPI acmDriverDetailsA(HANDLE id, void *details, DWORD flags);
IMPORT UINT WINAPI acmFormatTagDetailsA(HANDLE driver, void *details, DWORD flags);
IMPORT DWORD WINAPI acmGetVersion(void);
IMPORT UINT WINAPI mixerOpen(HANDLE *mixer, UINT id, DWORD callback, DWORD instance, DWORD flags);
IMPORT UINT WINAPI mixerClose(HANDLE mixer);
IMPORT UINT WINAPI mixerGetLineInfoA(HANDLE mixer, void *line, DWORD flags);
IMPORT UINT WINAPI mixerGetLineControlsA(HANDLE mixer, void *controls, DWORD flags);
IMPORT UINT WINAPI mixerGetControlDetailsA(HANDLE mixer, void *details, DWORD flags);
IMPORT UINT WINAPI mixerSetControlDetails(HANDLE mixer, void *details, DWORD flags);

IMPORT void WINAPI Sleep(DWORD ms);

#define MARK 1234u
/* MIXER_OBJECTF_HMIXER */
#define OBJECT_HANDLE 0x80000000u
#define MIXER_WINDOW 0x00010000u

static int listed;
static int stop_after;
static HANDLE first_id;

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void clear(void *at, DWORD bytes) {
    DWORD i;
    for (i = 0; i < bytes; i++) {
        ((unsigned char *)at)[i] = 0;
    }
}

/* ASCII でないバイトは \xNN と書く。 */
static void text(const char *bytes) {
    static const char digits[] = "0123456789abcdef";
    for (; *bytes != 0; bytes++) {
        unsigned char byte = (unsigned char)*bytes;
        char piece[5];
        if (byte < 0x80) {
            piece[0] = (char)byte;
            piece[1] = 0;
        } else {
            piece[0] = '\\';
            piece[1] = 'x';
            piece[2] = digits[byte >> 4];
            piece[3] = digits[byte & 15];
            piece[4] = 0;
        }
        put(piece);
    }
}

static BOOL CALLBACK driver(HANDLE id, DWORD instance, DWORD support) {
    static DWORD details[230];
    DWORD tag[18];
    HANDLE opened = NULL;
    HANDLE other = NULL;
    DWORD i;
    listed++;
    if (first_id == NULL) {
        first_id = id;
    }
    put("driver instance=");
    put_hex(instance);
    put(" support=");
    put_hex(support);
    put("\r\n");
    if (stop_after != 0) {
        return listed < stop_after;
    }
    clear(details, sizeof details);
    details[0] = 0x398;
    SetLastError(MARK);
    answer(" details", acmDriverDetailsA(id, details, 0));
    /* fccType・fccComp・wMid/wPid・vdwACM・vdwDriver・fdwSupport・cFormatTags・cFilterTags・hicon。 */
    for (i = 0; i <= 9; i++) {
        put(i == 0 ? "  " : ",");
        put_hex(i == 9 ? (DWORD)(details[i] != 0) : details[i]);
    }
    put("\r\n  short=");
    text((const char *)&details[10]);
    put("\r\n  long=");
    text((const char *)&details[18]);
    put("\r\n  copyright=");
    text((const char *)&details[50]);
    put("\r\n  licensing=");
    text((const char *)&details[70]);
    put("\r\n  features=");
    text((const char *)&details[102]);
    put("\r\n");
    SetLastError(MARK);
    answer(" open", acmDriverOpen(&opened, id, 0));
    answer(" open.handle", (DWORD)(opened != NULL));
    answer(" open.again", acmDriverOpen(&other, id, 0));
    answer(" open.same", (DWORD)(other == opened));
    answer(" close.again", acmDriverClose(other, 0));
    for (i = 0; i <= details[7]; i++) {
        clear(tag, sizeof tag);
        tag[0] = 0x48;
        tag[1] = i;
        SetLastError(MARK);
        put("  tag ");
        put_hex(acmFormatTagDetailsA(opened, tag, 0));
        put(" ");
        put_hex(GetLastError());
        put(" ");
        put_hex(tag[1]);
        put(",");
        put_hex(tag[2]);
        put(",");
        put_hex(tag[3]);
        put(",");
        put_hex(tag[4]);
        put(",");
        put_hex(tag[5]);
        put(" ");
        put((const char *)&tag[6]);
        put("\r\n");
    }
    SetLastError(MARK);
    answer(" close", acmDriverClose(opened, 0));
    answer(" close.closed", acmDriverClose(opened, 0));
    return TRUE;
}

static void drivers(void) {
    HANDLE opened = NULL;
    DWORD details[230];
    SetLastError(MARK);
    answer("version", acmGetVersion());
    listed = 0;
    SetLastError(MARK);
    answer("enum", acmDriverEnum(driver, 0x1234, 0));
    line("enum.count", (DWORD)listed);
    listed = 0;
    stop_after = 2;
    SetLastError(MARK);
    answer("enum.stop", acmDriverEnum(driver, 5, 0));
    line("enum.count", (DWORD)listed);
    listed = 0;
    stop_after = 100;
    answer("enum.disabled", acmDriverEnum(driver, 5, 0x80000000u));
    line("enum.count", (DWORD)listed);
    SetLastError(MARK);
    answer("enum.null", acmDriverEnum(NULL, 0, 0));
    answer("open.null", acmDriverOpen(&opened, NULL, 0));
    answer("open.noout", acmDriverOpen(NULL, first_id, 0));
    answer("close.null", acmDriverClose(NULL, 0));
    clear(details, sizeof details);
    details[0] = 0x397;
    answer("details.size", acmDriverDetailsA(first_id, details, 0));
    details[0] = 0x398;
    answer("details.null", acmDriverDetailsA(NULL, details, 0));
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 届いたミキサーのメッセージ (0x3D0・0x3D1) を全て書く。 */
static void messages(HWND window, HANDLE mixer) {
    MSG msg;
    DWORD tries;
    for (tries = 0; tries < 20; tries++) {
        while (PeekMessageA(&msg, window, 0x3D0, 0x3D1, PM_REMOVE)) {
            put(" message ");
            put_hex(msg.message);
            put(" ");
            put_hex((DWORD)(msg.wparam == (WPARAM)mixer));
            put(" ");
            put_hex((DWORD)msg.lparam);
            put("\r\n");
        }
        Sleep(10);
    }
}

static void mixer(void) {
    WNDCLASSA wc;
    HWND window;
    HANDLE opened = NULL;
    HANDLE plain = NULL;
    DWORD words[42];
    DWORD controls[6];
    DWORD control[37];
    DWORD details[6];
    DWORD value = 0;
    DWORD kept;
    clear(&wc, sizeof wc);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDxSound";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeDxSound", "mixer", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    line("window", (DWORD)(window != NULL));
    SetLastError(MARK);
    answer("open", mixerOpen(&opened, 0, (DWORD)window, 0, MIXER_WINDOW));
    line("open.handle", (DWORD)(opened != NULL));
    answer("open.nowindow", mixerOpen(&plain, 0, 0, 0, MIXER_WINDOW));
    if (plain != NULL) {
        answer("close.nowindow", mixerClose(plain));
    }
    messages(window, opened);
    clear(words, sizeof words);
    words[0] = 0xA8;
    answer("line", mixerGetLineInfoA(opened, words, 0));
    line("line.id", words[3]);
    clear(controls, sizeof controls);
    clear(control, sizeof control);
    controls[0] = 24;
    controls[1] = words[3];
    controls[2] = 0x50030001u;
    controls[3] = 1;
    controls[4] = 148;
    controls[5] = (DWORD)control;
    answer("control", mixerGetLineControlsA(opened, controls, 2));
    line("control.id", control[1]);
    clear(details, sizeof details);
    details[0] = 24;
    details[1] = control[1];
    details[2] = 1;
    details[4] = 4;
    details[5] = (DWORD)&value;
    answer("get", mixerGetControlDetailsA(opened, details, 0));
    kept = value;
    value = 0xCCCCCCCCu;
    /* 体験版 4907 の形: 番号ではなくハンドルだと言う MIXER_OBJECTF_HMIXER。 */
    answer("get.handle", mixerGetControlDetailsA(opened, details, OBJECT_HANDLE));
    line("get.handle.same", (DWORD)(value == kept));
    messages(window, opened);
    put("set.same\r\n");
    answer("set.same", mixerSetControlDetails(opened, details, OBJECT_HANDLE));
    messages(window, opened);
    value = 0x1234;
    put("set.other\r\n");
    answer("set.other", mixerSetControlDetails(opened, details, OBJECT_HANDLE));
    messages(window, opened);
    value = kept;
    put("set.back\r\n");
    answer("set.back", mixerSetControlDetails(opened, details, OBJECT_HANDLE));
    messages(window, opened);
    value = 0xCCCCCCCCu;
    answer("get.back", mixerGetControlDetailsA(opened, details, OBJECT_HANDLE));
    line("get.back.same", (DWORD)(value == kept));
    answer("close", mixerClose(opened));
    messages(window, opened);
    DestroyWindow(window);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dxsound: start\r\n");
    drivers();
    mixer();
    put("dxsound: end\r\n");
    ExitProcess(42);
}
