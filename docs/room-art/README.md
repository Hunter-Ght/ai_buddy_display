# 伙伴小屋 · 生图提示词（交给 Codex）

音箱上的「伙伴小屋」现在由代码画成扁平插画，已经能用。下面 6 张图生成好后放进 Mac 的指定文件夹，音箱会自动换上，没生成的部分继续用代码画的版本。

## 交付方式

- 放到：`~/Library/Application Support/com.lx04.aicompanion/room/`
- 文件名必须完全一致（小写，PNG）：

| 文件名 | 尺寸 | 背景 | 用途 |
|---|---|---|---|
| `room_day.png` | 800×480 | 不透明 | 白天的房间 |
| `room_dusk.png` | 800×480 | 不透明 | 傍晚的房间 |
| `room_night.png` | 800×480 | 不透明 | 夜里的房间 |
| `gift_closed.png` | 320×296 | **透明** | 地上没拆的礼物 |
| `gift_open.png` | 320×296 | **透明** | 拆开的礼物 |
| `visitor.png` | 320×680 | **透明** | 门口举牌子的快递员 |

- 每张图不超过 8 MB。放进去以后不用重启，下一次画面刷新就会生效。

## 最重要：三张房间图必须对齐 `layout_guide.png`

音箱会在房间图**上面**用代码画这些会动的东西，位置是固定的：

- 钟（中心 450, 74）
- 电脑屏幕的内容（518–708, 178–270）
- 架子和额度罐子（560–770, 50–150）
- 开着的门和快递员（门框 34–156, 106–340）
- 伙伴本人（大约 272–438, 252–434）
- 底部一行说明文字（y 446–480）

所以请让 Codex **以 `layout_guide.png` 为底图做图生图 / 重绘**，保持每样东西的位置和大小不变，只提升画风和质感。

---

## 统一画风（每条提示词都带上）

```
Cozy flat vector illustration with soft gradients and subtle grain, like a premium
mobile game or Headspace-style illustration. Warm, friendly, slightly rounded shapes,
clean edges, gentle soft shadows. No text, no letters, no logos, no watermark,
no people or animals unless asked. Front-facing orthographic view of a small room,
like a dollhouse cutaway.
```

## 1. `room_day.png`（白天）

```
Repaint this layout guide image as a polished illustration. KEEP EXACTLY the same
composition, positions and sizes of every object: the door on the left (x 34-156),
the window with sky (x 192-368, y 44-220), the round wall clock (center 450,74,
radius 34) — paint the clock face WITHOUT hands, the long empty wooden shelf on the
right wall (x 560-770, y 112-120) with NOTHING on it, the desk on the right with a
computer monitor whose screen (x 518-708, y 178-270) is a plain dark navy rectangle
with no content, the potted plant at the far right, the round rug on the floor in the
middle, wooden floor below y 340.
Daytime: bright soft sunlight through the window, blue sky with a few clouds, warm
cream wall, honey-colored wooden floor, a light patch of sunlight on the floor.
Add small cozy details that do NOT overlap the areas above: a framed picture or two
small plants on the wall between the door and the window, a soft cushion near the rug,
a cable from the monitor. Leave the area around the rug (x 260-450, y 240-440) clear,
a character will stand there. Leave the bottom strip (y 446-480) calm and plain.
800x480 pixels.
```
（上面「统一画风」那段接在后面）

## 2. `room_dusk.png`（傍晚）

```
Same room, same exact composition as room_day.png (use it or the layout guide as the
base). Golden-hour dusk: orange-pink-purple sky with a low sun in the window, warm
amber light across the wall, long soft shadows, the wall slightly warmer and darker.
Clock face without hands, empty shelf, plain dark monitor screen, clear rug area.
800x480 pixels.
```

## 3. `room_night.png`（夜里）

```
Same room, same exact composition as room_day.png. Night: deep navy sky with a
crescent moon and a few stars in the window, the room dim in blue-violet tones, the
small desk lamp on the right end of the desk switched on, casting a warm yellow pool
of light on the desk and wall. Clock face without hands (still readable, light
colored), empty shelf, plain very dark monitor screen, clear rug area. Calm, sleepy,
cozy; not too dark — about 25-35% brightness overall.
800x480 pixels.
```

## 4. `gift_closed.png`（礼物盒，未拆）

```
A single cute gift box, front view, pink-red box with a bright yellow ribbon and a big
bow on top, slightly glossy, soft shadow only inside the object. Centered, filling
about 90% of the canvas, transparent background (PNG with alpha), nothing else.
320x296 pixels. Same flat vector style as the room.
```

## 5. `gift_open.png`（礼物盒，已拆）

```
The same gift box as gift_closed.png but opened: the lid tilted off to the upper
right, a few sparkles and small confetti bursting out of the box, warm glow from inside.
Same size, same position of the box, transparent background (PNG with alpha).
320x296 pixels.
```

## 6. `visitor.png`（门口的快递员）

```
A friendly delivery courier standing, front view, full body from head to feet:
round face, orange cap, blue uniform, both hands in front of the chest as if holding
a sign (do NOT draw the sign — the app draws it). Cheerful, cute, simple proportions
(big head, short body), flat vector style matching the room. Centered horizontally,
feet touching the bottom edge, transparent background (PNG with alpha).
320x680 pixels.
```

---

## 验收清单

- [ ] 三张房间图叠到 `layout_guide.png` 上，门、窗、钟、桌子、显示器、植物、地毯的位置基本重合
- [ ] 钟面没有指针，架子是空的，显示器屏幕是纯深色
- [ ] 画面里没有文字
- [ ] 礼物和快递员是透明背景 PNG，四周没有白边
- [ ] 文件名和尺寸跟上面的表格一致
