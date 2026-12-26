//! Half-open time intervals `[start, end)` in epoch milliseconds.

pub type Interval = (i64, i64);

/// Sorted, overlapping and touching intervals joined; empty ones dropped.
pub fn merge_intervals(list: &[Interval]) -> Vec<Interval> {
    let mut sorted: Vec<Interval> = list.iter().copied().filter(|(s, e)| e > s).collect();
    sorted.sort_unstable();
    let mut out: Vec<Interval> = Vec::with_capacity(sorted.len());
    for (s, e) in sorted {
        match out.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

/// The parts of the intervals that lie in `[from, to)`.
pub fn clip_intervals(list: &[Interval], from: i64, to: i64) -> Vec<Interval> {
    list.iter().map(|&(s, e)| (s.max(from), e.min(to))).filter(|(s, e)| e > s).collect()
}

pub fn total_ms(list: &[Interval]) -> i64 {
    list.iter().map(|(s, e)| e - s).sum()
}

/// The gaps between consecutive merged blocks.
pub fn gaps_between(blocks: &[Interval]) -> Vec<Interval> {
    blocks.windows(2).map(|pair| (pair[0].1, pair[1].0)).collect()
}

/// Whole seconds of a duration, half a second up: `Math.round(ms / 1000)`.
pub fn round_sec(ms: i64) -> i32 {
    let sec = ms.saturating_add(500).div_euclid(1000);
    i32::try_from(sec).unwrap_or(if sec < 0 { i32::MIN } else { i32::MAX })
}
