/* AnalyzeNumberSubstitution を呼ぶゲストの、置き換えを答える渡し手と受け手。 */
#include "dwsource.h"

typedef HRESULT(WINAPI *ANALYZERFN)(void *self, void **got);
typedef HRESULT(WINAPI *ANALYZEFN)(void *self, void *source, DWORD position, DWORD length, void *sink);
typedef HRESULT(WINAPI *CREATEFN)(void *self, DWORD method, const WCHAR *locale, BOOL ignore, void **got);

static void *analyzer;
static HRESULT sink_failing, numbers_failing;
/* 作った置き換え (1 から)。0 は NULL を答える。 */
static void *created[4];
/* 一度に答える長さと置き換え (尽きたら最後の値)。 */
static DWORD plan_length[8], plan_which[8], plan_count, plan_at;
/* 受けた範囲を書かずに印を付けるか。 */
static BOOL sink_marking;
static unsigned char marked[8192];

static DWORD count_of(void *object) {
    SLOT(object, 1, GETFN)(object);
    return release(object);
}
static DWORD which_of(const void *object) {
    DWORD i;
    for (i = 1; i < 4; i++) {
        if (object == created[i]) {
            return i;
        }
    }
    return 0;
}
static HRESULT WINAPI planned_numbers(void *self, DWORD position, DWORD *length, void **substitution) {
    DWORD i = plan_at < plan_count ? plan_at++ : plan_count - 1;
    (void)self;
    if (source_shown) {
        add_field("  source numbers ", position);
        flush();
    }
    *length = plan_length[i];
    *substitution = created[plan_which[i]];
    if (*substitution != NULL) {
        SLOT(*substitution, 1, GETFN)(*substitution);
    }
    return numbers_failing;
}
static const void *const PLANNED_METHODS[] = {(const void *)source_query, (const void *)source_count, (const void *)source_count, (const void *)source_at, (const void *)source_before, (const void *)source_direction, (const void *)source_named, (const void *)planned_numbers};
static const void *const *planned = PLANNED_METHODS;

static HRESULT WINAPI sink_query(void *self, const GUID *iid, void **got) {
    (void)self, (void)iid;
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI sink_count(void *self) {
    (void)self;
    return 1;
}
static HRESULT WINAPI sink_numbers(void *self, DWORD position, DWORD length, void *substitution) {
    (void)self;
    if (sink_marking) {
        DWORD i;
        for (i = position; i < position + length && i < 8192; i++) {
            marked[i] = 1;
        }
        return 0;
    }
    add_field("  set ", position);
    add_field(" ", length);
    add_field(" ", which_of(substitution));
    add_field(" references ", count_of(substitution));
    flush();
    return sink_failing;
}
static HRESULT WINAPI sink_unused(void *self, DWORD position, DWORD length, const void *a) {
    (void)self, (void)position, (void)length, (void)a;
    add("  sink unused");
    flush();
    return 0;
}
static const void *const SINK_METHODS[] = {(const void *)sink_query, (const void *)sink_count, (const void *)sink_count, (const void *)sink_unused, (const void *)sink_unused, (const void *)sink_unused, (const void *)sink_numbers};
static const void *const *sink = SINK_METHODS;

static HRESULT make(DWORD which, DWORD method, const WCHAR *locale) {
    if (created[which] != NULL) {
        release(created[which]);
        created[which] = NULL;
    }
    return SLOT(factory, 22, CREATEFN)(factory, method, locale, TRUE, &created[which]);
}
/* `string` の範囲を、段落の向き `direction` と答えの並び `plan` で分析する。 */
static HRESULT analyze(const WCHAR *string, DWORD position, DWORD length, DWORD direction, const DWORD *plan, DWORD count) {
    DWORD i, total = 0;
    HRESULT hr;
    while (string[total] != 0) {
        total++;
    }
    source_reading = direction;
    source_text = string;
    source_length = total;
    source_locale = (const WCHAR *)L"en-us";
    plan_at = 0;
    plan_count = count;
    for (i = 0; i < count; i++) {
        plan_length[i] = plan[2 * i];
        plan_which[i] = plan[2 * i + 1];
    }
    hr = SLOT(analyzer, 5, ANALYZEFN)(analyzer, (void *)&planned, position, length, (void *)&sink);
    source_reading = 0;
    return hr;
}
