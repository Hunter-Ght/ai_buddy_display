// Which build this is (see src-tauri/src/edition.rs). A gift edition is built with its card
// title in `VITE_GIFT_TITLE` (from the git-ignored private/editions/<name>/edition.env); its
// opening music is the built-in track "edition_15s".
/// <reference types="vite/client" />

const GIFT_TITLE: string = import.meta.env.VITE_GIFT_TITLE || "";

export const EDITION = {
  /** Preset chip and card title for the person this build is for. */
  giftLabel: GIFT_TITLE ? GIFT_TITLE.replace(/\s+/g, "") : "致挚友",
  giftTitle: GIFT_TITLE || "致 挚友",
  /** The gift card's default opening music. */
  giftMusicId: GIFT_TITLE ? "edition_15s" : "nebula_15s",
};
