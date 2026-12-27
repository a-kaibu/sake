/* InternetCrackUrlA/W のゲストの共通部分 (guest/crackurl*.c)。 */
#include "out.h"

typedef struct {
    DWORD size;
    char *scheme; DWORD scheme_len; int scheme_id;
    char *host; DWORD host_len; unsigned short port; unsigned short pad;
    char *user; DWORD user_len;
    char *pass; DWORD pass_len;
    char *path; DWORD path_len;
    char *extra; DWORD extra_len;
} URL;
IMPORT BOOL WINAPI InternetCrackUrlA(const char *url, DWORD length, DWORD flags, URL *parts);

static char buf[6][300];
IMPORT BOOL WINAPI InternetCrackUrlW(const unsigned short *url, DWORD length, DWORD flags, URL *parts);
__attribute__((unused)) static void num(DWORD v) {
    char t[12]; int n = 11; t[n] = 0;
    do { t[--n] = (char)('0' + v % 10); v /= 10; } while (v);
    put(t + n);
}

static char copy[400];
__attribute__((unused)) static void show(const char *p, int n) {
    char one[2] = {0, 0};
    for (int i = 0; i < n; i++) {
        unsigned char ch = (unsigned char)p[i];
        if (ch == 0) put("~");
        else if (ch < 32 || ch > 126) { put("<"); num(ch); put(">"); }
        else { one[0] = (char)ch; put(one); }
    }
}
/* ポインタの所属は整数の番地で調べる。別の物を指すポインタ同士を比較・減算しない。 */
static inline int points_into(const void *pointer, const void *start, SIZE_T size) {
    SIZE_T address = (SIZE_T)pointer, base = (SIZE_T)start;
    return address >= base && address - base < size;
}
/* want: 部分ごとに 0=求めない、1=ポインタ、2=バッファ。ICU_DECODE/ICU_ESCAPE は呼び出し側のバッファが必要。
 * 混ぜて求めたときに URL やバッファの外を指す答えは中身の寿命が定められていないので、所属だけを記録する。 */
__attribute__((unused)) static void crack(const char *url, DWORD length, DWORD flags, const char *want, DWORD room) {
    URL u;
    for (int i = 0; i < 6; i++) for (int j = 0; j < 300; j++) buf[i][j] = (char)0xee;
    for (unsigned i = 0; i < sizeof(u) / 4; i++) ((DWORD *)&u)[i] = 0;
    u.size = sizeof(u);
    u.scheme_id = 99; u.port = 99;
    char **p[6] = {&u.scheme, &u.host, &u.user, &u.pass, &u.path, &u.extra};
    DWORD *l[6] = {&u.scheme_len, &u.host_len, &u.user_len, &u.pass_len, &u.path_len, &u.extra_len};
    for (int i = 0; i < 6; i++) {
        int w = want[i] - '0';
        *p[i] = w >= 2 ? buf[i] : 0;
        *l[i] = w == 1 ? 1 : w == 2 ? room : 0;
    }
    int n = 0;
    while (url[n]) { copy[n] = url[n]; n++; }
    for (int j = n; j < 400; j++) copy[j] = 0;
    SetLastError(0x5a5a5a5a);
    BOOL ok = InternetCrackUrlA(copy, length, flags, &u);
    DWORD error = GetLastError();
    put(" f"); put_hex(flags); put(" w"); put(want); put(" r"); num(room); put(" L"); num(length);
    put(" ok="); num((DWORD)ok); put(" e="); num(error);
    put(" id="); num((DWORD)u.scheme_id); put(" port="); num(u.port);
    for (int i = 0; i < 6; i++) {
        put(" "); num(*l[i]);
        if (*p[i] == 0) continue;
        if (points_into(*p[i], copy, sizeof copy)) { put("@"); num((DWORD)((SIZE_T)*p[i] - (SIZE_T)copy)); continue; }
        if (*p[i] != buf[i]) {
            int transforms = flags == 0x10000000u || flags == 0x80000000u || flags == 0x90000000u;
            if (ok && transforms && want[i] == '1' && !points_into(*p[i], buf, sizeof buf)) put("{external}");
            else put("{unexpected}");
            continue;
        }
        int last = 0;
        for (int j = 0; j < 120; j++) if ((unsigned char)buf[i][j] != 0xee) last = j + 1;
        put("["); show(buf[i], last); put("]");
    }
    int changed = 0;
    for (int j = 0; j < n; j++) changed |= copy[j] != url[j];
    if (changed) { put(" in="); show(copy, n); }
    put("\r\n");
}
__attribute__((unused)) static void wide(const unsigned short *url, DWORD length, DWORD flags, int pointer, DWORD room) {
    static unsigned short wcopy[300];
    static unsigned short wb[6][200];
    URL u;
    for (unsigned i = 0; i < sizeof(u) / 4; i++) ((DWORD *)&u)[i] = 0;
    u.size = sizeof(u); u.scheme_id = 99; u.port = 99;
    char **p[6] = {&u.scheme, &u.host, &u.user, &u.pass, &u.path, &u.extra};
    DWORD *l[6] = {&u.scheme_len, &u.host_len, &u.user_len, &u.pass_len, &u.path_len, &u.extra_len};
    for (int i = 0; i < 6; i++) {
        for (int j = 0; j < 200; j++) wb[i][j] = 0xeeee;
        *p[i] = pointer ? 0 : (char *)wb[i];
        *l[i] = pointer ? 1 : room;
    }
    for (int j = 0; j < 300; j++) wcopy[j] = 0;
    int n = 0;
    while (url[n]) { wcopy[n] = url[n]; n++; }
    SetLastError(0x5a5a5a5a);
    BOOL ok = InternetCrackUrlW(wcopy, length, flags, &u);
    DWORD error = GetLastError();
    put(" W f"); put_hex(flags); put(" m"); num((DWORD)pointer); put(" r"); num(room); put(" L"); num(length);
    put(" ok="); num((DWORD)ok); put(" e="); num(error); put(" id="); num((DWORD)u.scheme_id); put(" port="); num(u.port);
    for (int i = 0; i < 6; i++) {
        put(" "); num(*l[i]);
        if (*p[i] == 0) continue;
        unsigned short *q = (unsigned short *)*p[i];
        if (q >= wcopy && q < wcopy + 300) { put("@"); num((DWORD)(q - wcopy)); continue; }
        int last = 0;
        for (int j = 0; j < 80; j++) if (wb[i][j] != 0xeeee) last = j + 1;
        put("[");
        for (int j = 0; j < last; j++) { if (j) put(","); put_hex(wb[i][j]); }
        put("]");
    }
    int changed = 0;
    for (int j = 0; j < n; j++) changed |= wcopy[j] != url[j];
    if (changed) put(" in");
    put("\r\n");
}
__attribute__((unused)) static void wide_of(const char *url, DWORD length, DWORD flags, int pointer, DWORD room) {
    static unsigned short text[300];
    int n = 0;
    while (url[n]) { text[n] = (unsigned char)url[n]; n++; }
    text[n] = 0;
    wide(text, length, flags, pointer, room);
}
__attribute__((unused)) static void some(const char *url, const char *want, DWORD room) {
    static unsigned short wcopy[300];
    static unsigned short wb[6][200];
    URL u;
    for (unsigned i = 0; i < sizeof(u) / 4; i++) ((DWORD *)&u)[i] = 0;
    u.size = sizeof(u); u.scheme_id = 99; u.port = 99;
    char **p[6] = {&u.scheme, &u.host, &u.user, &u.pass, &u.path, &u.extra};
    DWORD *l[6] = {&u.scheme_len, &u.host_len, &u.user_len, &u.pass_len, &u.path_len, &u.extra_len};
    for (int i = 0; i < 6; i++) {
        for (int j = 0; j < 200; j++) wb[i][j] = 0xeeee;
        if (want[i] == '2') { *p[i] = (char *)wb[i]; *l[i] = room; }
    }
    int n = 0;
    while (url[n]) { wcopy[n] = url[n]; n++; }
    wcopy[n] = 0;
    SetLastError(0x5a5a5a5a);
    BOOL ok = InternetCrackUrlW(wcopy, 0, 0, &u);
    DWORD error = GetLastError();
    put(" "); put(want); put(" r"); num(room); put(" ok="); num((DWORD)ok); put(" e="); num(error); put(" id="); num((DWORD)u.scheme_id);
    for (int i = 0; i < 6; i++) {
        if (want[i] != '2') continue;
        put(" "); num(*l[i]);
        int last = 0;
        for (int j = 0; j < 80; j++) if (wb[i][j] != 0xeeee) last = j + 1;
        put(":"); num((DWORD)last); if (last && wb[i][last - 1] == 0) put("z");
    }
    put("\r\n");
}
__attribute__((unused)) static void refused(const char *tag, const char *url, DWORD size, DWORD flags, const char *want) {
    URL u;
    for (unsigned i = 0; i < sizeof(u) / 4; i++) ((DWORD *)&u)[i] = 0;
    u.size = size; u.scheme_id = 99; u.port = 99;
    if (want[0] == '1') u.path_len = u.host_len = 1;
    SetLastError(0x5a5a5a5a);
    BOOL ok = InternetCrackUrlA(url, 0, flags, &u);
    DWORD error = GetLastError();
    put(tag); put(" ok="); num((DWORD)ok); put(" e="); num(error); put(" h="); num(u.host_len); put("\r\n");
}
