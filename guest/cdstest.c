/*
 * ChangeDisplaySettingsA の試し (CDS_TEST): 画面を変えずに、その設定へ変えられるかだけを問う。
 * 体験版 4025deebff58 は DirectDraw が列挙した大きさを一つずつ、dmFields に縦横だけを立てて試す (dmSize は置かない)。
 *
 * どの行も "答え,最後のエラー"。
 * - "now": 今の設定の縦横・深さ・周波数。
 * - "size.<dmSize>": 800x600 を dmSize を変えて試す。答えが前と変わった dmSize だけを書く。
 *   0xFFC0 から上は 808 の Windows で呼び出しの中でヒープを壊して落ちるので問わない。
 * - "extra.<dmDriverExtra>": 同じく dmDriverExtra。
 * - "wh.<幅>x<高さ>": 縦横だけの試し。
 * - "bits.<深さ>"・"hz.<周波数>": 800x600 に深さか周波数を足した試し。
 * - "gone.<深さ>": 無い大きさ 801x600 に深さを足した試し。
 * - "fields.<dmFields>": 800x600・32 ビット・今の周波数を置いて、使う欄だけを変えた試し。
 * - "flags.<旗>": 旗に CDS_TEST と他の旗を合わせた試し。
 * - "null": DEVMODE が NULL の試し。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI EnumDisplaySettingsA(const char *device, DWORD mode, void *devmode);
IMPORT LONG WINAPI ChangeDisplaySettingsA(void *devmode, DWORD flags);

#define CDS_TEST 2u
#define ENUM_CURRENT_SETTINGS 0xFFFFFFFFu
#define MARK 1234u
/* DEVMODEA の語の番号と、dmSize を最大まで変えても外を読まれない大きさ。 */
#define SIZE_EXTRA 9u
#define FIELDS 10u
#define BITS 26u
#define WIDTH 27u
#define HEIGHT 28u
#define DISPLAY_FLAGS 29u
#define FREQUENCY 30u
#define WORDS 0x10000u
/* DEVMODEA の大きさと dmFields の旗。 */
#define DEVMODE_SIZE 156u
#define DM_BITS 0x00040000u
#define DM_WIDTH 0x00080000u
#define DM_HEIGHT 0x00100000u
#define DM_FLAGS 0x00200000u
#define DM_FREQUENCY 0x00400000u

static DWORD mode[WORDS];
static DWORD now_bits;
static DWORD now_frequency;

typedef struct {
    DWORD result;
    DWORD error;
} Answer;

static void fill(DWORD fields, DWORD width, DWORD height) {
    mode[SIZE_EXTRA] = DEVMODE_SIZE;
    mode[FIELDS] = fields;
    mode[BITS] = now_bits;
    mode[WIDTH] = width;
    mode[HEIGHT] = height;
    mode[DISPLAY_FLAGS] = 0;
    mode[FREQUENCY] = now_frequency;
}

static Answer test(void *devmode, DWORD flags) {
    Answer answer;
    SetLastError(MARK);
    answer.result = (DWORD)ChangeDisplaySettingsA(devmode, flags);
    answer.error = GetLastError();
    return answer;
}

static void say(Answer answer) {
    put("=");
    put_hex(answer.result);
    put(",");
    put_hex(answer.error);
    put("\r\n");
}

static void changed(const char *name, DWORD value, Answer *before, BOOL first) {
    Answer answer = test(mode, CDS_TEST);
    if (first || answer.result != before->result || answer.error != before->error) {
        put(name);
        put_hex(value);
        say(answer);
    }
    *before = answer;
}

static const DWORD FAR_SIZES[] = {0x200, 0x400, 0x1000, 0x7FFF, 0x8000, 0x9000, 0xC000, 0xF000};

static void sizes(const char *name, DWORD base, DWORD shift) {
    Answer before = {0, 0};
    DWORD i;
    for (i = 0; i <= 0x100; i++) {
        fill(DM_WIDTH | DM_HEIGHT, 800, 600);
        mode[SIZE_EXTRA] = base | (i << shift);
        changed(name, i, &before, i == 0);
    }
    for (i = 0; i < sizeof FAR_SIZES / sizeof FAR_SIZES[0]; i++) {
        fill(DM_WIDTH | DM_HEIGHT, 800, 600);
        mode[SIZE_EXTRA] = base | (FAR_SIZES[i] << shift);
        changed(name, FAR_SIZES[i], &before, FALSE);
    }
}

static const DWORD PLACES[][2] = {
    {0, 0}, {1, 1}, {0, 600}, {800, 0}, {320, 200}, {320, 240}, {400, 300}, {512, 384}, {640, 400}, {640, 480}, {720, 480}, {720, 576},
    {800, 600}, {801, 600}, {800, 601}, {600, 800}, {1024, 768}, {1152, 864}, {1176, 664}, {1280, 600}, {1280, 720}, {1280, 768}, {1280, 800},
    {1280, 960}, {1280, 1024}, {1280, 1440}, {1360, 768}, {1366, 768}, {1440, 900}, {1440, 1080}, {1600, 900}, {1600, 1024}, {1600, 1200},
    {1680, 1050}, {1920, 1080}, {1920, 1200}, {1920, 1440}, {2560, 1440}, {2560, 1600}, {3840, 2160}, {0xFFFFFFFF, 0xFFFFFFFF},
};
static const DWORD DEPTHS[] = {0, 1, 4, 8, 15, 16, 24, 32, 64};
static const DWORD RATES[] = {0, 1, 2, 30, 50, 59, 60, 64, 75, 85, 144, 1000};
static const DWORD USED[] = {
    0, DM_WIDTH, DM_HEIGHT, DM_BITS, DM_FREQUENCY, DM_FLAGS, DM_WIDTH | DM_BITS, DM_HEIGHT | DM_BITS,
    DM_WIDTH | DM_HEIGHT | DM_BITS, DM_WIDTH | DM_HEIGHT | DM_FREQUENCY, DM_WIDTH | DM_HEIGHT | DM_FLAGS,
    DM_WIDTH | DM_HEIGHT | DM_BITS | DM_FREQUENCY, DM_WIDTH | DM_HEIGHT | DM_BITS | DM_FREQUENCY | DM_FLAGS,
    DM_WIDTH | DM_HEIGHT | 1, DM_WIDTH | DM_HEIGHT | 0x80000000u,
};
static const DWORD FLAGS[] = {0x2, 0x6, 0x80000002};

#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cdstest: start\r\n");
    mode[SIZE_EXTRA] = DEVMODE_SIZE;
    line("now", (DWORD)EnumDisplaySettingsA(NULL, ENUM_CURRENT_SETTINGS, mode));
    now_bits = mode[BITS];
    now_frequency = mode[FREQUENCY];
    line("now.width", mode[WIDTH]);
    line("now.height", mode[HEIGHT]);
    line("now.bits", now_bits);
    line("now.frequency", now_frequency);
    sizes("size.", 0, 0);
    sizes("extra.", DEVMODE_SIZE, 16);
    for (i = 0; i < COUNT(PLACES); i++) {
        fill(DM_WIDTH | DM_HEIGHT, PLACES[i][0], PLACES[i][1]);
        put("wh.");
        put_hex(PLACES[i][0]);
        put("x");
        put_hex(PLACES[i][1]);
        say(test(mode, CDS_TEST));
    }
    for (i = 0; i < COUNT(DEPTHS); i++) {
        fill(DM_WIDTH | DM_HEIGHT | DM_BITS, 800, 600);
        mode[BITS] = DEPTHS[i];
        put("bits.");
        put_hex(DEPTHS[i]);
        say(test(mode, CDS_TEST));
    }
    for (i = 0; i < COUNT(DEPTHS); i++) {
        fill(DM_WIDTH | DM_HEIGHT | DM_BITS, 801, 600);
        mode[BITS] = DEPTHS[i];
        put("gone.");
        put_hex(DEPTHS[i]);
        say(test(mode, CDS_TEST));
    }
    for (i = 0; i < COUNT(RATES); i++) {
        fill(DM_WIDTH | DM_HEIGHT | DM_FREQUENCY, 800, 600);
        mode[FREQUENCY] = RATES[i];
        put("hz.");
        put_hex(RATES[i]);
        say(test(mode, CDS_TEST));
    }
    for (i = 0; i < COUNT(USED); i++) {
        fill(USED[i], 800, 600);
        put("fields.");
        put_hex(USED[i]);
        say(test(mode, CDS_TEST));
    }
    for (i = 0; i < COUNT(FLAGS); i++) {
        fill(DM_WIDTH | DM_HEIGHT, 800, 600);
        put("flags.");
        put_hex(FLAGS[i]);
        say(test(mode, FLAGS[i]));
    }
    put("null");
    say(test(NULL, CDS_TEST));
    put("cdstest: end\r\n");
    ExitProcess(42);
}
