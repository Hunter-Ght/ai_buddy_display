# Bundled fonts

All fonts in this folder are licensed under the SIL Open Font License 1.1 (OFL).

| File | Family | Source |
| --- | --- | --- |
| NotoSansCJKsc-Regular.otf / NotoSansCJKsc-Bold.otf | Noto Sans CJK SC | https://github.com/notofonts/noto-cjk |
| NotoSerifSC-Bold.otf | Noto Serif SC (Bold) | https://github.com/notofonts/noto-cjk |
| LXGWWenKai-Regular.ttf | LXGW WenKai (霞鹜文楷) | https://github.com/lxgw/LxgwWenKai |
| NotoSerifSC-Regular.otf | Noto Serif SC (Regular) | https://github.com/notofonts/noto-cjk |
| ZhuqueFangsong-Regular.ttf | Zhuque Fangsong (朱雀仿宋) | https://github.com/TrionesType/zhuque |
| EBGaramond-Regular.ttf / EBGaramond-Italic.ttf | EB Garamond | https://github.com/octaviopardo/EBGaramond12 |
| BodoniModa-Regular.ttf / BodoniModa-Italic.ttf / BodoniModaText-*.ttf | Bodoni Moda | https://github.com/indestructible-type/Bodoni |
| Inter-*.ttf / InterDisplay-ExtraLight.ttf | Inter | https://github.com/rsms/inter |
| NotoSansSC-Light.otf | Noto Sans SC Light | https://github.com/notofonts/noto-cjk |
| JetBrainsMono-Medium.ttf / JetBrainsMono-Bold.ttf | JetBrains Mono | https://github.com/JetBrains/JetBrainsMono |

Bodoni Moda and Inter files are static instances generated from the upstream variable fonts with
fontTools `varLib.instancer` (Bodoni Moda Text = opsz 11 / wght 500 for small sizes on e-ink).
`NotoSansSC-Light.otf`, `NotoSerifSC-Bold.otf`, `NotoSerifSC-Regular.otf`, `ZhuqueFangsong-Regular.ttf` and `LXGWWenKai-Regular.ttf` are subsets (ASCII + GB2312 + common
punctuation) created with fontTools `pyftsubset` to keep the app bundle small. Characters outside
the subset automatically fall back to Noto Sans CJK SC during rendering.

Full OFL text: https://openfontlicense.org/open-font-license-official-text/
