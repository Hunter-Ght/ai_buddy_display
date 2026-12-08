package com.lx04.aicompanion;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.RectF;
import android.util.Log;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.DataInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.BufferedInputStream;
import java.nio.charset.StandardCharsets;

/**
 * The animated parts of a gift card, as packed by the Mac (`/lx04/gift_layers`):
 * {@code LXGL}, version 1, u32 manifest length, manifest JSON, then a u32 length and a PNG per
 * manifest layer. Everything is in 800×480 screen pixels.
 */
final class GiftLayers {
    private static final String TAG = "LX04GiftLayers";
    private static final int MAX_BLOB = 4 * 1024 * 1024;

    /** One picture and where its top-left corner sits. */
    static final class Layer {
        final Bitmap bmp;
        final float x;
        final float y;

        Layer(Bitmap bmp, float x, float y) {
            this.bmp = bmp;
            this.x = x;
            this.y = y;
        }
    }

    Layer base, text, twine, tagFront, tagBack, cover, bow;

    float[] bulbX, bulbY;
    float starX, starY, starR;
    RectF tree;
    /** Bough tips: left x, right x, y. */
    float[][] boughs;
    float[] groundX, groundY;
    RectF[] lines;
    float knotX, knotY;
    RectF tag;
    float tagRot, tagRotCx, tagRotCy;
    RectF tagNote;
    float coverBowX, coverBowY, coverBowR;

    static GiftLayers load(File f) {
        if (f == null || !f.exists() || f.length() < 16) {
            return null;
        }
        GiftLayers g = new GiftLayers();
        DataInputStream in = null;
        try {
            in = new DataInputStream(new BufferedInputStream(new FileInputStream(f), 64 * 1024));
            byte[] magic = new byte[4];
            in.readFully(magic);
            if (magic[0] != 'L' || magic[1] != 'X' || magic[2] != 'G' || magic[3] != 'L') {
                return null;
            }
            if (in.readUnsignedByte() != 1) {
                return null;
            }
            int n = in.readInt();
            if (n <= 0 || n > 256 * 1024) {
                return null;
            }
            byte[] js = new byte[n];
            in.readFully(js);
            JSONObject m = new JSONObject(new String(js, StandardCharsets.UTF_8));
            JSONArray layers = m.getJSONArray("layers");
            for (int i = 0; i < layers.length(); i++) {
                JSONObject l = layers.getJSONObject(i);
                int len = in.readInt();
                if (len <= 0 || len > MAX_BLOB) {
                    g.recycle();
                    return null;
                }
                byte[] png = new byte[len];
                in.readFully(png);
                String name = l.optString("name");
                BitmapFactory.Options o = new BitmapFactory.Options();
                o.inScaled = false;
                // Full colour even for the opaque pictures: 16-bit bands the soft gradients.
                o.inPreferredConfig = Bitmap.Config.ARGB_8888;
                Bitmap b = BitmapFactory.decodeByteArray(png, 0, len, o);
                if (b == null) {
                    g.recycle();
                    return null;
                }
                Layer layer = new Layer(b, (float) l.optDouble("x", 0), (float) l.optDouble("y", 0));
                if ("base".equals(name)) g.base = layer;
                else if ("text".equals(name)) g.text = layer;
                else if ("twine".equals(name)) g.twine = layer;
                else if ("tag_front".equals(name)) g.tagFront = layer;
                else if ("tag_back".equals(name)) g.tagBack = layer;
                else if ("cover".equals(name)) g.cover = layer;
                else if ("bow".equals(name)) g.bow = layer;
                else b.recycle();
            }
            JSONObject a = m.getJSONObject("anchors");
            JSONArray bulbs = a.getJSONArray("bulbs");
            g.bulbX = new float[bulbs.length()];
            g.bulbY = new float[bulbs.length()];
            for (int i = 0; i < bulbs.length(); i++) {
                JSONArray p = bulbs.getJSONArray(i);
                g.bulbX[i] = (float) p.getDouble(0);
                g.bulbY[i] = (float) p.getDouble(1);
            }
            JSONArray star = a.getJSONArray("star");
            g.starX = (float) star.getDouble(0);
            g.starY = (float) star.getDouble(1);
            g.starR = (float) star.getDouble(2);
            g.tree = rect(a.getJSONObject("tree"));
            JSONArray boughs = a.getJSONArray("boughs");
            g.boughs = new float[boughs.length()][3];
            for (int i = 0; i < boughs.length(); i++) {
                JSONArray p = boughs.getJSONArray(i);
                for (int k = 0; k < 3; k++) {
                    g.boughs[i][k] = (float) p.getDouble(k);
                }
            }
            JSONArray ground = a.getJSONArray("ground");
            g.groundX = new float[ground.length()];
            g.groundY = new float[ground.length()];
            for (int i = 0; i < ground.length(); i++) {
                JSONArray p = ground.getJSONArray(i);
                g.groundX[i] = (float) p.getDouble(0);
                g.groundY[i] = (float) p.getDouble(1);
            }
            JSONArray lines = a.getJSONArray("lines");
            g.lines = new RectF[lines.length()];
            for (int i = 0; i < lines.length(); i++) {
                g.lines[i] = rect(lines.getJSONObject(i));
            }
            JSONArray knot = a.getJSONArray("knot");
            g.knotX = (float) knot.getDouble(0);
            g.knotY = (float) knot.getDouble(1);
            g.tag = rect(a.getJSONObject("tag"));
            g.tagRot = (float) a.optDouble("tag_rot", 0);
            JSONArray rc = a.getJSONArray("tag_rot_center");
            g.tagRotCx = (float) rc.getDouble(0);
            g.tagRotCy = (float) rc.getDouble(1);
            g.tagNote = rect(a.getJSONObject("tag_note"));
            JSONArray cb = a.getJSONArray("cover_bow");
            g.coverBowX = (float) cb.getDouble(0);
            g.coverBowY = (float) cb.getDouble(1);
            g.coverBowR = (float) cb.getDouble(2);
            if (g.base == null || g.text == null || g.twine == null || g.tagFront == null
                    || g.tagBack == null || g.cover == null || g.bow == null) {
                g.recycle();
                return null;
            }
            return g;
        } catch (Throwable e) {
            Log.w(TAG, "Gift layers unreadable: " + e);
            g.recycle();
            return null;
        } finally {
            if (in != null) {
                try {
                    in.close();
                } catch (Exception ignored) {
                }
            }
        }
    }

    private static RectF rect(JSONObject o) {
        float x = (float) o.optDouble("x", 0);
        float y = (float) o.optDouble("y", 0);
        return new RectF(x, y, x + (float) o.optDouble("w", 0), y + (float) o.optDouble("h", 0));
    }

    /** Height of the front snow bank at {@code x}. */
    float groundAt(float x) {
        if (groundX == null || groundX.length == 0) {
            return 430f;
        }
        if (x <= groundX[0]) {
            return groundY[0];
        }
        for (int i = 1; i < groundX.length; i++) {
            if (x <= groundX[i]) {
                float t = (x - groundX[i - 1]) / Math.max(1f, groundX[i] - groundX[i - 1]);
                return groundY[i - 1] + (groundY[i] - groundY[i - 1]) * t;
            }
        }
        return groundY[groundY.length - 1];
    }

    void recycle() {
        Layer[] all = {base, text, twine, tagFront, tagBack, cover, bow};
        for (Layer l : all) {
            if (l != null && l.bmp != null && !l.bmp.isRecycled()) {
                l.bmp.recycle();
            }
        }
        base = text = twine = tagFront = tagBack = cover = bow = null;
    }
}
