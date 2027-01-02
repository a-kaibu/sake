//! 符号の長さと符号 (zlib の build_tree・gen_bitlen・gen_codes)。同じ数の記号の順も zlib と同じにする。

/// 木を作る途中の節。
struct Nodes {
    count: Vec<u64>,
    depth: Vec<u32>,
    parent: Vec<usize>,
    /// 1 から数える二分ヒープ。
    heap: Vec<usize>,
}

impl Nodes {
    fn at(&self, slot: usize) -> Option<usize> {
        self.heap.get(slot).copied()
    }

    /// 順を決める数 (記号の数、次に深さ)。
    fn weight(&self, node: usize) -> Option<(u64, u32)> {
        Some((*self.count.get(node)?, *self.depth.get(node)?))
    }

    fn lighter(&self, a: usize, b: usize) -> Option<bool> {
        Some(self.weight(a)? <= self.weight(b)?)
    }

    /// 位置 `slot` の節を下へ沈める。
    fn sink(&mut self, mut slot: usize) -> Option<()> {
        let node = self.at(slot)?;
        let last = self.heap.len().saturating_sub(1);
        let mut child = slot.saturating_mul(2);
        while child <= last {
            if child < last && self.lighter(self.at(child.saturating_add(1))?, self.at(child)?)? {
                child = child.saturating_add(1);
            }
            if self.lighter(node, self.at(child)?)? {
                break;
            }
            let moved = self.at(child)?;
            *self.heap.get_mut(slot)? = moved;
            slot = child;
            child = child.saturating_mul(2);
        }
        *self.heap.get_mut(slot)? = node;
        Some(())
    }

    fn pop(&mut self) -> Option<usize> {
        let top = self.at(1)?;
        let last = self.heap.pop()?;
        if self.heap.len() > 1 {
            *self.heap.get_mut(1)? = last;
            self.sink(1)?;
        }
        Some(top)
    }
}

/// 木を作り、取り出した順の節 (根を除く) と、節の親を返す。
fn merged(counts: &[u32], leaves: &[usize]) -> Option<(Vec<usize>, Vec<usize>)> {
    let total = counts.len().saturating_mul(2);
    let mut nodes = Nodes { count: vec![0; total], depth: vec![0; total], parent: vec![0; total], heap: vec![0] };
    for &leaf in leaves {
        // 足した記号は数 0 でも 1 と数える。
        *nodes.count.get_mut(leaf)? = u64::from(*counts.get(leaf)?).max(1);
        nodes.heap.push(leaf);
    }
    for slot in (1..=leaves.len() >> 1).rev() {
        nodes.sink(slot)?;
    }
    let mut order = Vec::new();
    let mut next = counts.len();
    while nodes.heap.len() > 2 {
        let first = nodes.pop()?;
        let second = nodes.at(1)?;
        order.extend([first, second]);
        let ((count_a, depth_a), (count_b, depth_b)) = (nodes.weight(first)?, nodes.weight(second)?);
        for child in [first, second] {
            *nodes.parent.get_mut(child)? = next;
        }
        *nodes.count.get_mut(next)? = count_a.saturating_add(count_b);
        *nodes.depth.get_mut(next)? = depth_a.max(depth_b).saturating_add(1);
        *nodes.heap.get_mut(1)? = next;
        nodes.sink(1)?;
        next = next.saturating_add(1);
    }
    Some((order, nodes.parent))
}

/// `limit` を超えた長さを詰め直す。`order` は取り出した順の葉。
fn limited(lengths: &mut [u8], order: &[usize], mut per_length: Vec<u32>, mut overflow: u32) -> Option<()> {
    let limit = per_length.len().saturating_sub(1);
    while overflow > 0 {
        let mut bits = limit.saturating_sub(1);
        while per_length.get(bits) == Some(&0) {
            bits = bits.saturating_sub(1);
        }
        for (at, change) in [(bits, -1_i32), (bits.saturating_add(1), 2), (limit, -1)] {
            let count = per_length.get_mut(at)?;
            *count = count.wrapping_add_signed(change);
        }
        overflow = overflow.saturating_sub(2);
    }
    let size = lengths.len();
    let mut leaves = order.iter().filter(|&&node| node < size);
    for (bits, &count) in per_length.iter().enumerate().rev() {
        for _ in 0..count {
            *lengths.get_mut(*leaves.next()?)? = u8::try_from(bits).ok()?;
        }
    }
    Some(())
}

/// 数 `counts` の記号の、長さ `limit` までの符号の長さ。使う記号が二つ未満なら、小さい記号を足して二つにする。
pub(super) fn lengths(counts: &[u32], limit: u32) -> Option<Vec<u8>> {
    let mut leaves = Vec::new();
    for (code, &count) in counts.iter().enumerate() {
        if count != 0 {
            leaves.push(code);
        }
    }
    while leaves.len() < 2 {
        let highest = leaves.last().copied();
        // 使う記号が小さければ次の番号を、そうでなければ 0 を足す。
        leaves.push(match highest {
            Some(code) if code < 2 => code.saturating_add(1),
            Some(_) | None => 0,
        });
    }
    let (order, parent) = merged(counts, &leaves)?;
    let total = counts.len().saturating_mul(2);
    let mut depth = vec![0_u32; total];
    let mut lengths = vec![0; counts.len()];
    let mut per_length = vec![0_u32; sake_num::host_len(limit).saturating_add(1)];
    let mut overflow = 0_u32;
    // 根に近い節 (後に取り出したもの) から深さを決める。
    for &node in order.iter().rev() {
        let mut bits = depth.get(*parent.get(node)?)?.saturating_add(1);
        if bits > limit {
            (bits, overflow) = (limit, overflow.saturating_add(1));
        }
        *depth.get_mut(node)? = bits;
        if let Some(length) = lengths.get_mut(node) {
            *length = u8::try_from(bits).ok()?;
            let count = per_length.get_mut(sake_num::host_len(bits))?;
            *count = count.saturating_add(1);
        }
    }
    if overflow > 0 {
        limited(&mut lengths, &order, per_length, overflow)?;
    }
    Some(lengths)
}

/// 長さから決まる正準の符号 (下の桁から書く向き) と長さ。
pub(super) fn codes(lengths: &[u8]) -> Vec<(u32, u32)> {
    let mut per_length = [0_u32; 16];
    for &length in lengths {
        if let Some(count) = per_length.get_mut(usize::from(length)) {
            *count = count.saturating_add(u32::from(length != 0));
        }
    }
    let mut next = [0_u32; 16];
    let mut code = 0_u32;
    for (slot, &before) in next.iter_mut().skip(1).zip(&per_length) {
        code = code.saturating_add(before) << 1;
        *slot = code;
    }
    lengths.iter().map(|&length| {
        let Some(free) = next.get_mut(usize::from(length)).filter(|_| length != 0) else { return (0, 0) };
        let value = *free;
        *free = free.saturating_add(1);
        (value.reverse_bits() >> 32_u32.saturating_sub(u32::from(length)), u32::from(length))
    }).collect()
}
