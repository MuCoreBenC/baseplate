//! **客户端适用范围**（`catalog.clientVersionRange`）的解析与比较。
//!
//! ```text
//! >=0.0.19 <0.1.0     下界包含、上界不包含
//! >=0.0.19            只写下界（不推荐，但没有上界）
//! ```
//!
//! # 它回答什么、不回答什么
//!
//! | 回答 | 不回答 |
//! |---|---|
//! | 这批数据**面向**哪些客户端版本（产品声明） | 客户端是否真读得懂（结构签名 / 契约代次） |
//!
//! 两者必须同时满足：范围是产品声明，不是可读性证明。
//!
//! # 为什么单独一个文件
//!
//! `structure::version_at_least` 只做 `actual >= required`，把预发布号当后缀丢掉；
//! 而适用范围必须让「`0.0.19-preview.2` 在不在 `>=0.0.19` 里」这件事**说得清** ——
//! 按 semver 排在 `0.0.19` 之前 ⇒ 不在。所以这里另起一套完整的版本比较，
//! 不复用那个"够用就行"的近似实现。
//!
//! v1 只支持单区间、`>=` 下界 + `<` 上界；`^` / `~` / `||` / 并集一律拒绝解析 ——
//! 宁可当场失败，也不要"看起来解析成功了其实只认了一半"。

use std::cmp::Ordering;
use std::fmt;

/// v1 发布策略给新数据集的范围（作者 2026-11-27 定：0.0.19 及以上、0.1.0 以下）。
///
/// 改产品适用范围只改这一行；账本算法不看它，所以改这里不会让历史条目变意思。
pub const V1_RANGE: &str = ">=0.0.19 <0.1.0";

/// 一个 semver 版本：三段数字 + 可选的预发布标识。
///
/// 排序按 semver 2.0：先比三段数字；数字相同则是**正式版大于预发布版**
/// （`0.0.19-preview.2 < 0.0.19`）；预发布标识逐段比，纯数字按数值比、其余按字典序。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// 空 = 正式版
    pub pre: Vec<String>,
}

impl Version {
    pub fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
            pre: Vec::new(),
        }
    }

    /// `0.0.19` / `0.0.19-preview.2` / `v1.2.3`。三段必须齐全 ——
    /// 少一段就是没写清，不替它补 0（补 0 会把 `1.2` 变成 `1.2.0` 这种没人声明过的版本）。
    pub fn parse(text: &str) -> Result<Self, String> {
        let raw = text.trim();
        let raw = raw.strip_prefix('v').unwrap_or(raw);
        if raw.is_empty() {
            return Err("版本号是空串".to_owned());
        }
        let (core, pre) = match raw.split_once('-') {
            Some((c, p)) => (c, p),
            None => (raw, ""),
        };
        let bits: Vec<&str> = core.split('.').collect();
        if bits.len() != 3 {
            return Err(format!("`{text}` 不是三段版本号（major.minor.patch）"));
        }
        let mut nums = [0u64; 3];
        for (i, b) in bits.iter().enumerate() {
            if b.is_empty() || !b.bytes().all(|c| c.is_ascii_digit()) {
                return Err(format!("`{text}` 的第 {} 段不是数字", i + 1));
            }
            nums[i] = b
                .parse()
                .map_err(|_| format!("`{text}` 的第 {} 段超出范围", i + 1))?;
        }
        let pre: Vec<String> = if pre.is_empty() {
            Vec::new()
        } else {
            pre.split('.')
                .map(|s| s.trim().to_owned())
                .collect::<Vec<_>>()
        };
        if pre.iter().any(|s| s.is_empty()) {
            return Err(format!("`{text}` 的预发布号有空段"));
        }
        Ok(Self {
            major: nums[0],
            minor: nums[1],
            patch: nums[2],
            pre,
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre.join("."))?;
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                /* 正式版 > 预发布版 */
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(other.pre.iter()) {
                        let ord = match (a.parse::<u64>(), b.parse::<u64>()) {
                            (Ok(x), Ok(y)) => x.cmp(&y),
                            /* 数字标识永远小于字母标识 */
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => a.cmp(b),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// 单区间：`>= lower`（包含）与可选的 `< upper`（不包含）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientVersionRange {
    pub lower: Version,
    pub upper: Option<Version>,
}

impl ClientVersionRange {
    /// 解析 v1 文本。缺下界、多区间、带 `^`/`~`/`||`、上下界矛盾 —— 全部是错误。
    pub fn parse(text: &str) -> Result<Self, String> {
        let raw = text.trim();
        if raw.is_empty() {
            return Err("范围是空串".to_owned());
        }
        let tokens: Vec<&str> = raw.split_whitespace().collect();
        if tokens.len() > 2 {
            return Err(format!(
                "`{text}` 不像单区间（v1 只支持 `>=下界 <上界`，不支持并集）"
            ));
        }
        let mut lower: Option<Version> = None;
        let mut upper: Option<Version> = None;
        for token in tokens {
            if token.starts_with(">=") {
                if lower.is_some() {
                    return Err(format!("`{text}` 写了两个下界"));
                }
                lower = Some(Version::parse(token.trim_start_matches(">="))?);
            } else if let Some(rest) = token.strip_prefix('<') {
                if rest.starts_with('=') {
                    return Err(format!("`{text}` 用了 `<=`（v1 只支持 `<`，上界不包含）"));
                }
                if upper.is_some() {
                    return Err(format!("`{text}` 写了两个上界"));
                }
                upper = Some(Version::parse(rest)?);
            } else if token.starts_with('>') {
                return Err(format!("`{text}` 用了 `>`（v1 只支持 `>=` 下界）"));
            } else {
                return Err(format!(
                    "`{text}` 这一段认不出来：`{token}`（v1 只支持 `>=下界` 与 `<上界`）"
                ));
            }
        }
        let lower = lower.ok_or_else(|| format!("`{text}` 没有下界（v1 必须写 `>=`）"))?;
        if let Some(up) = &upper {
            if up <= &lower {
                return Err(format!("`{text}` 的上界不高于下界 —— 这是个空区间"));
            }
        }
        Ok(Self { lower, upper })
    }

    /// 这个版本在不在范围内。下界包含、上界不包含。
    ///
    /// ★ 预发布号**不默认包含**：`0.0.19-preview.2` 按 semver 排在 `0.0.19` 之前，
    ///   所以 `>=0.0.19` 不覆盖它。要覆盖必须显式把下界写成那个预发布号。
    pub fn covers(&self, version: &Version) -> bool {
        if version < &self.lower {
            return false;
        }
        match &self.upper {
            Some(up) => version < up,
            None => true,
        }
    }

    /// 文本形式直接判一个版本串（解析失败 = 不在范围内 —— fail closed）。
    pub fn covers_str(&self, version: &str) -> bool {
        Version::parse(version).is_ok_and(|v| self.covers(&v))
    }
}

impl fmt::Display for ClientVersionRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ">={}", self.lower)?;
        if let Some(up) = &self.upper {
            write!(f, " <{up}")?;
        }
        Ok(())
    }
}

/* ---------- Catalog 里那一格的读写口径 ---------- */

/// `Catalog::client_version_range` 的解析口径：`None` / 空串 ⇒ `None`（= 没有声明）。
///
/// 解析失败**不在这里兜底**：调用方要的是"要么没有、要么合法"，
/// 半截合法的范围被当成 `None` 就退化成"没写范围"，那是 fail open。
pub fn parse_opt(text: &str) -> Result<ClientVersionRange, String> {
    ClientVersionRange::parse(text)
}

/// 这一格是不是可以被接受写进目录（发布闸用）。
pub fn normalize_opt(text: Option<&str>) -> Result<Option<String>, String> {
    match text.map(str::trim) {
        None | Some("") => Ok(None),
        Some(raw) => ClientVersionRange::parse(raw).map(|r| Some(r.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).expect("测试里的版本号都得能解析")
    }

    /// 三段必须齐全：少一段不许替它补 0。
    #[test]
    fn a_two_segment_version_is_not_a_version() {
        assert!(Version::parse("1.2").is_err());
        assert!(Version::parse("1.2.3.4").is_err());
        assert!(Version::parse("1.x.3").is_err());
        assert!(Version::parse("").is_err());
    }

    /// semver 排序：预发布排在正式版之前，数字标识小于字母标识。
    #[test]
    fn prerelease_sorts_before_the_release() {
        assert!(v("0.0.19-preview.2") < v("0.0.19"));
        assert!(v("0.0.19-preview.2") < v("0.0.19-preview.10"));
        assert!(v("0.0.19-alpha") < v("0.0.19-beta"));
        assert!(v("0.0.19") < v("0.0.20"));
        assert!(v("v1.2.3") == v("1.2.3"));
    }

    /// v1 只支持单区间；其余写法一律拒绝（不许"解析成功了一半"）。
    #[test]
    fn only_the_v1_shape_parses() {
        let ok = ClientVersionRange::parse(">=0.0.19 <0.1.0").expect("标准写法");
        assert_eq!(ok.to_string(), ">=0.0.19 <0.1.0");
        assert!(
            ClientVersionRange::parse(">=0.0.19").is_ok(),
            "只写下界合法"
        );

        for bad in [
            "",
            "0.0.19",
            "^0.0.19",
            "~0.0.19",
            ">=0.0.19 || <0.1.0",
            ">=0.0.19 <=0.1.0",
            ">0.0.19",
            "<0.1.0",
            ">=0.1.0 <0.0.19",
            ">=0.0.19 <0.0.19",
            ">=0.0.19 <0.1.0 <0.2.0",
        ] {
            assert!(
                ClientVersionRange::parse(bad).is_err(),
                "`{bad}` 不该被接受"
            );
        }
    }

    /// 下界包含、上界不包含。
    #[test]
    fn the_lower_bound_is_inclusive_and_the_upper_bound_is_not() {
        let r = ClientVersionRange::parse(V1_RANGE).expect("发布策略那一行得能解析");
        assert!(r.covers(&v("0.0.19")));
        assert!(r.covers(&v("0.0.21")));
        assert!(r.covers(&v("0.0.99-preview.1")));
        assert!(!r.covers(&v("0.0.18")));
        assert!(!r.covers(&v("0.1.0")), "上界不包含");
        assert!(
            !r.covers(&v("0.0.19-preview.2")),
            "预发布号必须显式写进范围，不能默认包含"
        );
    }

    /// 没有上界 = 只写下界那一版；写了上界就必须真有上界。
    #[test]
    fn an_open_ended_range_covers_everything_above() {
        let r = ClientVersionRange::parse(">=0.0.19").unwrap();
        assert!(r.covers(&v("9.9.9")));
        assert!(!r.covers(&v("0.0.18")));
    }

    /// 空串当"没写"、写坏当错误 —— 两条都不许悄悄变成"全都覆盖"。
    #[test]
    fn writing_nothing_is_none_but_writing_garbage_is_an_error() {
        assert_eq!(normalize_opt(None).unwrap(), None);
        assert_eq!(normalize_opt(Some("  ")).unwrap(), None);
        /* 多余空白归一成单个空格；写盘永远是规范形状 */
        assert_eq!(
            normalize_opt(Some("  >=0.0.19   <0.1.0 ")).unwrap(),
            Some(">=0.0.19 <0.1.0".to_owned())
        );
        /* 两段粘在一起不算写了两个界：宁可拒绝，也不猜它想说什么 */
        assert!(normalize_opt(Some(">=0.0.19<0.1.0")).is_err());
        assert!(normalize_opt(Some("^0.0.19")).is_err());
    }
}
