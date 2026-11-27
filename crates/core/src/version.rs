//! 三段版本号与小序比较。
//!
//! 只认 `major.minor.patch`，可带 `-preview.2` 这类后缀；**后缀不参与比较**
//! （正式版与预览版在同一条线上比较，发布链只需要"谁不早于谁"）。
//! 少一段就报错：`0.0` 这种写法在范围里是歧义，宁可拒绝也不猜。

use std::fmt;

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    pub fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        let s = raw.trim();
        if s.is_empty() {
            return Err(Error::invalid("版本号是空的"));
        }
        let s = s.trim_start_matches(['v', 'V']);
        // 预发布 / 构建后缀不参与比较
        let core = s.split(['-', '+']).next().unwrap_or(s);
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return Err(Error::invalid(format!(
                "`{raw}` 不是三段版本号（major.minor.patch）"
            )));
        }
        let mut nums = [0u64; 3];
        for (i, p) in parts.iter().enumerate() {
            nums[i] = p
                .parse::<u64>()
                .map_err(|_| Error::invalid(format!("`{raw}` 的第 {} 段不是数字：`{p}`", i + 1)))?;
        }
        Ok(Self::new(nums[0], nums[1], nums[2]))
    }

    /// 下一条"版本线"的下界：`0.0.19` → `0.1.0`，`1.4.2` → `2.0.0`。
    ///
    /// 用来把「最低可行版本」推导成一条范围：结构能力只说明"从哪版起读得懂"；
    /// 上界取下一条线。`0.x` 阶段一条线是"次版本"（`0.0` → `0.1`），
    /// 过了 `1.0` 才是"大版本" —— 这与 semver 对 0.x 的宽松约定一致。
    /// 跨线必须重新判断兼容性，不能自动继承。
    pub fn next_line(self) -> Self {
        if self.major == 0 {
            Self::new(0, self.minor + 1, 0)
        } else {
            Self::new(self.major + 1, 0, 0)
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_three_segments_and_ignores_suffix() {
        assert_eq!(Version::parse("0.0.19").unwrap(), Version::new(0, 0, 19));
        assert_eq!(
            Version::parse(" v0.1.2-preview.3 ").unwrap(),
            Version::new(0, 1, 2),
            "前缀 v 与预发布后缀都不影响数值"
        );
    }

    #[test]
    fn rejects_short_or_dirty_versions() {
        for bad in ["", "0.0", "0.0.0.1", "a.b.c", "1.2.x"] {
            assert!(Version::parse(bad).is_err(), "`{bad}` 应该被拒");
        }
    }

    #[test]
    fn orders_numerically() {
        assert!(Version::parse("0.0.9").unwrap() < Version::parse("0.0.19").unwrap());
        assert!(Version::parse("0.1.0").unwrap() > Version::parse("0.0.19").unwrap());
    }

    #[test]
    fn next_line_moves_to_the_next_line() {
        assert_eq!(
            Version::parse("0.0.19").unwrap().next_line().to_string(),
            "0.1.0"
        );
        assert_eq!(
            Version::parse("0.3.7").unwrap().next_line().to_string(),
            "0.4.0"
        );
        assert_eq!(
            Version::parse("1.4.2").unwrap().next_line().to_string(),
            "2.0.0"
        );
    }
}
