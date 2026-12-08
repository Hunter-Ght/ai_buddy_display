//! Which build this is: the general app, or a gift edition made for one friend.
//!
//! `cargo build --features edition-friend` (`EDITION=friend scripts/build_dmg.sh`) makes
//! 挚友's: the gift card says 「致 挚友」 and opens to the first 15 s of a song.
//! The general build ships neither the name nor the song.

use crate::models::GiftCardConfig;

#[cfg(feature = "edition-friend")]
mod current {
    pub const ID: &str = "friend";
    pub const GIFT_TITLE: &str = "致 挚友";
    pub const GIFT_MUSIC_ID: &str = "giftsong_15s";
}

#[cfg(not(feature = "edition-friend"))]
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
        g.music_id = "zen_mist_15s".into();
        assert!(!adopt_gift_defaults(&mut g));
        assert_eq!(g.music_id, "zen_mist_15s");
    }
}
