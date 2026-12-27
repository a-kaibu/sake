//! 答えの並びと入力の並びの重なり方。

use sake_mem::guest::{self, Va};

/// 答えの並びと入力の並びの、始まりと要素の間隔。
#[derive(Clone, Copy, Debug)]
pub struct Arrays {
    /// 答えの始まり。
    pub out: Va,
    /// 答えの要素の間隔。
    pub out_step: u32,
    /// 入力の始まり。
    pub input: Va,
    /// 入力の要素の間隔。
    pub in_step: u32,
}

/// 答えの並びと入力の並びを、実機と同じ答えになる重なり方で置いているか。
///
/// 答えの要素は `O` 語、入力の要素は `I` 語。
///
/// # 契約
/// - 後: 答えの要素どうしが重ならず、二つの並びが離れているか、同じ幅で始まりも同じか、同じ幅の構造体の別の場所に在れば真。真なら、始まりが同じ場合を除いてどの答えの要素もどの入力の要素とも重ならない @kani(d3dx_elements_within) @kani(d3dx_nested_layouts) @kani(d3dx_outputs_apart) @kani(d3dx_separate_elements) @kani(d3dx_separate_layouts)
#[must_use]
pub fn laid_apart<const I: usize, const O: usize>(Arrays { out, out_step, input, in_step }: Arrays, count: u32) -> bool {
    let (out_len, in_len) = (guest::len64(size_of::<[u32; O]>()), guest::len64(size_of::<[u32; I]>()));
    let more = u64::from(count.saturating_sub(1));
    if more != 0 && u64::from(out_step) < out_len {
        return false;
    }
    let (out_at, in_at) = (u64::from(out.get()), u64::from(input.get()));
    let end = |start: u64, step: u32, len: u64| start.saturating_add(more.saturating_mul(u64::from(step))).saturating_add(len);
    if count == 0 || end(out_at, out_step, out_len) <= in_at || end(in_at, in_step, in_len) <= out_at {
        return true;
    }
    if out_step != in_step {
        return false;
    }
    // 幅の中での、答えの始まりから見た入力の始まり。入力が前に在れば、余りを幅から折り返す。
    let Some(rest) = input.get().abs_diff(out.get()).checked_rem(out_step) else { return out == input };
    let offset = u64::from(if input.get() >= out.get() || rest == 0 { rest } else { out_step.saturating_sub(rest) });
    out == input || (out_len <= offset && offset.saturating_add(in_len) <= u64::from(out_step))
}

#[cfg(test)]
mod tests;
