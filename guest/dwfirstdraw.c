/*
 * レイアウトの寸法を求めるときの、プロセスで初めての仕事が変える最後のエラー。
 *
 * 列ごとに自分をもう一つ起こす。子は、列の文字が決めるレイアウトを順に作って GetMetrics を呼び、呼ぶ前に 4660 にした最後のエラーを、
 * 終了コードに 2 ビットずつ詰める (3 = 変わらない、0 = 0、1 = ERROR_FILE_NOT_FOUND、2 = 他)。`!` の後の列は、寸法の代わりに描く。
 *
 * - g・p・u: MS ゴシック・MS P ゴシック・MS UI Gothic の字だけの文。b: 太字。k: 仮名。m: 二つの書体。z: 二つの大きさ。
 * - n・q: 改行のある文 (MS ゴシック・MS P ゴシック)。t: タブ。s・w: 字の間隔 (MS ゴシック・MS P ゴシック)。j: 両端揃え。r: 右から読む。
 * - e: 結合する記号。
 * - 5: 大きさの違う範囲を持つ下線と取り消し線の文 (guest/dwunder.c の sizes)。6: 下線の途切れる文 (同 holed)。
 * - i・o: h から地域を除いた文と、太字を除いた文。
 * - f: 日本語の地域と MS P ゴシックの範囲。
 * - 1〜4: 一つの下線と取り消し線の文に、地域 (1)、書体 (2)、太さ (3)、字の間隔 (4) を順に足したもの (guest/dwunder.c の split と同じ)。
 * - l: 日本語の地域の範囲。h: 地域・MS P ゴシック・太字の範囲を重ねた文。v: h に字の間隔を足した文 (guest/dwunder.c の spaced と同じ範囲)。
 *
 * 書体の字を読む準備は Windows のプロセスの外 (書体の貯えの係 FontCache) に残るので、同じ列を一度流してから表にする。それでも、行の中で
 * 字の組を初めて太字で使うレイアウトの値は、貯えが太字を持つかで 4660 のままか 0 に変わり、いつ持つかはゲストから決められない (何分待っても持たない
 * 機械がある) ので、`?` と書いて比べない。字の間隔のあるレイアウト (v) は持つかによらず 0 にするので、v が初めての行は書く。
 */
#include "dwrender.h"
#include "dwwarm.h"

static const WCHAR PROPORTIONAL[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR INTERFACE[] = {'M', 'S', ' ', 'U', 'I', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR LETTERS[] = {'a', 'b', 'c'};
static const WCHAR KANA[] = {0x3042, 0x3044};
static const WCHAR BROKEN[] = {'a', '\n'};
static const WCHAR TABBED[] = {'a', '\t', 'b'};
static const WCHAR ACCENTED[] = {'e', 0x0301};

static const WCHAR NIHON[] = {'j', 'a', '-', 'j', 'p', 0};

/* 地域・書体・太さの範囲を重ねた 12 字の文。spaced なら字の間隔も足す。 */
static void *stacked(BOOL spaced, BOOL located, BOOL bold) {
    void *layout = laid(&SAMPLES[13], 0x447a0000u, 0x41800000u);
    if (located) {
        SLOT(layout, 41, NAMEDFN)(layout, NIHON, 0, 4);
    }
    SLOT(layout, 31, NAMEDFN)(layout, PROPORTIONAL, 2, 5);
    if (bold) {
        SLOT(layout, 32, RANGEDFN)(layout, 700, 5, 4);
    }
    if (spaced) {
        SLOT(layout, 69, SPACEDFN)(layout, F_ONE, 0x40000000u, 0, 3, 5);
    }
    return layout;
}

static void *kept;

/* 一つの文に範囲を足していく。 */
static void *grown(char step) {
    if (kept == NULL) {
        kept = laid(&SAMPLES[13], 0x447a0000u, 0x41800000u);
        SLOT(kept, 36, RANGEDFN)(kept, 1, 0, 12);
        SLOT(kept, 37, RANGEDFN)(kept, 1, 0, 12);
    }
    if (step == '1') {
        SLOT(kept, 41, NAMEDFN)(kept, NIHON, 0, 4);
    }
    if (step == '2') {
        SLOT(kept, 31, NAMEDFN)(kept, PROPORTIONAL, 2, 5);
    }
    if (step == '3') {
        SLOT(kept, 32, RANGEDFN)(kept, 700, 5, 4);
    }
    if (step == '4') {
        SLOT(kept, 69, SPACEDFN)(kept, F_ONE, 0x40000000u, 0, 3, 5);
    }
    return kept;
}

/* 大きさを 3 字ずつ変えた、下線と取り消し線の文。holed なら一字の下線を抜く。 */
static void *ruled(DWORD first, DWORD second, BOOL holed) {
    void *layout = laid(&SAMPLES[13], 0x447a0000u, 0x41800000u);
    SLOT(layout, 36, RANGEDFN)(layout, 1, 0, 9);
    SLOT(layout, 37, RANGEDFN)(layout, 1, 0, 9);
    SLOT(layout, 35, RANGEDFN)(layout, first, 0, 3);
    SLOT(layout, 35, RANGEDFN)(layout, second, 3, 3);
    if (holed) {
        SLOT(layout, 36, RANGEDFN)(layout, 0, 6, 1);
    }
    return layout;
}

static void *kind(char letter) {
    const WCHAR *family = letter == 'p' || letter == 'q' || letter == 'w' ? PROPORTIONAL : letter == 'u' ? INTERFACE : GOTHIC;
    const WCHAR *units = LETTERS;
    DWORD length = COUNT(LETTERS);
    void *format = NULL, *layout = NULL;
    switch (letter) {
    case 'k': units = KANA; length = COUNT(KANA); break;
    case 'n':
    case 'q': units = BROKEN; length = COUNT(BROKEN); break;
    case 't': units = TABBED; length = COUNT(TABBED); break;
    case 'e': units = ACCENTED; length = COUNT(ACCENTED); break;
    case '5': return ruled(0x41c00000u, 0x41800000u, FALSE);
    case '6': return ruled(0x41800000u, 0x41800000u, TRUE);
    case '1':
    case '2':
    case '3':
    case '4': return grown(letter);
    case 'h': return stacked(FALSE, TRUE, TRUE);
    case 'i': return stacked(FALSE, FALSE, TRUE);
    case 'o': return stacked(FALSE, TRUE, FALSE);
    case 'v': return stacked(TRUE, TRUE, TRUE);
    default: break;
    }
    SLOT(factory, 15, FORMATFN)(factory, family, NULL, letter == 'b' ? 700 : 400, 0, 5, 0x41800000u, ENGLISH, &format);
    SLOT(factory, 18, LAYOUTFN)(factory, units, length, format, 0x447a0000u, 0x42c80000u, &layout);
    if (letter == 'm') {
        SLOT(layout, 31, NAMEDFN)(layout, PROPORTIONAL, 1, 1);
    }
    if (letter == 'z') {
        SLOT(layout, 35, RANGEDFN)(layout, 0x41c00000u, 1, 1);
    }
    if (letter == 's' || letter == 'w') {
        SLOT(layout, 69, SPACEDFN)(layout, F_ONE, 0, 0, 0, 1);
    }
    if (letter == 'j') {
        SLOT(layout, 3, SETFN)(layout, 3);
    }
    if (letter == 'f') {
        SLOT(layout, 41, NAMEDFN)(layout, NIHON, 0, 2);
        SLOT(layout, 31, NAMEDFN)(layout, PROPORTIONAL, 1, 1);
    }
    if (letter == 'l') {
        SLOT(layout, 41, NAMEDFN)(layout, NIHON, 0, 2);
    }
    if (letter == 'r') {
        SLOT(layout, 6, SETFN)(layout, 1);
    }
    return layout;
}

static HRESULT WINAPI silent_query(void *self, const GUID *iid, void **got) { (void)self; (void)iid; *got = NULL; return (HRESULT)0x80004002u; }
static HRESULT WINAPI silent_snapping(void *self, void *context, BOOL *disabled) { (void)self; (void)context; *disabled = 1; return 0; }
static HRESULT WINAPI silent_run(void *self, void *context, DWORD x, DWORD y, DWORD measuring, const GlyphRun *run, const RunDescription *about, void *effect) {
    (void)self; (void)context; (void)x; (void)y; (void)measuring; (void)run; (void)about; (void)effect;
    return 0;
}
static HRESULT WINAPI silent_line(void *self, void *context, DWORD x, DWORD y, const DWORD *words, void *effect) {
    (void)self; (void)context; (void)x; (void)y; (void)words; (void)effect;
    return 0;
}
static const void *const SILENT[] = {(const void *)silent_query, (const void *)on_add_ref, (const void *)on_release, (const void *)silent_snapping, (const void *)on_transform, (const void *)on_pixels, (const void *)silent_run, (const void *)silent_line, (const void *)silent_line, (const void *)on_inline};
static const void *const *silent = SILENT;

static void child(const char *kinds) {
    DWORD answers = 0, i;
    BOOL drawing = kinds[0] == '!';
    HRESULT made = DWriteCreateFactory(0, &IID_FACTORY, &factory);
    if (made != 0) {
        ExitProcess((DWORD)made);
    }
    if (drawing) {
        kinds++;
    }
    for (i = 0; kinds[i]; i++) {
        DWORD metrics[9], error;
        void *layout = kind(kinds[i]);
        SetLastError(MARK);
        if (drawing) {
            SLOT(layout, 58, DRAWFN)(layout, NULL, (void *)&silent, 0, 0);
        } else {
            SLOT(layout, 60, OUTFN)(layout, metrics);
        }
        error = GetLastError();
        answers |= (error == MARK ? 3u : error == 0 ? 0u : error == 2 ? 1u : 2u) << (2 * i);
        if (layout != kept) {
            release(layout);
        }
    }
    ExitProcess(answers);
}

/*
 * 行の中で、書体の貯えで値の変わるレイアウトの番号を立てた集まり。太字を初めて使うレイアウトで、字の組ごとに数える: `abc` の文 (b) と、
 * 重ねた文 (h・i・3)。字の間隔のある v より後は変わらない。
 */
static DWORD cached(const char *kinds) {
    DWORD i, at = 0, set = 0;
    BOOL plain = 1, stacks = 1;
    for (i = 0; kinds[i] && kinds[i] != 'v'; i++) {
        char letter = kinds[i];
        if (letter == 'b' && plain) {
            plain = 0;
            set |= 1u << at;
        }
        if ((letter == 'h' || letter == 'i' || letter == '3') && stacks) {
            stacks = 0;
            set |= 1u << at;
        }
        at += letter != '!';
    }
    return set;
}

static void row_of(const char *kinds, BOOL shown) {
    static const char *const NAMES[] = {"0", "2", "other", "-"};
    DWORD code = 0, i, at = 0;
    if (!run_self(kinds, &code)) {
        result("CreateProcessA", (HRESULT)GetLastError());
        return;
    }
    if (!shown) {
        return;
    }
    add(kinds);
    add(":");
    for (i = 0; kinds[i]; i++) {
        if (kinds[i] != '!') {
            add(" ");
            add(cached(kinds) >> at++ & 1u ? "?" : NAMES[code & 3u]);
            code >>= 2;
        }
    }
    flush();
}

void entry(void) {
    static const char *const ROWS[] = {
        "gg", "pp", "uu", "bb", "kk", "mm", "zz", "nn", "qq", "tt", "ss", "ww", "jj", "rr", "ee",
        "pn", "pq", "ps", "pw", "pe", "pj", "pr", "pm", "up", "mn", "mw", "np", "nq", "sp", "sn", "ns", "ew", "wn", "pwn",
        "!gg", "!pp", "!nn", "!ww", "!pw", "ll", "hh", "vv", "hv", "sv", "!ll", "!hh", "!vv", "!hv",
        "ff", "bf", "fb", "1234", "!1234", "234", "34", "4", "!4", "24",
        "ii", "oo", "ih", "oh", "hi", "bh",
        "51234", "61234", "5", "62", "56", "!51234", "!61234", "!562",
    };
    const char *kinds = self_argument();
    DWORD i;
    if (kinds != NULL) {
        child(kinds);
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwfirstdraw: start\r\n");
    /* 書体の準備はプロセスをまたいで残るので、表にする前に一度ずつ済ませる。 */
    for (i = 0; i < COUNT(ROWS); i++) {
        row_of(ROWS[i], FALSE);
    }
    for (i = 0; i < COUNT(ROWS); i++) {
        row_of(ROWS[i], TRUE);
    }
    put("dwfirstdraw: done\r\n");
    ExitProcess(42);
}
