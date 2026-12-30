use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("参数无效: {0}")]
    InvalidInput(String),

    #[error("未找到目标资源: {0}")]
    NotFound(String),

    #[error("文件读写错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("便携环境错误: {0}")]
    Portable(String),

    #[error("状态冲突: {0}")]
    Conflict(String),

    #[error("JSON 序列化错误: {0}")]
    Json(#[from] serde_json::Error),

    #[error("内部状态错误: {0}")]
    Internal(String),
}

#[derive(Debug, Serialize)]
pub struct SerializedError {
    pub code: &'static str,
    pub message: String,
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            AppError::InvalidInput(_) => "INVALID_INPUT",
            AppError::NotFound(_) => "NOT_FOUND",
            AppError::Io(_) => "IO_ERROR",
            AppError::Portable(_) => "PORTABLE_ERROR",
            AppError::Conflict(_) => "CONFLICT",
            AppError::Json(_) => "JSON_ERROR",
            AppError::Internal(_) => "INTERNAL_ERROR",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        SerializedError {
            code: self.code(),
            message: self.to_string(),
        }
        .serialize(serializer)
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_error_as_code_and_message() {
        let err = AppError::InvalidInput("不能为空".to_string());
        let json = serde_json::to_value(&err).expect("serialize error");
        assert_eq!(json["code"], "INVALID_INPUT");
        assert_eq!(json["message"], "参数无效: 不能为空");
    }
}
