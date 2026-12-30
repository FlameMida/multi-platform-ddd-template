//! 限界上下文：鉴权（auth）。
//!
//! 只描述“会话处于什么状态、如何合法迁移”，不负责真正的网络登录请求。

use std::fmt;

use shared_kernel::{Timestamp, UserId};

/// 邮箱值对象：构造时即完成格式校验，拿到实例就代表合法。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Email(String);

/// 鉴权相关的校验 / 状态错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthError {
    /// 邮箱为空。
    EmptyEmail,
    /// 邮箱格式非法。
    InvalidEmail(String),
    /// 当前状态不允许该操作。
    InvalidTransition { from: &'static str, action: &'static str },
    /// 会话已过期。
    SessionExpired,
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyEmail => write!(f, "邮箱不能为空"),
            Self::InvalidEmail(v) => write!(f, "邮箱格式非法：{v}"),
            Self::InvalidTransition { from, action } => {
                write!(f, "状态 {from} 不允许执行 {action}")
            }
            Self::SessionExpired => write!(f, "会话已过期"),
        }
    }
}

impl std::error::Error for AuthError {}

impl Email {
    /// 解析并规范化邮箱（去首尾空白、域名转小写）。
    pub fn parse(raw: &str) -> Result<Self, AuthError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(AuthError::EmptyEmail);
        }
        if trimmed.chars().any(char::is_whitespace) {
            return Err(AuthError::InvalidEmail(trimmed.to_string()));
        }
        let mut parts = trimmed.split('@');
        let (local, domain) = match (parts.next(), parts.next(), parts.next()) {
            (Some(l), Some(d), None) => (l, d),
            _ => return Err(AuthError::InvalidEmail(trimmed.to_string())),
        };
        let domain_ok = domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
            && !domain.contains("..");
        if local.is_empty() || !domain_ok {
            return Err(AuthError::InvalidEmail(trimmed.to_string()));
        }
        Ok(Self(format!("{local}@{}", domain.to_ascii_lowercase())))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// 已登录会话。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub user_id: UserId,
    pub email: Email,
    pub issued_at: Timestamp,
    pub expires_at: Timestamp,
}

impl Session {
    pub fn new(user_id: UserId, email: Email, issued_at: Timestamp, expires_at: Timestamp) -> Self {
        Self { user_id, email, issued_at, expires_at }
    }

    pub fn is_expired(&self, now: Timestamp) -> bool {
        now >= self.expires_at
    }
}

/// 鉴权状态机。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthState {
    /// 未登录。
    SignedOut,
    /// 登录请求进行中。
    SigningIn { email: Email },
    /// 已登录。
    SignedIn(Session),
    /// 上次登录失败。
    Failed { reason: String },
}

impl AuthState {
    pub fn name(&self) -> &'static str {
        match self {
            Self::SignedOut => "SignedOut",
            Self::SigningIn { .. } => "SigningIn",
            Self::SignedIn(_) => "SignedIn",
            Self::Failed { .. } => "Failed",
        }
    }

    /// 发起登录。
    pub fn start_sign_in(&self, email: Email) -> Result<AuthState, AuthError> {
        match self {
            Self::SignedOut | Self::Failed { .. } => Ok(AuthState::SigningIn { email }),
            other => Err(AuthError::InvalidTransition { from: other.name(), action: "start_sign_in" }),
        }
    }

    /// 登录成功。
    pub fn complete_sign_in(&self, session: Session) -> Result<(AuthState, AuthEvent), AuthError> {
        match self {
            Self::SigningIn { .. } => {
                let event = AuthEvent::SignedIn { user_id: session.user_id };
                Ok((AuthState::SignedIn(session), event))
            }
            other => Err(AuthError::InvalidTransition { from: other.name(), action: "complete_sign_in" }),
        }
    }

    /// 登录失败。
    pub fn fail_sign_in(&self, reason: impl Into<String>) -> Result<(AuthState, AuthEvent), AuthError> {
        match self {
            Self::SigningIn { .. } => {
                let reason = reason.into();
                Ok((AuthState::Failed { reason: reason.clone() }, AuthEvent::SignInFailed { reason }))
            }
            other => Err(AuthError::InvalidTransition { from: other.name(), action: "fail_sign_in" }),
        }
    }

    /// 主动退出。
    pub fn sign_out(&self) -> Result<(AuthState, AuthEvent), AuthError> {
        match self {
            Self::SignedIn(_) => Ok((AuthState::SignedOut, AuthEvent::SignedOut)),
            other => Err(AuthError::InvalidTransition { from: other.name(), action: "sign_out" }),
        }
    }

    /// 检查会话是否过期；过期则回到未登录。
    pub fn check_expiry(&self, now: Timestamp) -> (AuthState, Option<AuthEvent>) {
        match self {
            Self::SignedIn(session) if session.is_expired(now) => {
                (AuthState::SignedOut, Some(AuthEvent::SessionExpired))
            }
            other => (other.clone(), None),
        }
    }

    pub fn is_signed_in(&self) -> bool {
        matches!(self, Self::SignedIn(_))
    }
}

/// 鉴权领域事件。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthEvent {
    SignedIn { user_id: UserId },
    SignInFailed { reason: String },
    SignedOut,
    SessionExpired,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_validation() {
        assert_eq!(Email::parse("  ").unwrap_err(), AuthError::EmptyEmail);
        assert!(Email::parse("no-at-sign").is_err());
        assert!(Email::parse("a@b").is_err());
        assert!(Email::parse("a@@b.com").is_err());
        assert!(Email::parse("a b@c.com").is_err());
        assert_eq!(Email::parse(" User@Example.COM ").unwrap().as_str(), "User@example.com");
    }

    fn session(expires: u64) -> Session {
        Session::new(
            UserId::new(1),
            Email::parse("u@example.com").unwrap(),
            Timestamp::from_millis(0),
            Timestamp::from_millis(expires),
        )
    }

    #[test]
    fn sign_in_flow() {
        let s0 = AuthState::SignedOut;
        let s1 = s0.start_sign_in(Email::parse("u@example.com").unwrap()).unwrap();
        assert_eq!(s1.name(), "SigningIn");
        let (s2, ev) = s1.complete_sign_in(session(1000)).unwrap();
        assert!(s2.is_signed_in());
        assert_eq!(ev, AuthEvent::SignedIn { user_id: UserId::new(1) });
        let (s3, ev) = s2.sign_out().unwrap();
        assert_eq!(s3, AuthState::SignedOut);
        assert_eq!(ev, AuthEvent::SignedOut);
    }

    #[test]
    fn invalid_transition_rejected() {
        let err = AuthState::SignedOut.sign_out().unwrap_err();
        assert_eq!(err, AuthError::InvalidTransition { from: "SignedOut", action: "sign_out" });
    }

    #[test]
    fn expiry_signs_out() {
        let state = AuthState::SignedIn(session(100));
        let (next, ev) = state.check_expiry(Timestamp::from_millis(100));
        assert_eq!(next, AuthState::SignedOut);
        assert_eq!(ev, Some(AuthEvent::SessionExpired));
        let (_, ev) = state.check_expiry(Timestamp::from_millis(99));
        assert_eq!(ev, None);
    }
}
