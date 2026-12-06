package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Typeface;

/**
 * Type for the designed layouts, bundled in the APK (SIL OFL, same files the Mac renders with).
 * Loaded once; any failure falls back to the system faces, so a page always draws.
 */
final class Fonts {
    /** 思源宋体 Bold (GB2312 subset): editorial headlines. */
    static Typeface serif = Typeface.create("serif", Typeface.BOLD);
    /** 霞鹜文楷: hand-lettered card faces. */
    static Typeface kai = Typeface.DEFAULT;
    /** Bodoni Moda: numerals and display Latin. */
    static Typeface bodoni = Typeface.create("serif", Typeface.NORMAL);
    static Typeface bodoniItalic = Typeface.create("serif", Typeface.ITALIC);
    /** Bodoni Moda Text: heavier hairlines, for anything under ~30 px. */
    static Typeface bodoniText = Typeface.create("serif", Typeface.NORMAL);
    static Typeface bodoniTextItalic = Typeface.create("serif", Typeface.ITALIC);
    /** JetBrains Mono: timing digits, labels. */
    static Typeface mono = Typeface.MONOSPACE;
    static Typeface monoBold = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD);
    /** 系统黑体 heavy weight (HYQiHei 75S on the LX04). */
    static final Typeface heavy = Typeface.create("sans-serif", Typeface.BOLD);

    private static boolean loaded;

    private Fonts() {
    }

    static synchronized void load(Context c) {
        if (loaded) {
            return;
        }
        loaded = true;
        serif = load(c, "fonts/NotoSerifSC-Bold.otf", serif);
        kai = load(c, "fonts/LXGWWenKai-Regular.ttf", kai);
        bodoni = load(c, "fonts/BodoniModa-Regular.ttf", bodoni);
        bodoniItalic = load(c, "fonts/BodoniModa-Italic.ttf", bodoniItalic);
        bodoniText = load(c, "fonts/BodoniModaText-Regular.ttf", bodoniText);
        bodoniTextItalic = load(c, "fonts/BodoniModaText-Italic.ttf", bodoniTextItalic);
        mono = load(c, "fonts/JetBrainsMono-Medium.ttf", mono);
        monoBold = load(c, "fonts/JetBrainsMono-Bold.ttf", monoBold);
    }

    private static Typeface load(Context c, String path, Typeface fallback) {
        try {
            return Typeface.createFromAsset(c.getAssets(), path);
        } catch (RuntimeException e) {
            android.util.Log.w("LX04Fonts", "font " + path + " unavailable: " + e);
            return fallback;
        }
    }
}
