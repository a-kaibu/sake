/*
 * guest/crt/quartz.c の標本の入れ物・標本・作る口・知らせの証明 (CBMC)。ビルドする DLL と同じ本体を取り込み、kernel32・ole32・
 * user32 と互換層の口だけをここで置く。フィルタの方法を呼ぶ所と、スレッドの並びは縦断試験 (guest/dsmovie.c・dsalloc.c) が見る。
 */
#define SAKE_PROOF 1
#define __stdcall
#define __cdecl
#define __declspec(kind)
#include "../quartz.c"

DWORD nondet_dword(void);
LONG nondet_long(void);
TIME nondet_time(void);
BOOL nondet_bool(void);

static int unsupported_calls, posted, music_graphs, sections;
static DWORD last_error;

/* 互換層はここで実行を止めるので、後は続かない。 */
void CrtUnsupported(const char *api, const char *what) {
    (void)api; (void)what;
    unsupported_calls++;
    __CPROVER_assume(FALSE);
}
void *MusicGraphOn(HANDLE noticed) { (void)noticed; static void *table[1]; music_graphs++; return table; }
HANDLE GetProcessHeap(void) { return (HANDLE)1; }
void *__CPROVER_allocate(__CPROVER_size_t size, __CPROVER_bool zero);
/* 一つの証明が作るのは入れ物かグラフの一つまで。断ることもある。 */
static BOOL heap_empty;
void *HeapAlloc(HANDLE heap, DWORD flags, DWORD size) {
    (void)heap;
    __CPROVER_assert(flags == 8, "0 で埋めた塊を頼む");
    return heap_empty ? NULL : __CPROVER_allocate(size, 1);
}
static int freed;
BOOL HeapFree(HANDLE heap, DWORD flags, void *block) { (void)heap; (void)flags; __CPROVER_assert(block != NULL, "捨てる塊がある"); freed++; return TRUE; }
BOOL VirtualFree(void *at, DWORD size, DWORD kind) { (void)at; __CPROVER_assert(size == 0 && kind == 0x8000u, "全てを返す"); return TRUE; }
void SetLastError(DWORD error) { last_error = error; }
DWORD GetLastError(void) { return last_error; }
void InitializeCriticalSection(CRITICAL_SECTION *section) { (void)section; }
void DeleteCriticalSection(CRITICAL_SECTION *section) { (void)section; __CPROVER_assert(sections == 0, "持ったまま捨てない"); }
void EnterCriticalSection(CRITICAL_SECTION *section) { (void)section; sections++; }
void LeaveCriticalSection(CRITICAL_SECTION *section) { (void)section; sections--; __CPROVER_assert(sections >= 0, "持っている錠だけを放す"); }
LONG InterlockedIncrement(volatile LONG *value) { return ++*value; }
LONG InterlockedDecrement(volatile LONG *value) { return --*value; }
HANDLE CreateEventA(void *security, BOOL manual, BOOL signalled, const char *name) { (void)security; (void)manual; (void)signalled; (void)name; return (HANDLE)2; }
BOOL SetEvent(HANDLE event) { (void)event; return TRUE; }
BOOL ResetEvent(HANDLE event) { (void)event; return TRUE; }
BOOL CloseHandle(HANDLE handle) { (void)handle; return TRUE; }
BOOL PostMessageA(HWND window, UINT message, DWORD wparam, LONG lparam) { (void)window; (void)message; (void)wparam; (void)lparam; posted++; return TRUE; }

static GUID any_guid(void) {
    GUID id;
    DWORD *words = (DWORD *)&id;
    words[0] = nondet_dword(); words[1] = nondet_dword(); words[2] = nondet_dword(); words[3] = nondet_dword();
    return id;
}

/* 範囲: quartz.c の round_up (CBMC)。0x7FFF0000 までの大きさと、32768 までの 2 の累乗の境界。 */
/* cbmc::proof unwind(1) */
void quartz_round_up(void) {
    DWORD size = nondet_dword(), align = 1u << (nondet_dword() & 15u), up;
    __CPROVER_assume(size <= 0x7FFF0000u);
    up = round_up(size, align);
    __CPROVER_assert(up >= size && up - size < align && (up & (align - 1)) == 0, "size 以上で一番小さい align の倍数");
}

/* 範囲: quartz.c の IMemAllocator::SetProperties (CBMC)。0x1000000 までの大きさ・0x10000 までの前置き・1・4・16・4096 と正でない境界、Commit と貸し出しの有無。並行に動く他のスレッドを除く。 */
/* cbmc::proof unwind(1) */
void quartz_pool_set(void) {
    static POOL pool;
    PROPS want = {nondet_long(), nondet_long(), nondet_long(), nondet_long()}, got = {1, 1, 1, 1}, before = {nondet_long(), nondet_long(), nondet_long(), nondet_long()};
    BOOL committed = nondet_bool(), lent = nondet_bool();
    HRESULT hr, expected;
    __CPROVER_assume(want.bytes >= 0 && want.bytes <= 0x1000000 && want.prefix >= 0 && want.prefix <= 0x10000);
    __CPROVER_assume(want.align <= 0 || want.align == 1 || want.align == 4 || want.align == 16 || want.align == 0x1000);
    pool.props = before;
    pool.committed = committed;
    pool.lent = lent ? 1 : 0;
    expected = want.align <= 0 ? VFW_E_BADALIGN : committed ? VFW_E_ALREADY_COMMITTED : lent ? VFW_E_BUFFERS_OUTSTANDING : S_OK;
    hr = pool_set(&pool, &want, &got);
    __CPROVER_assert(hr == expected, "断る理由は、境界・Commit の済み・貸した標本の順に見る");
    if (hr == S_OK) {
        __CPROVER_assert(got.buffers == want.buffers && got.align == want.align && got.prefix == want.prefix, "大きさの他は頼まれたまま");
        __CPROVER_assert(got.bytes >= want.bytes && got.bytes - want.bytes < want.align && (got.bytes + got.prefix) % got.align == 0, "前置きと合わせて境界の倍数");
        __CPROVER_assert(pool.props.bytes == got.bytes && pool.props.buffers == got.buffers, "答えたものを覚える");
    } else {
        __CPROVER_assert(got.buffers == 0 && got.bytes == 0 && got.align == 0 && got.prefix == 0, "断ったら 0 を書く");
        __CPROVER_assert(pool.props.buffers == before.buffers && pool.props.bytes == before.bytes, "断ったら変えない");
    }
    __CPROVER_assert(pool_set(&pool, NULL, &got) == E_POINTER && pool_set(&pool, &want, NULL) == E_POINTER, "NULL は E_POINTER");
    __CPROVER_assert(sections == 0, "錠を放して返る");
}

/* 範囲: quartz.c の IMediaSample の SetTime・GetTime (CBMC)。任意の印と時刻と、始まり・終わりの有無。 */
/* cbmc::proof unwind(1) */
void quartz_sample_times(void) {
    static SAMPLE sample;
    TIME start = nondet_time(), stop = nondet_time(), from = 5, to = 6;
    BOOL started = nondet_bool(), stopped = nondet_bool();
    DWORD flags = nondet_dword();
    HRESULT hr;
    __CPROVER_assume(start < 0x7FFFFFFFFFFFFFFFll);
    sample.props.flags = flags;
    __CPROVER_assert(sample_set_time(&sample, started ? &start : NULL, stopped ? &stop : NULL) == S_OK, "必ず受ける");
    __CPROVER_assert((sample.props.flags & ~0x110u) == (flags & ~0x110u), "時刻の他の印を変えない");
    hr = sample_time(&sample, &from, &to);
    if (!started) {
        __CPROVER_assert(hr == VFW_E_SAMPLE_TIME_NOT_SET && from == 5 && to == 6, "始まりが無ければ時刻が無い");
    } else {
        __CPROVER_assert(from == start && hr == (stopped ? S_OK : VFW_S_NO_STOP_TIME) && to == (stopped ? stop : start + 1), "書いた時刻。終わりが無ければ始まりの次");
    }
}

/* 範囲: quartz.c の IMediaSample の SetActualDataLength (CBMC)。任意の塊の大きさと長さ。 */
/* cbmc::proof unwind(1) */
void quartz_sample_length(void) {
    static SAMPLE sample;
    LONG room = nondet_long(), before = nondet_long(), length = nondet_long();
    HRESULT hr;
    __CPROVER_assume(room >= 0);
    sample.props.room = room;
    sample.props.actual = before;
    hr = sample_set_length(&sample, length);
    __CPROVER_assert(hr == (length >= 0 && length <= room ? S_OK : VFW_E_BUFFER_OVERFLOW), "塊に収まる長さだけを受ける");
    __CPROVER_assert(sample_length(&sample) == (hr == S_OK ? length : before) && sample_size(&sample) == room, "断ったら変えない");
}

/* 範囲: quartz.c の CreateObject の標本の入れ物 (CBMC)。IID の全ての 16 バイトと、メモリの足りるか足りないか。 */
/* cbmc::proof unwind(4) */
void quartz_create_pool(void) {
    GUID iid = any_guid();
    BOOL known = same(&iid, &IID_IUnknown) || same(&iid, &IID_IMemAllocator);
    void *made = (void *)3;
    HRESULT hr;
    heap_empty = nondet_bool();
    hr = CreateObject(1, &iid, &made);
    __CPROVER_assert(hr == (heap_empty ? E_OUTOFMEMORY : known ? S_OK : E_NOINTERFACE), "答える IID は IUnknown と IMemAllocator だけ");
    if (hr == S_OK) {
        __CPROVER_assert(((POOL *)made)->refs == 1 && ((POOL *)made)->table == POOL_TABLE && freed == 0, "渡したポインタの参照だけが残る");
    } else {
        __CPROVER_assert(made == NULL && freed == (heap_empty ? 0 : 1), "断ったら NULL で、作った入れ物を残さない");
    }
    __CPROVER_assert(heap_empty || last_error == 0, "最後のエラーは 0");
}

/* 範囲: quartz.c の CreateObject のフィルタグラフ (CBMC)。IID の全ての 16 バイトと、メモリの足りるか足りないか。測っていない IID は互換層が止める。 */
/* cbmc::proof unwind(14) */
void quartz_create_graph(void) {
    GUID iid = any_guid();
    void *made = (void *)3;
    HRESULT hr;
    heap_empty = nondet_bool();
    hr = CreateObject(0, &iid, &made);
    /* 測っていない IID は互換層が止めるので、ここへは来ない。 */
    if (hr == S_OK) {
        GRAPH *graph = GRAPH_OF(made);
        FACE_KIND face = face_of(&iid);
        __CPROVER_assert(face != FACES && made == &graph->face[face] && graph->refs == 1 && graph->state == STOPPED, "頼まれた面を指し、参照は一つで、止まっている");
        __CPROVER_assert(graph->filters == NULL && graph->notices == NULL && music_graphs == 0, "フィルタも知らせも音楽も無い");
    } else {
        __CPROVER_assert(made == NULL && hr == (heap_empty && face_of(&iid) != FACES ? E_OUTOFMEMORY : E_NOINTERFACE), "断ったら NULL");
    }
    __CPROVER_assert(last_error == 0, "最後のエラーは 0");
}

/* 範囲: quartz.c の IMediaEventSink::Notify (CBMC)。任意の知らせと引数・描き手の数・窓の有無、並んだ知らせの無いグラフ。並行に動く他のスレッドを除く。 */
/* cbmc::proof unwind(2) */
void quartz_notify(void) {
    static GRAPH graph;
    LONG code = nondet_long(), first = nondet_long(), second = nondet_long();
    DWORD renderers = nondet_dword(), done = nondet_dword();
    HRESULT hr;
    BOOL last;
    __CPROVER_assume(done < renderers);
    graph.face[FACE_SINK].graph = &graph;
    graph.renderers = renderers;
    graph.done = done;
    graph.window = nondet_bool() ? (HWND)0xFFF0u : NULL;
    last = code == EC_COMPLETE && done + 1 == renderers;
    hr = sink_notify(&graph.face[FACE_SINK], code, first, second);
    /* 測っていない知らせとフィルタの NULL は互換層が止めるので、ここへは来ない。 */
    __CPROVER_assert(hr == S_OK && (code == EC_COMPLETE || (code == EC_WINDOW_DESTROYED && first != 0)), "受ける知らせは二つ");
    __CPROVER_assert((graph.notices != NULL) == last && graph.completed == last, "並ぶのは最後の描き手の EC_COMPLETE だけ");
    __CPROVER_assert(posted == (last && graph.window != NULL ? 1 : 0), "窓へ伝えるのも並んだときだけ");
    if (last) { __CPROVER_assert(graph.notices->code == EC_COMPLETE && graph.notices->first == S_OK && graph.notices->second == 0, "描き手を書かない"); }
    __CPROVER_assert(sections == 0, "錠を放して返る");
}
