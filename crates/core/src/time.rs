//! 时间：只做一件事 —— 把「现在」写成 `2026-11-27T06:24:46Z`。
//!
//! 不引时间库：需要的只是 UTC 秒级 ISO8601，算法（Howard Hinnant 的
//! civil_from_days）二十行，比多一条依赖便宜。
//!
//! **时钟只有一个出口**：[`now_iso8601`]。发布与生成各自调它一次，把结果当参数
//! 往下传 —— 同一次事务里两处取时间必然对不齐，那正是最难复现的一类不一致。

use std::time::{SystemTime, UNIX_EPOCH};

/// 现在（UTC，秒级，`YYYY-MM-DDTHH:MM:SSZ`）。
pub fn now_iso8601() -> String {
    iso_from_unix(now_unix())
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Unix 秒 → ISO8601（UTC）。
pub fn iso_from_unix(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// 天序号（1970-01-01 为 0）→ 公历年月日。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_instants() {
        assert_eq!(iso_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_from_unix(1_709_000_000), "2024-02-27T02:13:20Z");
        // 2026-11-27T06:24:46Z
        assert_eq!(iso_from_unix(1795760686), "2026-11-27T06:24:46Z");
    }

    #[test]
    fn now_is_well_formed() {
        let s = now_iso8601();
        assert_eq!(s.len(), 20, "实测 {s}");
        assert!(s.ends_with('Z'));
        assert_eq!(&s[4..5], "-");
        assert_eq!(&s[10..11], "T");
    }
}
