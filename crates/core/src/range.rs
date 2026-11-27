//! 适用范围：**唯一**的兼容性真值，支持并集写法。
//!
//! ```text
//! >=0.0.19 <0.1.0
//! >=0.0.20 <0.0.21 || >=0.0.22 <0.1.0
//! <0.0.18
//! ```
//!
//! # 语法
//!
//! ```text
//! range    = interval ( "||" interval )*
//! interval = bound { bound }        # 至少一个界
//! bound    = ">=" version | "<" version
//! ```
//!
//! 下界闭、上界开。同一个区间里两个下界或两个上界都算写错 —— 那多半是想写并集。
//!
//! # 谁在用它
//!
//! - 客户端判断"我能不能消费这一版"（唯一判据，不看结构签名、不看旧字段）；
//! - 发布箱把"最低可行版本"推导成一条范围；
//! - 人工修正范围时，界面实时回显"某个版本能不能用"。

use std::fmt;

use crate::error::{Error, Result};
use crate::version::Version;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Interval {
    lo: Option<Version>,
    hi: Option<Version>,
}

impl Interval {
    fn contains(&self, v: Version) -> bool {
        let above_floor = match self.lo {
            Some(lo) => v >= lo,
            None => true,
        };
        let below_ceiling = match self.hi {
            Some(hi) => v < hi,
            None => true,
        };
        above_floor && below_ceiling
    }

    fn render(&self) -> String {
        let mut parts = Vec::new();
        if let Some(lo) = self.lo {
            parts.push(format!(">={lo}"));
        }
        if let Some(hi) = self.hi {
            parts.push(format!("<{hi}"));
        }
        parts.join(" ")
    }
}

/// 一条适用范围（一个或多个区间的并集）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionRange {
    raw: String,
    intervals: Vec<Interval>,
}

impl VersionRange {
    pub fn parse(text: &str) -> Result<Self> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(Error::invalid("适用范围是空的"));
        }
        let mut intervals = Vec::new();
        for (i, part) in trimmed.split("||").enumerate() {
            let part = part.trim();
            if part.is_empty() {
                return Err(Error::invalid(format!(
                    "适用范围第 {} 段是空的（`{text}`）",
                    i + 1
                )));
            }
            intervals.push(parse_interval(part, text)?);
        }
        // 存**规范化**后的写法：空格、顺序都统一，写盘与比较只有一种形状
        let normalized = intervals
            .iter()
            .map(Interval::render)
            .collect::<Vec<_>>()
            .join(" || ");
        debug_assert!(!normalized.is_empty(), "解析成功的范围不可能渲染成空串");
        Ok(Self {
            raw: normalized,
            intervals,
        })
    }

    /// 从「最低可行版本」推导一条范围：`>=min <下一条版本线`。
    ///
    /// 这是**机器推导**那一步；人工修正走 [`VersionRange::parse`]，最终只有
    /// `clientVersionRange` 一个真值。
    pub fn derive_from_min(min: &str) -> Result<Self> {
        let v = crate::version::Version::parse(min)?;
        Self::parse(&format!(">={v} <{}", v.next_line()))
    }

    pub fn contains(&self, version: &str) -> bool {
        match Version::parse(version) {
            Ok(v) => self.contains_version(v),
            Err(_) => false,
        }
    }

    pub fn contains_version(&self, v: Version) -> bool {
        self.intervals.iter().any(|i| i.contains(v))
    }

    /// 区间数（界面显示"两段范围"用）。
    pub fn interval_count(&self) -> usize {
        self.intervals.len()
    }

    /// 所有区间下界里最小的那个；任一段没有下界就是 `None`。
    ///
    /// 发布时用它写旧读者视图 `minClientVersion`：老客户端只认"最低版本"这一个数，
    /// 那它至少不能比真实范围更宽松 —— 取最小下界，宁可多给，交给新客户端用范围复核。
    pub fn lowest_lower_bound(&self) -> Option<Version> {
        let mut lowest: Option<Version> = None;
        for i in &self.intervals {
            let lo = i.lo?;
            lowest = Some(match lowest {
                Some(cur) if cur <= lo => cur,
                _ => lo,
            });
        }
        lowest
    }

    pub fn as_str(&self) -> &str {
        &self.raw
    }
}

impl fmt::Display for VersionRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = self
            .intervals
            .iter()
            .map(Interval::render)
            .collect::<Vec<_>>()
            .join(" || ");
        write!(f, "{text}")
    }
}

fn parse_interval(part: &str, whole: &str) -> Result<Interval> {
    let mut lo: Option<Version> = None;
    let mut hi: Option<Version> = None;
    let mut seen_any = false;

    for token in part.split_whitespace() {
        seen_any = true;
        if let Some(rest) = token.strip_prefix(">=") {
            if lo.is_some() {
                return Err(Error::invalid(format!(
                    "`{whole}` 的一个区间里写了两个下界 —— 想写并集请用 `||`"
                )));
            }
            lo = Some(Version::parse(rest)?);
        } else if let Some(rest) = token.strip_prefix('<') {
            if hi.is_some() {
                return Err(Error::invalid(format!(
                    "`{whole}` 的一个区间里写了两个上界 —— 想写并集请用 `||`"
                )));
            }
            hi = Some(Version::parse(rest)?);
        } else {
            return Err(Error::invalid(format!(
                "`{whole}` 里有看不懂的边界 `{token}`（只认 `>=x` 与 `<y`）"
            )));
        }
    }

    if !seen_any {
        return Err(Error::invalid(format!("`{whole}` 里有一段没有边界")));
    }
    if let (Some(l), Some(h)) = (lo, hi) {
        if l >= h {
            return Err(Error::invalid(format!(
                "`{whole}` 的下界 `{l}` 不小于上界 `{h}` —— 这段永远是空的"
            )));
        }
    }
    Ok(Interval { lo, hi })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_single_interval() {
        let r = VersionRange::parse(">=0.0.19 <0.1.0").unwrap();
        assert_eq!(r.interval_count(), 1);
        assert_eq!(r.to_string(), ">=0.0.19 <0.1.0");
        assert!(r.contains("0.0.19"), "下界闭");
        assert!(r.contains("0.0.25"));
        assert!(!r.contains("0.1.0"), "上界开");
        assert!(!r.contains("0.0.18"));
    }

    #[test]
    fn parses_a_union_of_intervals() {
        let r = VersionRange::parse(">=0.0.20 <0.0.21 || >=0.0.22 <0.1.0").unwrap();
        assert_eq!(r.interval_count(), 2);
        assert!(r.contains("0.0.20"));
        assert!(!r.contains("0.0.21"), "第一段的上界开");
        assert!(!r.contains("0.0.21.5"), "落空的那一段");
        assert!(r.contains("0.0.22"));
        assert_eq!(
            r.to_string(),
            ">=0.0.20 <0.0.21 || >=0.0.22 <0.1.0",
            "规范化输出按书写顺序、单空格"
        );
    }

    #[test]
    fn one_sided_ranges_are_allowed() {
        let below = VersionRange::parse("<0.0.18").unwrap();
        assert!(below.contains("0.0.1"));
        assert!(!below.contains("0.0.18"));

        let above = VersionRange::parse(">=1.0.0").unwrap();
        assert!(above.contains("9.9.9"));
        assert!(!above.contains("0.9.9"));
    }

    #[test]
    fn lowests_lower_bound_is_the_narrowest_floor() {
        let r = VersionRange::parse(">=0.0.20 <0.0.21 || >=0.0.22 <0.1.0").unwrap();
        assert_eq!(r.lowest_lower_bound().unwrap().to_string(), "0.0.20");
    }

    #[test]
    fn rejects_dirty_ranges() {
        assert!(VersionRange::parse("").is_err());
        assert!(VersionRange::parse(">=0.0.19 <0.0.19").is_err(), "空区间");
        assert!(
            VersionRange::parse(">=0.0.19 <0.0.18").is_err(),
            "下界高于上界"
        );
        assert!(
            VersionRange::parse(">=0.0.19 >=0.0.20").is_err(),
            "同段两个下界"
        );
        assert!(VersionRange::parse("0.0.19").is_err(), "没写边界");
        assert!(VersionRange::parse(">=0.0.19 || ").is_err(), "空的一段");
        assert_eq!(
            VersionRange::parse(">=0.0.19").unwrap().to_string(),
            ">=0.0.19",
            "只有下界是合法的"
        );
    }

    #[test]
    fn derives_from_a_minimum() {
        let r = VersionRange::derive_from_min("0.0.19").unwrap();
        assert_eq!(r.to_string(), ">=0.0.19 <0.1.0");
        assert!(r.contains("0.0.30"));
        assert!(!r.contains("0.1.0"));
    }

    #[test]
    fn bad_version_text_is_not_a_match() {
        let r = VersionRange::parse(">=0.0.19").unwrap();
        assert!(!r.contains("not-a-version"));
    }
}
