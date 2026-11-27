//! 错误：稳定错误码 + 人话 + 详情。
//!
//! 码是给程序与脚本判的（CLI 退出码、界面文案映射都认它），
//! `message` 是给人看的，`detail` 放机器原文（HTTP 状态、路径、实测值）。
//! **缺字段就报错，不兜底**：少一个必填项就把读到的原件带出来。

use std::fmt;

/// 稳定错误码。字符串形式跨进程 / 跨 IPC 都认它。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// 该有的文件 / 版本不存在
    NotFound,
    /// 入参不合法（范围写错、版本写错、通道名带路径）
    Invalid,
    /// 同一序号对应两份不同内容
    Conflict,
    /// 已发布内容被改写
    Tampered,
    /// 当前客户端不在适用范围
    OutOfRange,
    /// 文件读得出来但结构不对
    Corrupted,
    /// 磁盘 / 网络
    Io,
}

impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Code::NotFound => "NOT_FOUND",
            Code::Invalid => "INVALID",
            Code::Conflict => "VERSION_CONFLICT",
            Code::Tampered => "VERSION_TAMPERED",
            Code::OutOfRange => "OUT_OF_RANGE",
            Code::Corrupted => "CORRUPTED",
            Code::Io => "IO",
        }
    }

    /// 进程退出码：0 成功，1 一般失败，2 冲突 / 篡改（要人处理）。
    pub fn exit_code(self) -> i32 {
        match self {
            Code::Conflict | Code::Tampered => 2,
            _ => 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Error {
    pub code: Code,
    pub message: String,
    pub detail: Option<String>,
}

impl Error {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: None,
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(Code::Invalid, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(Code::NotFound, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(Code::Conflict, message)
    }

    pub fn tampered(message: impl Into<String>) -> Self {
        Self::new(Code::Tampered, message)
    }

    pub fn out_of_range(message: impl Into<String>) -> Self {
        Self::new(Code::OutOfRange, message)
    }

    pub fn corrupted(message: impl Into<String>) -> Self {
        Self::new(Code::Corrupted, message)
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self::new(Code::Io, message)
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}（{}）", self.message, self.code.as_str())?;
        if let Some(d) = &self.detail {
            write!(f, "：{d}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::io(e.to_string())
    }
}

impl serde::Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("Error", 3)?;
        st.serialize_field("code", self.code.as_str())?;
        st.serialize_field("message", &self.message)?;
        st.serialize_field("detail", &self.detail)?;
        st.end()
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable_strings() {
        assert_eq!(Code::Conflict.as_str(), "VERSION_CONFLICT");
        assert_eq!(Code::Tampered.as_str(), "VERSION_TAMPERED");
        assert_eq!(Code::OutOfRange.as_str(), "OUT_OF_RANGE");
        assert_eq!(Code::Conflict.exit_code(), 2);
        assert_eq!(Code::Invalid.exit_code(), 1);
    }

    #[test]
    fn serializes_with_code_message_detail() {
        let e = Error::invalid("范围写错了").with_detail(">=a");
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["code"], "INVALID");
        assert_eq!(v["message"], "范围写错了");
        assert_eq!(v["detail"], ">=a");
    }
}
