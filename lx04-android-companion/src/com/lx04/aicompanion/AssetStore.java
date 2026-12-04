package com.lx04.aicompanion;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.util.LruCache;

import java.io.File;
import java.io.FileOutputStream;
import java.util.HashSet;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Character art cache. Files live on disk under {@code scene_assets/<rev>/} (rev = fingerprint
 * of the Mac's bundled art, so an art update replaces the cache) and decoded bitmaps stay in a
 * small LRU. Missing art is downloaded and decoded off the UI thread; {@code onLoaded} fires on
 * the main thread so pages can redraw.
 */
final class AssetStore {
    private static final String TAG = "LX04Assets";
    /** Decoded-bitmap budget. Each sticker is ~0.9 MB; patches are tiny. */
    private static final int MEMORY_BYTES = 14 * 1024 * 1024;

    interface Fetcher {
        byte[] fetch(String name);
    }

    private final File root;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService io = Executors.newSingleThreadExecutor();
    private final Set<String> pending = new HashSet<>();
    private final LruCache<String, Bitmap> memory = new LruCache<String, Bitmap>(MEMORY_BYTES) {
        @Override
        protected int sizeOf(String key, Bitmap value) {
            return value.getByteCount();
        }
    };
    private volatile File dir;
    private volatile Fetcher fetcher;
    private volatile Runnable onLoaded;

    AssetStore(Context context) {
        root = new File(context.getFilesDir(), "scene_assets");
        dir = new File(root, "default");
    }

    void setFetcher(Fetcher f) {
        fetcher = f;
    }

    void setOnLoaded(Runnable r) {
        onLoaded = r;
    }

    /** Switches to the cache for this art revision and removes older revisions. */
    synchronized void setRevision(String rev) {
        if (rev == null || rev.isEmpty()) {
            return;
        }
        File next = new File(root, rev.replaceAll("[^A-Za-z0-9_-]", ""));
        if (next.equals(dir)) {
            return;
        }
        dir = next;
        memory.evictAll();
        File[] old = root.listFiles();
        if (old != null) {
            for (File f : old) {
                if (!f.equals(next)) {
                    deleteTree(f);
                }
            }
        }
    }

    private File fileFor(String name) {
        return new File(dir, name.replace('/', '_'));
    }

    boolean hasFile(String name) {
        return fileFor(name).isFile();
    }

    /**
     * Makes sure the file is on disk without decoding it (so a later offline start still has
     * it). Returns true when it is there. Background thread only.
     */
    boolean ensureFile(String name) {
        File f = fileFor(name);
        if (f.isFile()) {
            return true;
        }
        Fetcher ft = fetcher;
        byte[] bytes = ft == null ? null : ft.fetch(name);
        return bytes != null && bytes.length > 0 && write(f, bytes);
    }

    /** Fetches every listed file in the background, one at a time, skipping ones on disk. */
    void prefetch(final java.util.List<String> names) {
        io.execute(new Runnable() {
            @Override
            public void run() {
                for (String n : names) {
                    try {
                        if (!ensureFile(n)) {
                            return; // link gone or too slow: try again with the next scene
                        }
                    } catch (Throwable t) {
                        return;
                    }
                }
            }
        });
    }

    /** Downloads (if needed) and decodes now. Call from a background thread only. */
    Bitmap loadBlocking(String name) {
        Bitmap cached = memory.get(name);
        if (cached != null) {
            return cached;
        }
        File f = fileFor(name);
        if (!f.isFile()) {
            Fetcher ft = fetcher;
            byte[] bytes = ft == null ? null : ft.fetch(name);
            if (bytes == null || bytes.length == 0 || !write(f, bytes)) {
                return null;
            }
        }
        BitmapFactory.Options o = new BitmapFactory.Options();
        o.inPreferredConfig = Bitmap.Config.ARGB_8888;
        Bitmap bmp = BitmapFactory.decodeFile(f.getAbsolutePath(), o);
        if (bmp == null) {
            // Corrupt download: drop it so the next request fetches again.
            f.delete();
            return null;
        }
        bmp.prepareToDraw();
        memory.put(name, bmp);
        return bmp;
    }

    /** Decoded bitmap if ready; otherwise schedules loading and returns null. Main thread. */
    Bitmap get(final String name) {
        if (name == null || name.isEmpty()) {
            return null;
        }
        Bitmap b = memory.get(name);
        if (b != null && !b.isRecycled()) {
            return b;
        }
        request(name);
        return null;
    }

    void request(final String name) {
        synchronized (pending) {
            if (!pending.add(name)) {
                return;
            }
        }
        io.execute(new Runnable() {
            @Override
            public void run() {
                Bitmap b = null;
                try {
                    b = loadBlocking(name);
                } catch (Throwable t) {
                    Log.w(TAG, "asset load failed " + name + ": " + t.getMessage());
                } finally {
                    synchronized (pending) {
                        pending.remove(name);
                    }
                }
                if (b != null) {
                    final Runnable cb = onLoaded;
                    if (cb != null) {
                        main.post(cb);
                    }
                }
            }
        });
    }

    private static boolean write(File target, byte[] bytes) {
        File parent = target.getParentFile();
        if (parent != null && !parent.isDirectory() && !parent.mkdirs()) {
            return false;
        }
        File tmp = new File(target.getAbsolutePath() + ".tmp");
        FileOutputStream out = null;
        try {
            out = new FileOutputStream(tmp);
            out.write(bytes);
            out.getFD().sync();
            out.close();
            out = null;
            return tmp.renameTo(target);
        } catch (Exception e) {
            return false;
        } finally {
            if (out != null) {
                try {
                    out.close();
                } catch (Exception ignored) {
                }
            }
            tmp.delete();
        }
    }

    private static void deleteTree(File f) {
        File[] kids = f.listFiles();
        if (kids != null) {
            for (File k : kids) {
                deleteTree(k);
            }
        }
        f.delete();
    }
}
