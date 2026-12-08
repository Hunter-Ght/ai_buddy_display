//! Which build this is: the general app, or a gift edition made for one person.
//!
//! A gift edition's name and music never live in the repository: `EDITION=<name>
//! scripts/build_dmg.sh` reads them from `private/editions/<name>/edition.env` (git-ignored)
//! and builds with `--features gift-edition` and these compile-time variables:
//! `GIFT_EDITION_ID`, `GIFT_EDITION_TITLE` (the card's title, e.g. 「致 某某」),
//! `GIFT_EDITION_MUSIC_FILE` (absolute path of a 15 s MP3), `GIFT_EDITION_MUSIC_TITLE` and
//! `GIFT_EDITION_MUSIC_SUBTITLE`. The general build ships none of it.

use crate::models::GiftCardConfig;

#[cfg(feature = "gift-edition")]
mod current {
    pub const ID: &str = env!("GIFT_EDITION_ID");
    pub const GIFT_TITLE: &str = env!("GIFT_EDITION_TITLE");
    pub const GIFT_MUSIC_ID: &str = "edition_15s";
}

#[cfg(not(feature = "gift-edition"))]
mod current {
    pub const ID: &str = "general";
    pub const GIFT_TITLE: &str = "致 挚友";
    pub const GIFT_MUSIC_ID: &str = "nebula_15s";
}

pub use current::{GIFT_MUSIC_ID, GIFT_TITLE, ID};

/// The general build's gift title, which a gift edition replaces on settings saved before it.
const GENERAL_GIFT_TITLE: &str = "致 挚友";

/// A gift card still on the general defaults takes this edition's. Returns true when changed.
pub fn adopt_gift_defaults(gift: &mut GiftCardConfig) -> bool {
    // A built-in track this build doesn't have (renamed or from another edition): its default.
    if gift.music_id != "custom" && crate::gift_audio::builtin_track_bytes(&gift.music_id).is_none() {
        gift.music_id = GIFT_MUSIC_ID.into();
        if ID == "general" || gift.title.trim() != GENERAL_GIFT_TITLE {
            return true;
        }
    }
    if ID == "general" || gift.title.trim() != GENERAL_GIFT_TITLE {
        return false; // already personalised: leave it
    }
    gift.title = GIFT_TITLE.into();
    if gift.music_id != "custom" {
        gift.music_id = GIFT_MUSIC_ID.into();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gift_edition_takes_over_only_untouched_cards() {
        let mut g = GiftCardConfig::default();
        g.title = "致 挚友".into();
        g.music_id = "nebula_15s".into();
        let changed = adopt_gift_defaults(&mut g);
        assert_eq!(changed, ID != "general");
        assert_eq!(g.title, GIFT_TITLE);
        assert_eq!(g.music_id, GIFT_MUSIC_ID);
        assert!(crate::gift_audio::builtin_track_bytes(GIFT_MUSIC_ID).is_some());

        g.title = "生日快乐".into();
        g.music_id = "no_such_track".into();
        assert!(adopt_gift_defaults(&mut g));
        assert_eq!(g.music_id, GIFT_MUSIC_ID);
        assert_eq!(g.title, "生日快乐");
        g.music_id = "zen_mist_15s".into();
        assert!(!adopt_gift_defaults(&mut g));
        assert_eq!(g.music_id, "zen_mist_15s");
    }
}
