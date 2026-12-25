/* 一時の測定: dwunder の前半のどれが、書体を混ぜた描画の最後のエラーを決めるか。 */
#define entry dwunder_entry
#include "dwunder.c"
#undef entry

static HRESULT WINAPI q_query(void *self, const GUID *iid, void **got) { (void)self; (void)iid; *got = NULL; return (HRESULT)0x80004002u; }
static HRESULT WINAPI q_snapping(void *self, void *context, BOOL *disabled) { (void)self; (void)context; *disabled = 0; return 0; }
static HRESULT WINAPI q_transform(void *self, void *context, DWORD *matrix) {
    DWORD i;
    (void)self; (void)context;
    for (i = 0; i < 6; i++) {
        matrix[i] = i == 0 || i == 3 ? F_ONE : 0;
    }
    return 0;
}
static HRESULT WINAPI q_pixels(void *self, void *context, DWORD *pixels) { (void)self; (void)context; *pixels = F_ONE; return 0; }
static HRESULT WINAPI q_run(void *self, void *context, DWORD x, DWORD y, DWORD measuring, const GlyphRun *run, const RunDescription *about, void *effect) {
    (void)self; (void)context; (void)x; (void)y; (void)measuring; (void)run; (void)about; (void)effect;
    return 0;
}
static HRESULT WINAPI q_line(void *self, void *context, DWORD x, DWORD y, const DWORD *words, void *effect) {
    (void)self; (void)context; (void)x; (void)y; (void)words; (void)effect;
    return 0;
}
static const void *const QUIET[] = {(const void *)q_query, (const void *)on_add_ref, (const void *)on_release, (const void *)q_snapping, (const void *)q_transform, (const void *)q_pixels, (const void *)q_run, (const void *)q_line, (const void *)q_line, (const void *)on_inline};

IMPORT HANDLE WINAPI CreateFileA(LPCSTR name, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE template_file);
static DWORD coded(void) {
    DWORD error = GetLastError();
    return error == MARK ? 3u : error == 0 ? 0u : error == 2 ? 1u : 2u;
}
static DWORD measured_draw(void *layout) {
    SetLastError(MARK);
    SLOT(layout, 58, DRAWFN)(layout, (void *)7, (void *)&renderer, 0, 0);
    return coded();
}
static void probe_child(const char *kinds) {
    static const DWORD SIZES[][3] = {{0x41c00000u, 0x41800000u, 0x41800000u}, {0x41000000u, 0x41c00000u, 0x41800000u}, {0x41c00000u, 0x41000000u, 0x42000000u}, {0x41d00000u, 0x41500000u, 0x41980000u}};
    DWORD answers = 0, i, k;
    void *layout;
    /* I = 分けた工場、C = 書体の集まりを先に取る。 */
    if (DWriteCreateFactory(kinds[0] == 'I' ? 1u : 0u, &IID_FACTORY, &factory) != 0) {
        ExitProcess(0xffff);
    }
    if (kinds[0] == 'I') {
        kinds++;
    }
    if (kinds[0] == 'C') {
        SLOT(factory, 3, COLLECTIONFN)(factory, &collection, 0);
        kinds++;
    }
    renderer = QUIET;
    if (kinds[0] == 'L') {
        out = CreateFileA("dwprobe.out", 0x40000000u, 3, NULL, 2, 0x80, NULL);
        renderer = LINED;
        kinds++;
    }
    for (i = 0; kinds[i]; i++) {
        if (kinds[i] >= '0' && kinds[i] <= '3') {
            layout = lined_layout(&SAMPLES[13], 0x447a0000u, 0, 9);
            for (k = 0; k < 3; k++) {
                SLOT(layout, 35, RANGEDFN)(layout, SIZES[kinds[i] - '0'][k], k * 3, 3);
            }
            measured_draw(layout);
            release(layout);
        }
        if (kinds[i] == 'E') {
            layout = lined_layout(&SAMPLES[13], 0x447a0000u, 0, 12);
            SLOT(layout, 38, EFFECTFN)(layout, (void *)&effects[0], 2, 3);
            SLOT(layout, 38, EFFECTFN)(layout, (void *)&effects[1], 5, 3);
            measured_draw(layout);
            SLOT(layout, 36, RANGEDFN)(layout, 0, 6, 1);
            measured_draw(layout);
            release(layout);
        }
        if (kinds[i] == 'e' || kinds[i] == 'h') {
            layout = lined_layout(&SAMPLES[13], 0x447a0000u, 0, 12);
            if (kinds[i] == 'e') {
                SLOT(layout, 38, EFFECTFN)(layout, (void *)&effects[0], 2, 3);
                SLOT(layout, 38, EFFECTFN)(layout, (void *)&effects[1], 5, 3);
            } else {
                SLOT(layout, 36, RANGEDFN)(layout, 0, 6, 1);
            }
            measured_draw(layout);
            release(layout);
        }
    }
    layout = lined_layout(&SAMPLES[13], 0x447a0000u, 0, 12);
    SLOT(layout, 41, NAMEDFN)(layout, JAPANESE, 0, 4);
    measured_draw(layout);
    SLOT(layout, 31, NAMEDFN)(layout, PROPORTIONAL, 2, 5);
    answers |= measured_draw(layout);
    SLOT(layout, 32, RANGEDFN)(layout, 700, 5, 4);
    answers |= measured_draw(layout) << 2;
    SLOT(layout, 69, SPACEDFN)(layout, F_ONE, 0x40000000u, 0, 3, 5);
    answers |= measured_draw(layout) << 4;
    ExitProcess(answers);
}

void entry(void) {
    static const char *const ROWS[] = {"-", "I-", "C-", "IC-", "I0123E", "IC0123E", "ICL0123E", "IE", "ICLE", "IC0", "C0123E", "IL-"};
    static const char *const NAMES[] = {"0", "2", "other", "-"};
    const char *kinds = self_argument();
    DWORD i, k, code, round;
    if (kinds != NULL) {
        probe_child(kinds);
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwprobe: start\r\n");
    for (round = 0; round < 2; round++) {
        for (i = 0; i < COUNT(ROWS); i++) {
            code = 0xffff;
            run_self(ROWS[i], &code);
            if (round == 0) {
                continue;
            }
            add(ROWS[i]);
            add(":");
            for (k = 0; k < 3; k++) {
                add(" ");
                add(NAMES[(code >> (2 * k)) & 3u]);
            }
            flush();
        }
    }
    put("dwprobe: done\r\n");
    ExitProcess(42);
}
