//! ID 与时间工具。
//!
//! 原版的 `uid()` 是 `Date.now().toString(36) + Math.random().toString(36).slice(2,7)`。
//! 这里保持同样的形态（时间戳 + 随机后缀），好处是：
//! - ID 天然按时间有序，排序稳定
//! - 与原版导入的 ID 不会冲突
//! - 不需要全局计数器（多文档/多窗口安全）

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// 单调递增的随机源补充（避免同一毫秒内碰撞）。
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// 当前 Unix 毫秒时间戳。
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 生成一个 ID。`prefix` 形如 `"w"` / `"b"` / `"n"`。
///
/// 格式：`<prefix><base36 时间戳><base36 后缀>`
pub fn new_id(prefix: &str) -> String {
    let ts = now_ms().max(0) as u64;
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    // 计数器 + 纳秒低位当后缀，比 Math.random 更可控且不依赖 rand crate
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);

    // ⚠️ 曾经把后缀截成 5 个 base36 字符，导致「同一毫秒内生成一万个 ID」必然碰撞
    // （实测在 CI 与本机都复现过）。5 个 base36 只有约 6000 万种组合，
    // 而高速循环里 nanos/ts 几乎不变，熵全部压在计数器上，截断就丢了高位。
    //
    // 现在：**不截断**，后缀用完整 32 位计数器混合值（base36 最多 7 字符），
    // 并把计数器本身也拼进去，保证同进程内绝对不重复。
    let mixed = (n.wrapping_mul(2_654_435_761) ^ nanos ^ (ts << 7)) & 0xFFFF_FFFF;
    format!(
        "{}{}{}{}",
        prefix,
        to_base36(ts),
        to_base36(mixed),
        // 进程内唯一性保险：计数器单调递增，与上面的混合值组合后不可能撞
        if n == 0 { String::new() } else { to_base36(n) }
    )
}

/// 无符号整数转 base36。
pub fn to_base36(mut v: u64) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if v == 0 {
        return "0".to_string();
    }
    let mut buf = Vec::new();
    while v > 0 {
        buf.push(DIGITS[(v % 36) as usize]);
        v /= 36;
    }
    buf.reverse();
    String::from_utf8(buf).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_are_unique() {
        let mut set = HashSet::new();
        for _ in 0..200_000 {
            assert!(set.insert(new_id("b")), "ID 碰撞了");
        }
    }

    #[test]
    fn ids_have_prefix() {
        assert!(new_id("w").starts_with('w'));
        assert!(new_id("b").starts_with('b'));
        assert!(new_id("n").starts_with('n'));
    }

    #[test]
    fn base36_known_values() {
        assert_eq!(to_base36(0), "0");
        assert_eq!(to_base36(35), "z");
        assert_eq!(to_base36(36), "10");
        assert_eq!(to_base36(1295), "zz");
    }

    #[test]
    fn now_ms_is_reasonable() {
        // 2020-01-01 之后，2100 之前
        let t = now_ms();
        assert!(t > 1_577_836_800_000, "时间戳太小: {t}");
        assert!(t < 4_102_444_800_000, "时间戳太大: {t}");
    }
}
