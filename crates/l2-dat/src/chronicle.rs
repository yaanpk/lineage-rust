use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Chronicle {
    #[default]
    C4,
    Interlude,
    HighFive,
}

static OVERRIDE: OnceLock<Chronicle> = OnceLock::new();

/// Game protocol revision a Classic server expects (L2JMobius Classic 3.5 accepts 286 and 306).
/// Unset means the High Five lobby (protocol 273). Classic clients reuse the High Five
/// assets but speak a different lobby: see `l2_net::game::classic`.
static CLASSIC_PROTOCOL: OnceLock<i32> = OnceLock::new();

pub const DEFAULT_CLASSIC_PROTOCOL: i32 = 286;

/// Turns on the Classic lobby with this protocol revision. The first call wins.
pub fn set_classic_protocol(revision: i32) {
    let _ = CLASSIC_PROTOCOL.set(revision);
}

/// The Classic protocol revision in effect, if any. `KILLER_PROTOCOL` overrides detection:
/// a number above 273 forces Classic with that revision, 273 or below forces High Five.
pub fn classic_protocol() -> Option<i32> {
    if let Some(revision) = protocol_from_env() {
        return (revision > 273).then_some(revision);
    }
    CLASSIC_PROTOCOL.get().copied()
}

fn protocol_from_env() -> Option<i32> {
    std::env::var("KILLER_PROTOCOL").ok()?.trim().parse().ok()
}

impl Chronicle {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "c4" => Some(Self::C4),
            "interlude" | "c6" => Some(Self::Interlude),
            "h5" | "highfive" | "high-five" => Some(Self::HighFive),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::C4 => "c4",
            Self::Interlude => "interlude",
            Self::HighFive => "h5",
        }
    }

    pub fn set_override(chronicle: Self) {
        let _ = OVERRIDE.set(chronicle);
    }

    pub fn forced() -> Option<Self> {
        OVERRIDE.get().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_command_line_names() {
        assert_eq!(Chronicle::parse("c4"), Some(Chronicle::C4));
        assert_eq!(Chronicle::parse(" Interlude "), Some(Chronicle::Interlude));
        assert_eq!(Chronicle::parse("h5"), Some(Chronicle::HighFive));
        assert_eq!(Chronicle::parse("High-Five"), Some(Chronicle::HighFive));
        assert_eq!(Chronicle::parse("highfive"), Some(Chronicle::HighFive));
        assert_eq!(Chronicle::parse("gracia"), None);
        assert_eq!(Chronicle::HighFive.name(), "h5");
        assert_eq!(Chronicle::default(), Chronicle::C4);
    }
}
