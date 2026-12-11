use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayerId {
    Username(String),
    Uuid(String),
}

#[derive(Debug, thiserror::Error)]
pub enum PlayerIdError {
    #[error("player must be a Minecraft username (3-16 letters, numbers or underscores) or a UUID")]
    Invalid,
    #[error("invalid UUID")]
    InvalidUuid,
}

impl PlayerId {
    pub fn parse(input: &str) -> Result<Self, PlayerIdError> {
        let trimmed = input.trim();
        if trimmed.len() == 32 || trimmed.len() == 36 {
            let uuid = Uuid::parse_str(trimmed).map_err(|_| PlayerIdError::InvalidUuid)?;
            return Ok(Self::Uuid(uuid.hyphenated().to_string()));
        }
        if valid_username(trimmed) {
            return Ok(Self::Username(trimmed.to_string()));
        }
        Err(PlayerIdError::Invalid)
    }

    pub fn profile_key(&self) -> String {
        match self {
            Self::Username(name) => format!("profile:username:{}", name.to_ascii_lowercase()),
            Self::Uuid(uuid) => format!("profile:uuid:{uuid}"),
        }
    }

    pub fn display_name(&self) -> String {
        match self {
            Self::Username(name) => name.clone(),
            Self::Uuid(uuid) => uuid.clone(),
        }
    }

    pub fn uuid(&self) -> Option<&str> {
        match self {
            Self::Username(_) => None,
            Self::Uuid(uuid) => Some(uuid),
        }
    }

    pub fn username(&self) -> Option<&str> {
        match self {
            Self::Username(name) => Some(name),
            Self::Uuid(_) => None,
        }
    }
}

fn valid_username(input: &str) -> bool {
    (3..=16).contains(&input.len())
        && input
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_username() {
        assert_eq!(
            PlayerId::parse("Notch").unwrap(),
            PlayerId::Username("Notch".to_string())
        );
    }

    #[test]
    fn accepts_hyphenated_uuid() {
        assert_eq!(
            PlayerId::parse("069a79f4-44e9-4726-a5be-fca90e38aaf5").unwrap(),
            PlayerId::Uuid("069a79f4-44e9-4726-a5be-fca90e38aaf5".to_string())
        );
    }

    #[test]
    fn accepts_compact_uuid() {
        assert_eq!(
            PlayerId::parse("069a79f444e94726a5befca90e38aaf5").unwrap(),
            PlayerId::Uuid("069a79f4-44e9-4726-a5be-fca90e38aaf5".to_string())
        );
    }

    #[test]
    fn rejects_bad_username() {
        assert!(PlayerId::parse("no space").is_err());
        assert!(PlayerId::parse("ab").is_err());
        assert!(PlayerId::parse("this_name_is_far_too_long").is_err());
    }

    #[test]
    fn rejects_bad_uuid() {
        assert!(PlayerId::parse("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz").is_err());
    }

    #[test]
    fn profile_keys_are_canonical() {
        assert_eq!(
            PlayerId::Username("NoTcH".to_string()).profile_key(),
            "profile:username:notch"
        );
        assert_eq!(
            PlayerId::parse("069A79F444E94726A5BEFCA90E38AAF5")
                .unwrap()
                .profile_key(),
            "profile:uuid:069a79f4-44e9-4726-a5be-fca90e38aaf5"
        );
    }
}
