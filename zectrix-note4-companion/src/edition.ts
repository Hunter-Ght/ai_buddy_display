// Which build this is (see src-tauri/src/edition.rs): `VITE_EDITION=friend` makes 挚友's gift
// edition, whose card says 「致 挚友」 and opens to a song.
/// <reference types="vite/client" />

const FRIEND = import.meta.env.VITE_EDITION === "friend";

export const EDITION = {
  /** Preset chip and card title for the friend this build is for. */
  giftLabel: FRIEND ? "致挚友" : "致挚友",
  giftTitle: FRIEND ? "致 挚友" : "致 挚友",
  /** The gift card's default opening music. */
  giftMusicId: FRIEND ? "giftsong_15s" : "nebula_15s",
};
