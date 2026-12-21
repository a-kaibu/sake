#!/usr/bin/env bash
# Kani の検証は同じ runner 内で並列にしない (並べて動かすとメモリが足りなくなる)。
#
# 各 crate の proofs.rs の #[kani::proof] を全て数え、どれも成功したことを確かめる。
# 一つも動かなければ失敗する。成功した証明には、docs/proofs.tsv の検証条件と範囲を付けて出す。
# 範囲の書かれていない証明は、成功しても合格にしない。
set -euo pipefail

cd "$(dirname "$0")/../.."

shopt -s globstar nullglob
checks=()
for file in crates/*/src/**/proofs.rs; do
    package=${file#crates/}
    package=${package%%/*}
    # 証明の属性の後の最初の `fn 名前()` (間に他の属性がいくつ続いてもよい)。
    mapfile -t harnesses < <(awk '/^#\[kani::proof\]/ { want = 1; next } want && /^fn [a-z0-9_]*\(\)/ { name = $2; sub(/\(.*/, "", name); print name; want = 0 }' "$file")
    if [ "${#harnesses[@]}" -eq 0 ] || [ "$(grep -c '^#\[kani::proof\]' "$file")" -ne "${#harnesses[@]}" ]; then
        echo "$file: #[kani::proof] の数と、見つけた証明の数が合わない" >&2
        exit 1
    fi
    for harness in "${harnesses[@]}"; do
        checks+=("$package:$harness")
    done
done
# ゲストの C (guest/crt/proofs/*.c) の証明: `/* cbmc::proof */` の次の行の `void 名前(void) {`。Kani に同梱の
# cbmc が、ビルドする DLL と同じ C の本体を確かめる。
declare -A c_files=()
for file in guest/crt/proofs/*.c; do
    mapfile -t harnesses < <(grep -A1 '^/\* cbmc::proof \*/$' "$file" | sed -n 's/^void \([a-z0-9_]*\)(void) {$/\1/p')
    if [ "${#harnesses[@]}" -eq 0 ] || [ "$(grep -c '^/\* cbmc::proof \*/$' "$file")" -ne "${#harnesses[@]}" ]; then
        echo "$file: cbmc::proof の数と、見つけた証明の数が合わない" >&2
        exit 1
    fi
    for harness in "${harnesses[@]}"; do
        checks+=("guest-crt:$harness")
        c_files[$harness]=$file
    done
done
if [ "${#checks[@]}" -eq 0 ]; then
    echo "証明が一つも見つからない" >&2
    exit 1
fi

shard=
if [ "$#" -ne 0 ]; then
    if [ "$#" -eq 1 ] && [ "$1" = --list ]; then
        printf '%s\n' "${checks[@]}"
        exit 0
    fi
    if [ "$#" -ne 2 ] || [ "$1" != --shard ] || [[ ! "$2" =~ ^[01]$ ]]; then
        echo "usage: kani.sh [--list | --shard 0|1]" >&2
        exit 2
    fi
    shard=$2
    selected="$(python3 -I scripts/ci/kani_shards.py select "$shard")"
    test -n "$selected"
    mapfile -t checks <<< "$selected"
fi
passed=()

# ゲストの C の証明 `$1` を、docs/proofs.tsv の展開の上限まで展開しきったと確かめて動かす (32 ビットの x86)。
run_cbmc() {
    local cbmc unwind
    cbmc="$(ls "${KANI_HOME:-$HOME/.kani}"/kani-*/bin/cbmc 2>/dev/null | head -n 1)"
    if [ -z "$cbmc" ]; then
        echo "Kani に同梱の cbmc が無い (cargo kani setup)"
        return 1
    fi
    unwind="$(awk -F'\t' -v name="$1" '$1 == name { print $2 }' docs/proofs.tsv)"
    if [ -z "$unwind" ]; then
        echo "docs/proofs.tsv に展開の上限が無い"
        return 1
    fi
    timeout "$limit" "$cbmc" "${c_files[$1]}" --i386-linux --function "$1" --unwind "$unwind" --unwinding-assertions \
        --bounds-check --pointer-check --signed-overflow-check --pointer-overflow-check --div-by-zero-check
}

# 一つの証明の時間の上限 (秒)。超えた証明は失敗にし、どれが遅いかを出す。全ての証明が
# CI の各証明ジョブの時間 (ci.yml の kani_shards の timeout-minutes) に収まるように保つ。
limit=300
# Run known small cohorts serially inside one Kani compile. An incomplete
# shard still uses the original per-harness path; never claim a missing result.
declare -A batch_for=() batch_members=() batch_done=()
register_batch() {
    local batch="$1" exact key
    shift
    for exact in "$@"; do
        key="sake:${exact##*::}"
        if ! printf '%s\n' "${checks[@]}" | grep -Fxq "$key"; then
            return 0
        fi
    done
    for exact in "$@"; do
        key="sake:${exact##*::}"
        if [[ -n "${batch_for[$key]:-}" ]]; then
            echo "duplicate Kani batch member: $key" >&2
            return 1
        fi
        batch_for[$key]="$batch"
    done
    batch_members[$batch]="$*"
}

register_batch clock \
    win::winmm::proofs::tick_clock_scale_is_exact \
    win::winmm::proofs::tick_clock_rounding_error_is_bounded \
    win::winmm::proofs::tick_clock_grid_boundaries
register_batch ui-0 \
    win::gdi32::proofs::gdi_rop3_bit \
    win::gdi32::proofs::gdi_rect_membership \
    win::ole32::proofs::ole_release_count \
    win::user32::proofs::user_client_coordinates \
    win::user32::proofs::user_rect_byte_order \
    win::user32::proofs::user_monitor_overlap \
    win::user32::proofs::user_us_letters_and_space \
    win::dsound::proofs::dsound_playback_cursor
register_batch ui-1 \
    win::gdi32::proofs::gdi_rop2_bit \
    win::gdi32::proofs::gdi_restore_index \
    win::gdi32::proofs::gdi_mono_stride \
    win::gdi32::proofs::gdi_text_length \
    win::user32::proofs::user_rect_geometry \
    win::user32::proofs::user_window_edges \
    win::user32::proofs::user_rect_displacements \
    win::user32::proofs::user_client_edges \
    win::user32::proofs::user_message_filter


register_batch misc-0 \
    win::ddraw::proofs::ddraw_fast_key \
    win::kernel32::clock::proofs::performance_count_tracks_the_clock \
    win::kernel32::clock::proofs::performance_frequency_is_one_second_of_ticks \
    win::winmm::proofs::tick_words_round_trip \
    win::winmm::proofs::tick_clock_phase_is_monotonic \
    win::winmm::proofs::tick_clock_euclidean_order

register_batch class-kernel-1 \
    win::kernel32::library::proofs::address_module_reply_is_bounded_to_no_refcount \
    win::kernel32::slots::proofs::tls_expansion_cells \
    win::kernel32::sync::proofs::section_wait_and_wake \
    win::kernel32::sync::proofs::section_init_and_delete \
    win::user32::class::proofs::user_ansi_class_ex_words \
    win::user32::class::proofs::user_ordinary_wide_class_layout \
    win::user32::class::proofs::user_ansi_class_gate \
    win::user32::class::proofs::user_wide_class_descriptor_words \
    win::user32::resource::proofs::user_load_string_w_count

register_batch io-clock-1 \
    win::crt::proofs::crt_setmbcp_unsupported_matches_the_pair \
    win::division::proofs::division_brackets_the_quotient \
    win::dsound::proofs::dsound_notification_distance \
    win::kernel32::clock::proofs::performance_count_is_monotonic_and_never_zero

register_batch ui-fixed-0 \
    win::user32::proofs::user_control_extra_bytes \
    win::user32::proofs::user_letter_units \
    win::user32::proofs::user_move_window_case \
    win::user32::proofs::user_nc_destroy_target \
    win::user32::proofs::user_shown_move_case \
    win::user32::proofs::user_timer_reply

register_batch ui-fixed-1 \
    win::user32::proofs::user_style_change_asks \
    win::user32::proofs::user_accept_files_style \
    win::user32::proofs::user_screen_window \
    win::user32::proofs::user_cursor_shown_after \
    win::user32::proofs::user_changing_sizes \
    win::user32::proofs::user_window_proc_target

register_batch ui-window-0 \
    win::user32::proofs::user_popup_default_placement \
    win::user32::proofs::user_popup_frame \
    win::user32::proofs::user_overlapped_style

register_batch ui-window-1 \
    win::user32::proofs::user_measured_system_menu_style \
    win::user32::proofs::user_system_menu_items \
    win::user32::proofs::user_insert_menu_item_shape \
    win::user32::proofs::user_char_prev_offset \
    win::user32::proofs::user_frame_request

register_batch ui-wide-1 \
    win::user32::paint::proofs::user_kept_dc_kind \
    win::user32::paint::proofs::user_drawn_window \
    win::user32::encoding::proofs::user_encoding_words \
    win::user32::place::proofs::user_hidden_place_case \
    win::user32::place::proofs::user_kept_style \
    win::user32::input::api::proofs::user_show_activates \
    win::user32::wintext::proofs::user_title_count \
    win::user32::wintext::proofs::user_text_messages

register_batch gdi-device-0 \
    win::gdi32::proofs::gdi_deleted_font_object \
    win::gdi32::proofs::gdi_map_mode_step \
    win::gdi32::proofs::gdi_dib_section_rest \
    win::gdi32::text::system::proofs::gdi_system_ppem \
    win::gdi32::text::system::proofs::gdi_system_scaled \
    win::gdi32::text::system::proofs::gdi_system_pitch_and_family

register_batch gdi-device-1 \
    win::gdi32::display::proofs::gdi_display_transitions \
    win::gdi32::proofs::gdi_dib_usage \
    win::gdi32::proofs::gdi_halftone_flags \
    win::gdi32::text::fontfile::proofs::gdi_font_file_flags

register_batch kernel-lookup-1 \
    win::kernel32::dynamic::proofs::proc_lookup_decision \
    win::kernel32::dynamic::proofs::module_lookup_decisions \
    win::kernel32::event::proofs::event_mark_counts \
    win::kernel32::find::proofs::find_dot_entries \
    win::kernel32::fls::proofs::fls_index_rules \
    win::kernel32::folders::proofs::directory_name_answer

run_batch() (
    local receipt name
    receipt=$(mktemp) || return 1
    trap 'rm -f -- "$receipt"' EXIT
    local -a names=() filters=()
    read -r -a names <<< "${batch_members[$1]}"
    for name in "${names[@]}"; do
        filters+=(--harness "$name")
    done
    # Keep the outer wall cap and each original per-harness cap.
    timeout "$limit" cargo kani -p sake -Z stubbing -Z unstable-options --jobs 1 \
        --harness-timeout "$limit" --exact --export-json "$receipt" "${filters[@]}" || return "$?"
    python3 -I scripts/ci/kani_batch_receipt.py "$receipt" "${names[@]}"
)

for check in "${checks[@]}"; do
    package=${check%%:*}
    harness=${check#*:}
    started=$SECONDS
    status=0
    batch="${batch_for[$check]:-}"
    if [[ -n "$batch" ]]; then
        if [[ -z "${batch_done[$batch]:-}" ]]; then
            if ! out="$(run_batch "$batch" 2>&1)"; then
                echo "FAILED    grouped proofs: $batch" >&2
                printf '%s\n' "$out" | tail -60 >&2
                exit 1
            fi
            batch_done[$batch]=1
            echo "$batch batch ($((SECONDS - started)) 秒)"
        fi
        bounds="$(awk -F'\t' -v name="$harness" '$1 == name { print "展開の上限 " $2 "、範囲: " $3 }' docs/proofs.tsv)"
        if [ -z "$bounds" ]; then
            echo "FAILED    $harness: docs/proofs.tsv に検証条件と範囲が無い" >&2
            exit 1
        fi
        echo "ok        $harness ($batch batch、$bounds)"
        passed+=("$check")
        continue
    fi
    if [ "$package" = guest-crt ]; then
        out="$(run_cbmc "$harness" 2>&1)" || status=$?
    else
        out="$(timeout "$limit" cargo kani -p "$package" -Z stubbing --harness "$harness" 2>&1)" || status=$?
    fi
    if [ "$status" -eq 124 ]; then
        echo "FAILED    $harness: ${limit} 秒で終わらない (証明を分けるか、範囲を狭めて docs/proofs.tsv に書く)" >&2
        exit 1
    fi
    if [ "$status" -eq 0 ] && { { grep -q '^VERIFICATION:- SUCCESSFUL' <<< "$out" && grep -q '1 successfully verified harnesses, 0 failures' <<< "$out"; } || { [ "$package" = guest-crt ] && grep -q '^VERIFICATION SUCCESSFUL$' <<< "$out"; }; }; then
        bounds="$(awk -F'\t' -v name="$harness" '$1 == name { print "展開の上限 " $2 "、範囲: " $3 }' docs/proofs.tsv)"
        if [ -z "$bounds" ]; then
            echo "FAILED    $harness: docs/proofs.tsv に検証条件と範囲が無い" >&2
            exit 1
        fi
        echo "ok        $harness ($((SECONDS - started)) 秒、$bounds)"
        passed+=("$check")
    else
        echo "FAILED    $harness" >&2
        echo "$out" | tail -60 >&2
        exit 1
    fi
done
if [ -n "$shard" ]; then
    printf '%s\n' "${passed[@]}" | python3 -I scripts/ci/kani_shards.py write "$shard"
fi
echo "${#checks[@]} 個の証明が成功した"
