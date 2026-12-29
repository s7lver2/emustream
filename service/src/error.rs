//! Errores tipados del contrato `emustreamctl`.
//!
//! Los códigos de salida son los de `docs/PROTOCOL.md`:
//! 0 OK, 2 uso, 3 no emparejado/autorizado, 4 dependencia no disponible,
//! 5 conflicto de estado, 6 validación de datos, 70 error interno.

use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitCode {
    Ok = 0,
    Usage = 2,
    NotPaired = 3,
    Dependency = 4,
    Conflict = 5,
    Validation = 6,
    Internal = 70,
}

impl ExitCode {
    pub fn code(self) -> i32 {
        self as i32
    }

    /// Nombre estable del error en el JSON (`laptop_unreachable` se añade aparte).
    pub fn code_name(code: ExitCode) -> &'static str {
        match code {
            ExitCode::Ok => "ok",
            ExitCode::Usage => "usage",
            ExitCode::NotPaired => "not_paired",
            ExitCode::Dependency => "dependency_unavailable",
            ExitCode::Conflict => "conflict",
            ExitCode::Validation => "invalid_data",
            ExitCode::Internal => "internal_error",
        }
    }
}

#[derive(Debug, Clone)]
pub struct EmuError {
    pub code: ExitCode,
    pub message: String,
    pub retryable: bool,
    /// Código de error en el JSON (`laptop_unreachable`, `already_running`, ...).
    pub error_code: String,
}

impl EmuError {
    pub fn new(code: ExitCode, message: impl Into<String>, retryable: bool) -> Self {
        let error_code = ExitCode::code_name(code).to_string();
        Self {
            code,
            message: message.into(),
            retryable,
            error_code,
        }
    }

    /// Fija el código de error del JSON sin cambiar el código de salida.
    pub fn with_error_code(mut self, error_code: &str) -> Self {
        self.error_code = error_code.to_string();
        self
    }

    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(ExitCode::Usage, message, false)
    }

    pub fn not_paired(message: impl Into<String>) -> Self {
        Self::new(ExitCode::NotPaired, message.into(), false)
    }

    pub fn dependency(message: impl Into<String>) -> Self {
        Self::new(ExitCode::Dependency, message, true)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ExitCode::Conflict, message, false)
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ExitCode::Validation, message, false)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ExitCode::Internal, message, true)
    }

    pub fn exit_code(&self) -> i32 {
        self.code.code()
    }

    pub fn to_json(&self) -> Value {
        json!({
            "ok": false,
            "error": {
                "code": self.error_code,
                "message": self.message,
                "retryable": self.retryable,
            },
            "ts": crate::util::now_rfc3339(),
        })
    }

    pub fn code_name(self) -> &'static str {
        match self.code {
            ExitCode::Ok => "ok",
            ExitCode::Usage => "usage",
            ExitCode::NotPaired => "not_paired",
            ExitCode::Dependency => "dependency_unavailable",
            ExitCode::Conflict => "conflict",
            ExitCode::Validation => "invalid_data",
            ExitCode::Internal => "internal_error",
        }
    }
}

pub type Result<T> = std::result::Result<T, EmuError>;

impl std::fmt::Display for EmuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "[{}] {} (retryable={})",
            self.error_code, self.message, self.retryable
        )
    }
}

impl std::error::Error for EmuError {}

pub fn ok_json<T: serde::Serialize>(data: &T) -> Value {
    json!({
        "ok": true,
        "data": data,
        "ts": crate::util::now_rfc3339(),
    })
}

pub fn print_ok<T: serde::Serialize>(data: &T) {
    println!(
        "{}",
        serde_json::to_string(&ok_json(data)).unwrap_or_else(|_| "{}".to_string())
    );
}

pub fn print_error(err: &EmuError) {
    println!(
        "{}",
        serde_json::to_string(&err.to_json()).unwrap_or_else(|_| "{}".to_string())
    );
}
