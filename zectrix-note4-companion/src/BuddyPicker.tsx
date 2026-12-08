// 伙伴 + 配色: chosen independently of the layout, so any layout can host any buddy.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Buddy, ColorScheme } from "./types";

export const BUDDY_OPTIONS: { id: Buddy; name: string; sub: string; sprite: string }[] = [
  { id: "lulu", name: "噜噜", sub: "元气小胖墩 · 顶橘子", sprite: "lulu.png" },
  { id: "doujie", name: "豆姐", sub: "盯屏确认样样稳", sprite: "doujie_waiting.png" },
  // 团子 (mochi) is hidden for now; its art stays.
  // { id: "mochi", name: "团子", sub: "奶牛猫 · 手帐线稿", sprite: "mochi_waiting.png" },
  { id: "capy", name: "水豚", sub: "佛系 · 情绪稳定", sprite: "capy_waiting.png" },
  { id: "clawd", name: "Clawd", sub: "Claude Code · 陶橘小伙伴", sprite: "clawd_idle.png" },
  { id: "codex", name: "Codex", sub: "Codex · 眨眼奶白云", sprite: "codex_idle.png" },
];

const SCHEMES: [ColorScheme, string, string][] = [
  ["auto", "自动", "白天浅色，夜里自动变深"],
  ["light", "浅色", "一直用明亮的浅色"],
  ["dark", "深色", "一直用深色"],
];

interface Props {
  buddy: Buddy;
  scheme: ColorScheme;
  onBuddy: (b: Buddy) => void;
  onScheme: (s: ColorScheme) => void;
}

export function BuddyPicker({ buddy, scheme, onBuddy, onScheme }: Props) {
  const [art, setArt] = useState<Record<string, string>>({});
  useEffect(() => {
    BUDDY_OPTIONS.forEach((b) =>
      invoke<string>("get_scene_asset", { name: b.sprite })
        .then((b64) => setArt((a) => ({ ...a, [b.id]: b64 })))
        .catch(() => undefined),
    );
  }, []);
  return (
    <div className="buddy-picker">
      <div className="buddy-row">
        {BUDDY_OPTIONS.map((b) => (
          <button
            key={b.id}
            className={`buddy-chip ${buddy === b.id ? "active" : ""}`}
            onClick={() => onBuddy(b.id)}
            title={b.sub}
          >
            <span className="buddy-avatar">
              {art[b.id] && (
                <img
                  className={b.id === "clawd" || b.id === "codex" ? "buddy-avatar-fit" : undefined}
                  src={`data:image/png;base64,${art[b.id]}`}
                  alt={b.name}
                />
              )}
            </span>
            <span className="buddy-name">{b.name}</span>
            <span className="buddy-sub">{b.sub}</span>
          </button>
        ))}
      </div>
      <div className="segmented-3">
        {SCHEMES.map(([id, title, sub]) => (
          <button
            key={id}
            className={`option-tile ${scheme === id ? "active" : ""}`}
            onClick={() => onScheme(id)}
          >
            <span className="option-tile-title">{title}</span>
            <span className="option-tile-sub">{sub}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
