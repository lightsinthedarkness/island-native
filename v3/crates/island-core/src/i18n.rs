use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// UI display language for IslandNative (`id` = Bahasa Indonesia, `en` = English).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppLanguage {
    #[default]
    Id,
    En,
}

impl AppLanguage {
    /// Zero-allocation selector returning either the Indonesian or English string.
    #[inline]
    pub const fn tr<'a>(self, id: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::Id => id,
            Self::En => en,
        }
    }

    #[inline]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::En => "en",
        }
    }

    #[inline]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Id => "Bahasa Indonesia",
            Self::En => "English",
        }
    }

    pub fn from_str_loose(s: &str) -> Option<Self> {
        let norm = s.trim().to_ascii_lowercase().replace('_', "-");
        match norm.as_str() {
            "id" | "id-id" | "indo" | "indonesia" | "indonesian" | "bahasa" => Some(Self::Id),
            "en" | "en-us" | "en-gb" | "eng" | "english" => Some(Self::En),
            _ => None,
        }
    }
}

impl Serialize for AppLanguage {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.code())
    }
}

impl<'de> Deserialize<'de> for AppLanguage {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        match v {
            serde_json::Value::String(s) => Ok(Self::from_str_loose(&s).unwrap_or(Self::Id)),
            serde_json::Value::Number(n) => match n.as_u64() {
                Some(1) => Ok(Self::En),
                _ => Ok(Self::Id),
            },
            _ => Ok(Self::Id),
        }
    }
}
