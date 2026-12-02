//! The user's country (rules): where a feature is offered, with no Windows in it.
//!
//! The country is the one the user chose in Windows' "Country or region", read by
//! `platform::user_region`; the island never locates the user. A feature bound to some countries
//! declares them as its [`Regions`]. A country the island can't tell (a failed read, an area
//! instead of a country) is none of them: a feature bound to countries is not offered there.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Region(Option<[u8; 2]>);

impl Region {
    pub const UNKNOWN: Self = Self(None);

    /// Windows' geo name: an ISO 3166-1 alpha-2 code ("UA"), or a UN M.49 number for an area
    /// ("419", Latin America), which is no country.
    pub fn parse(name: &str) -> Self {
        match name.trim().as_bytes() {
            &[a, b] if a.is_ascii_alphabetic() && b.is_ascii_alphabetic() => {
                Self(Some([a.to_ascii_uppercase(), b.to_ascii_uppercase()]))
            }
            _ => Self::UNKNOWN,
        }
    }

    fn is(&self, code: &str) -> bool {
        self.0.is_some_and(|c| c.as_slice() == code.as_bytes())
    }
}

/// Where a feature is offered: an explicit property of the feature, not a rule at its call sites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regions {
    Everywhere,
    /// Upper-case alpha-2 codes.
    Only(&'static [&'static str]),
}

impl Regions {
    pub fn offers(&self, region: Region) -> bool {
        match self {
            Self::Everywhere => true,
            Self::Only(codes) => codes.iter().any(|c| region.is(c)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UKRAINE: Regions = Regions::Only(&["UA"]);

    #[test]
    fn a_country_is_two_letters_in_any_case() {
        assert_eq!(Region::parse("UA"), Region::parse("ua"));
        assert_eq!(Region::parse(" UA "), Region::parse("UA"));
        assert_ne!(Region::parse("UA"), Region::UNKNOWN);
        assert_ne!(Region::parse("UA"), Region::parse("US"));
    }

    #[test]
    fn an_area_or_nothing_is_no_country() {
        for name in ["", "419", "001", "U", "UKR", "U1", "уа"] {
            assert_eq!(Region::parse(name), Region::UNKNOWN, "{name:?}");
        }
    }

    #[test]
    fn a_bound_feature_is_offered_only_in_its_countries() {
        assert!(UKRAINE.offers(Region::parse("UA")));
        assert!(!UKRAINE.offers(Region::parse("US")));
        assert!(!UKRAINE.offers(Region::parse("PL")));
    }

    #[test]
    fn an_unknown_country_gets_no_bound_feature() {
        assert!(!UKRAINE.offers(Region::UNKNOWN));
        assert!(!UKRAINE.offers(Region::parse("419")));
    }

    #[test]
    fn a_free_feature_is_offered_everywhere() {
        for name in ["UA", "US", ""] {
            assert!(Regions::Everywhere.offers(Region::parse(name)));
        }
    }
}
