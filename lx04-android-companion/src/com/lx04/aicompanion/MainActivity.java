package com.lx04.aicompanion;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.AnimatorSet;
import android.animation.ObjectAnimator;
import android.app.Activity;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.StateListDrawable;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.Settings;
import android.text.InputType;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.GestureDetector;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.view.animation.DecelerateInterpolator;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.io.File;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Calendar;
import java.util.Date;
import java.util.List;
import java.util.Locale;

/**
 * Fullscreen landscape companion display for Xiaomi XiaoAi Touchscreen Speaker LX04 (800x480).
 * Ultra-lightweight pure-Java Android View hierarchy with strict RGB_565 bitmap lifecycle management.
 */
public final class MainActivity extends Activity implements SyncClient.Listener, LanDiscovery.Listener {
    private static final int BG_DARK = 0xFF0D1117;
    private static final int SURFACE_GLASS = 0xE6161B22;
    private static final int SURFACE_CARD = 0xFF1C2330;
    private static final int BORDER_SUBTLE = 0xFF30363D;
    private static final int TEXT_PRIMARY = 0xFFF0F6FC;
    private static final int TEXT_SECONDARY = 0xFF8B949E;
    private static final int TEXT_MUTED = 0xFF586069;
    private static final int ACCENT_CYAN = 0xFF58A6FF;
    private static final int ACCENT_GREEN = 0xFF3FB950;
    private static final int ACCENT_AMBER = 0xFFD29922;
    private static final int ACCENT_RED = 0xFFF85149;

    private static final long CROSSFADE_MS = 180L;
    private static final long DOCK_AUTO_HIDE_MS = 5000L;
    private static final long TOAST_HIDE_MS = 1400L;
    private static final float SWIPE_THRESHOLD_PX = 80f;

    private static final String[] CN_WEEKDAYS = {
            "星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"
    };

    private PrefsStore prefs;
    private ChimePlayer chimePlayer;
    private GiftAudioPlayer giftAudioPlayer;
    private LanDiscovery lanDiscovery;
    private SyncClient syncClient;

    private final Handler uiHandler = new Handler(Looper.getMainLooper());
    private float density = 1f;

    // Layer 1: Standby Clock
    private LinearLayout standbyContainer;
    private TextView clockTimeView;
    private TextView clockDateView;
    private LinearLayout standbyStatusPill;
    private View standbyStatusDot;
    private TextView standbyStatusText;
    private String lastClockText = "";
    private String lastDateText = "";

    // Layer 2: Dual-layer Crossfade Frame View
    private FrameLayout frameContainer;
    private ImageView frameViewA;
    private ImageView frameViewB;
    private Bitmap bitmapA;
    private Bitmap bitmapB;
    private boolean showingA = true;
    private boolean hasLiveFrame = false;
    private AnimatorSet currentCrossfade;

    // Layer 2b: Layered animated scene (new Mac versions); replaces the flat frame when present
    private ScenePager scenePager;
    private HeroPage heroPage;
    private FocusPage focusPage;
    private FlapPage flapPage;
    private TerminalPage terminalPage;
    private MetroPage metroPage;
    private BoardPage boardPage;
    private RoomPage roomPage;
    private GardenPage gardenPage;
    private CockpitPage cockpitPage;
    private LanesPage lanesPage;
    private BentoPage bentoPage;
    private HandPage handPage;
    private LensPage lensPage;
    private WeatherPage weatherPage;
    private NewsPage newsPage;
    private NightLamp nightLamp;
    /** 正在播放: the AirPlay receiver's page, over the tasks while music plays. */
    private NowPlayingView nowPlaying;
    private ApprovalView approvalView;
    /** Debug: a made-up request that stays until answered. */
    private Scene.Approval debugApproval;
    /** Night window + this long untouched: the bedside lamp takes over. */
    private static final long NIGHT_LAMP_IDLE_MS = 2L * 60L * 1000L;
    /** Debug: `--ez lamp true` shows the lamp now, whatever the hour. */
    private boolean debugLamp;
    private float userBrightness = -1f;
    /**
     * Developer preview of a speaker-drawn layout before the Mac sends it:
     * {@code adb shell am start -n com.lx04.aicompanion/.MainActivity --es hero flap}
     * ("" clears it). Not persisted.
     */
    private String debugHeroKind;
    private String currentHeroKind = "picture";
    private TodayPage todayPage;
    private QuotaPage quotaPage;
    private CompanionPage companionPage;
    private ImagePage imagePage;
    private Scene currentScene;
    private BleLink bleLink;
    private boolean sceneActive = false;
    /** How long a dropped link may come back before the screen switches to offline mode. */
    private static final long OFFLINE_GRACE_MS = 30000L;
    private boolean macAsleep;
    private final Runnable goOfflineTask = new Runnable() {
        @Override
        public void run() {
            showOfflineScene();
        }
    };

    // Layer 3: Gift Unboxing View
    private FrameLayout giftContainer;
    private ImageView giftImageView;
    private LinearLayout giftFallbackBox;
    private TextView giftFallbackTitle;
    private TextView giftFallbackSig;
    private TextView giftUnboxPill;
    private TextView giftAudioPill;
    /** The animated card (layered gifts); null-safe, hidden for single-picture cards. */
    private GiftStage giftStage;
    /** True while the animated card is still wrapped or opening: its controls wait. */
    private boolean giftStageIntro = false;
    /** When the present on screen was unwrapped (wall clock ms), 0 while still wrapped. */
    private long giftCoverOpenedAt = 0L;
    private Bitmap giftBitmap;
    private boolean giftVisible = false;
    private boolean giftReplayMode = false;
    private boolean giftRehearseMode = false;
    private boolean giftAudioPlaying = false;
    private boolean pendingUnboxNotify = false;
    private File rehearsalAudioFile = null;
    private int rehearsalAudioVolume = 0;

    // Layer 4: Touch Control Dock
    private LinearLayout controlDock;
    private Button dockBrightnessBtn;

    // Layer 5: Subtle Gesture Feedback Pill
    private TextView feedbackPill;

    // Layer 6: Connection / Pairing Overlay Drawer
    private FrameLayout drawerScrim;
    private TextView drawerStatusBadge;
    private TextView drawerInfoText;
    private LinearLayout drawerHostsList;
    private EditText drawerManualIpInput;
    private Button[] drawerBrightnessBtns;
    private Button drawerAutostartBtn;
    private Button drawerGiftReplayBtn;
    private Button drawerMiLoginBtn;

    // Connection & Discovery snapshot
    private SyncClient.ConnectionState connectionState = SyncClient.ConnectionState.STANDBY;
    private String activeTransport = "";
    private String activeHostName = "";
    private String activeHostIp = "";
    private List<LanDiscovery.DiscoveredHost> discoveredHosts = new ArrayList<>();

    // Touch Gesture Tracking
    private GestureDetector gestureDetector;
    private float touchDownX;
    private float touchDownY;
    private boolean swipeConsumed;

    private boolean isPaused = false;

    // ==================== Page sync with the Mac preview ====================
    // Whoever turned the page last wins and the other side follows. A turn the Mac asked for is
    // not reported back (no ping-pong), and while a finger is on the screen the Mac waits.
    private static final long PAGE_TOUCH_GUARD_MS = 2000L;
    /** Away from the main page this long without a touch: slide back to it. */
    private static final long PAGE_IDLE_HOME_MS = 3L * 60L * 1000L;
    /** A task newly needs you: return to the main page unless touched this recently. */
    private static final long PAGE_ATTENTION_QUIET_MS = 10000L;
    private String remotePageKey;
    private long remotePageAt;
    private long pageChangedAt = SystemClock.uptimeMillis();
    private boolean reportPageOnScene;
    private String lastSceneTheme;
    private String lastSceneState;

    private final Runnable clockTicker = new Runnable() {
        @Override
        public void run() {
            updateStandbyClock();
            checkPageIdle();
            checkNightLamp();
            uiHandler.postDelayed(this, 1000L);
        }
    };

    private final Runnable hideDockTask = new Runnable() {
        @Override
        public void run() {
            hideControlDock();
        }
    };

    private final Runnable hideFeedbackTask = new Runnable() {
        @Override
        public void run() {
            if (feedbackPill != null) {
                feedbackPill.animate().alpha(0f).setDuration(220L)
                        .withEndAction(new Runnable() {
                            @Override
                            public void run() {
                                feedbackPill.setVisibility(View.GONE);
                            }
                        }).start();
            }
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        readDebugHero(getIntent());
        density = getResources().getDisplayMetrics().density;

        prefs = new PrefsStore(this);
        chimePlayer = new ChimePlayer();
        giftAudioPlayer = new GiftAudioPlayer(this);
        lanDiscovery = new LanDiscovery(this, prefs, this);
        syncClient = new SyncClient(this, prefs, lanDiscovery, this);
        bleLink = new BleLink(this, new BleLink.Listener() {
            @Override
            public void onBleStateChanged(final BleLink.State state) {
                uiHandler.post(new Runnable() {
                    @Override
                    public void run() {
                        if (state == BleLink.State.LINKED && syncClient != null) {
                            syncClient.notifyDiscoveryUpdated();
                        }
                        refreshDrawerUi();
                    }
                });
            }
        });
        syncClient.setBleLink(bleLink);

        applyKeepAwakeFlag(prefs.isKeepAwake());
        applyScreenBrightness(prefs.getBrightness(), prefs.isNightDim());

        View root = buildRootLayout();
        setContentView(root);
        applyImmersiveFullscreen();

        setupTouchGestures(root);

        // Immediately display persisted Gift Card on launch/boot (even with ZERO Wi-Fi)
        // and auto-play the offline unboxing soundtrack 800ms after screen illumination.
        if (prefs.isGiftSealed()) {
            Bitmap savedGift = SyncClient.decodeRgb565File(prefs.getGiftCardFile());
            showGiftUnboxingScreen(prefs.getGiftTitle(), prefs.getGiftSignature(), savedGift, false, false, true, 800L);
        } else {
            updatePrimaryLayerVisibility();
        }

        updateStandbyClock();
        updateStandbyStatusPill();
        refreshDrawerUi();

        // Bring the buddy up from the kept scene straight away (behind the gift card if one is
        // showing); a live scene replaces it as soon as a computer connects.
        showOfflineScene();

        lanDiscovery.start();
        syncClient.start();
        AirPlayLink.start(this);
        try {
            bleLink.setDeviceId(prefs.getDeviceId());
            bleLink.start();
        } catch (Exception e) {
            // Bluetooth is optional; USB and Wi-Fi keep working without it.
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        isPaused = false;
        if (scenePager != null) {
            updatePrimaryLayerVisibility();
        }
        applyImmersiveFullscreen();
        applyKeepAwakeFlag(prefs.isKeepAwake());
        applyScreenBrightness(prefs.getBrightness(), prefs.isNightDim());
        uiHandler.removeCallbacks(clockTicker);
        uiHandler.post(clockTicker);
        updateStandbyStatusPill();
        refreshDrawerUi();
        if (syncClient != null) {
            syncClient.notifyDiscoveryUpdated();
        }
    }

    @Override
    protected void onPause() {
        super.onPause();
        isPaused = true;
        if (scenePager != null) {
            scenePager.setRunning(false);
        }
        uiHandler.removeCallbacks(clockTicker);
        if (giftAudioPlayer != null) {
            giftAudioPlayer.stopImmediately();
        }
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            applyImmersiveFullscreen();
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (drawerScrim != null && drawerScrim.getVisibility() == View.VISIBLE) {
            hidePairingDrawer();
            return;
        }
        if (controlDock != null && controlDock.getVisibility() == View.VISIBLE) {
            hideControlDock();
            return;
        }
        // On LX04, back returns to XiaoAi Home cleanly
        returnToXiaoAiHome();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        uiHandler.removeCallbacksAndMessages(null);
        cancelCrossfadeAnimation();
        if (syncClient != null) {
            syncClient.stop();
        }
        if (bleLink != null) {
            bleLink.stop();
        }
        if (lanDiscovery != null) {
            lanDiscovery.stop();
        }
        Sfx.shutdown();
        if (chimePlayer != null) {
            chimePlayer.release();
        }
        if (giftStage != null) {
            giftStage.stop();
        }
        if (giftAudioPlayer != null) {
            giftAudioPlayer.release();
        }
        recycleAllBitmaps();
    }

    // ==================== Layout Construction ====================

    private View buildRootLayout() {
        FrameLayout root = new FrameLayout(this);
        root.setLayoutParams(new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        root.setBackgroundColor(BG_DARK);

        // Layer 1: Standby Clock
        standbyContainer = buildStandbyClockView();
        root.addView(standbyContainer, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Layer 2: Dual-layer Crossfade Frame View
        frameContainer = new FrameLayout(this);
        frameContainer.setBackgroundColor(BG_DARK);
        frameContainer.setVisibility(View.GONE);

        frameViewA = new ImageView(this);
        frameViewA.setScaleType(ImageView.ScaleType.FIT_CENTER);
        frameViewA.setVisibility(View.GONE);
        frameContainer.addView(frameViewA, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        frameViewB = new ImageView(this);
        frameViewB.setScaleType(ImageView.ScaleType.FIT_CENTER);
        frameViewB.setVisibility(View.GONE);
        frameContainer.addView(frameViewB, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        root.addView(frameContainer, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Layer 2b: Animated scene pager
        scenePager = new ScenePager(this);
        scenePager.setVisibility(View.GONE);
        scenePager.setCallbacks(new ScenePager.Callbacks() {
            @Override
            public void onBackgroundTap() {
                if (!isDrawerOpen()) {
                    toggleControlDock();
                }
            }

            @Override
            public void onDoubleTap() {
                if (!isDrawerOpen()) {
                    requestStatusRefresh();
                }
            }

            @Override
            public void onVerticalSwipe(int direction) {
                if (direction > 0) {
                    triggerAction("next_theme", null, "切换风格");
                } else {
                    triggerAction("prev_theme", null, "上一风格");
                }
            }

            @Override
            public void onPageSettled(String key) {
                long now = SystemClock.uptimeMillis();
                pageChangedAt = now;
                boolean fromMac = key.equals(remotePageKey) && now - remotePageAt < 5000L;
                remotePageKey = null;
                if (!fromMac) {
                    reportPage(key);
                }
                updateApprovalInline();
            }

            @Override
            public void onPageAction(String action) {
                if ("local:connect".equals(action)) {
                    showPairingDrawer();
                    return;
                }
                if (action != null && action.startsWith("local:page:")) {
                    // A page asked to show another (e.g. hold a quota ring → the quota page).
                    String key = action.substring("local:page:".length());
                    if (scenePager != null) {
                        scenePager.goTo(key, true);
                    }
                    return;
                }
                if (action != null && action.startsWith("buddy:")) {
                    String id = action.substring(6);
                    if (currentScene != null) {
                        currentScene.buddy = id;
                    }
                    if (!syncClient.isConnected()) {
                        // Remember it, so it sticks offline and reaches the Mac on reconnect.
                        prefs.setOfflineBuddy(id);
                        return;
                    }
                }
                if (action != null && action.startsWith("approve:")) {
                    // Answered inside the layout: the overlay must not show it again.
                    String id = action.substring(8, Math.max(8, action.lastIndexOf(':')));
                    if (approvalView != null) {
                        approvalView.answeredElsewhere(id);
                    }
                    if (debugApproval != null && debugApproval.id.equals(id)) {
                        debugApproval = null;
                        if (currentScene != null) {
                            currentScene.approval = null;
                        }
                        return;
                    }
                }
                if (syncClient.isConnected()) {
                    syncClient.sendAction(action, null);
                }
            }

            @Override
            public void onLinkTap() {
                showPairingDrawer();
            }
        });
        root.addView(scenePager, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Layer 2c: AirPlay 正在播放 (above the tasks and the clock, under gifts and approvals)
        nowPlaying = new NowPlayingView(this, new NowPlayingView.Host() {
            @Override
            public void onNowPlayingMode(boolean expanded) {
                updateApprovalInline();
                updatePrimaryLayerVisibility();
            }
        });
        root.addView(nowPlaying, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Layer 3: Gift Unboxing View
        giftContainer = buildGiftUnboxingView();
        giftContainer.setVisibility(View.GONE);
        root.addView(giftContainer, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Layer 4: Touch Control Dock
        controlDock = buildControlDockView();
        controlDock.setVisibility(View.GONE);
        FrameLayout.LayoutParams dockLp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        dockLp.bottomMargin = dp(12);
        root.addView(controlDock, dockLp);

        // Layer 5: Feedback Pill
        feedbackPill = new TextView(this);
        feedbackPill.setTextColor(TEXT_PRIMARY);
        feedbackPill.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
        feedbackPill.setPadding(dp(18), dp(8), dp(18), dp(8));
        feedbackPill.setBackground(makeRoundedBg(0xD9161B22, BORDER_SUBTLE, dp(1), dp(20)));
        feedbackPill.setVisibility(View.GONE);
        FrameLayout.LayoutParams fbLp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        fbLp.topMargin = dp(14);
        root.addView(feedbackPill, fbLp);

        // Layer 5b: bedside night lamp (covers everything but the pairing drawer)
        nightLamp = new NightLamp(this, new NightLamp.Host() {
            @Override
            public void onLampDismissed() {
                debugLamp = false;
                restoreLampBrightness();
                updatePrimaryLayerVisibility();
            }
        });
        root.addView(nightLamp, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Layer 5c: a permission request waiting for 允许 / 拒绝 (above everything, even the lamp)
        approvalView = new ApprovalView(this, new ApprovalView.Host() {
            @Override
            public void onApprovalAnswer(String id, boolean allow) {
                if (debugApproval != null && debugApproval.id.equals(id)) {
                    debugApproval = null;
                    return;
                }
                if (syncClient != null && syncClient.isConnected()) {
                    syncClient.sendAction("approve:" + id + ":" + (allow ? "allow" : "deny"), null);
                }
            }
        });
        root.addView(approvalView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Layer 6: Connection / Pairing Overlay Drawer
        drawerScrim = buildPairingDrawerView();
        drawerScrim.setVisibility(View.GONE);
        root.addView(drawerScrim, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        return root;
    }

    private LinearLayout buildStandbyClockView() {
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setGravity(Gravity.CENTER);
        box.setPadding(dp(24), dp(16), dp(24), dp(16));

        clockTimeView = new TextView(this);
        clockTimeView.setTextColor(TEXT_PRIMARY);
        clockTimeView.setTextSize(TypedValue.COMPLEX_UNIT_SP, 76);
        clockTimeView.setTypeface(Typeface.create("sans-serif-light", Typeface.NORMAL));
        clockTimeView.setIncludeFontPadding(false);
        clockTimeView.setLetterSpacing(0.04f);
        clockTimeView.setText("00:00");
        box.addView(clockTimeView, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        clockDateView = new TextView(this);
        clockDateView.setTextColor(TEXT_SECONDARY);
        clockDateView.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        clockDateView.setPadding(0, dp(4), 0, dp(16));
        box.addView(clockDateView, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        standbyStatusPill = new LinearLayout(this);
        standbyStatusPill.setOrientation(LinearLayout.HORIZONTAL);
        standbyStatusPill.setGravity(Gravity.CENTER_VERTICAL);
        standbyStatusPill.setPadding(dp(18), dp(10), dp(18), dp(10));
        standbyStatusPill.setBackground(makePressableBg(0xFF161B22, 0xFF212936, BORDER_SUBTLE, dp(1), dp(24)));
        standbyStatusPill.setClickable(true);
        standbyStatusPill.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                if (discoveredHosts.size() == 1 && connectionState != SyncClient.ConnectionState.CONNECTED) {
                    LanDiscovery.DiscoveredHost host = discoveredHosts.get(0);
                    showFeedback("正在连接 " + host.hostName + "...");
                    syncClient.connectToHost(host.ip, host.port, host.hostId, host.hostName, false);
                } else {
                    showPairingDrawer();
                }
            }
        });

        standbyStatusDot = new View(this);
        standbyStatusDot.setBackground(makeCircleBg(ACCENT_AMBER));
        LinearLayout.LayoutParams dotLp = new LinearLayout.LayoutParams(dp(9), dp(9));
        dotLp.rightMargin = dp(10);
        standbyStatusPill.addView(standbyStatusDot, dotLp);

        standbyStatusText = new TextView(this);
        standbyStatusText.setTextColor(TEXT_PRIMARY);
        standbyStatusText.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
        standbyStatusPill.addView(standbyStatusText, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        box.addView(standbyStatusPill, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        TextView hint = new TextView(this);
        hint.setText("轻触屏幕打开控制栏 · 左右滑动切页 · 上下滑动换风格");
        hint.setTextColor(TEXT_MUTED);
        hint.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        hint.setPadding(0, dp(16), 0, 0);
        box.addView(hint, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        return box;
    }

    private FrameLayout buildGiftUnboxingView() {
        FrameLayout container = new FrameLayout(this);
        container.setBackgroundColor(BG_DARK);

        giftImageView = new ImageView(this);
        giftImageView.setScaleType(ImageView.ScaleType.FIT_CENTER);
        container.addView(giftImageView, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Graceful fallback if gift_card.png isn't on disk yet
        giftFallbackBox = new LinearLayout(this);
        giftFallbackBox.setOrientation(LinearLayout.VERTICAL);
        giftFallbackBox.setGravity(Gravity.CENTER);
        giftFallbackBox.setPadding(dp(40), dp(24), dp(40), dp(24));
        giftFallbackBox.setVisibility(View.GONE);

        giftFallbackTitle = new TextView(this);
        giftFallbackTitle.setTextColor(TEXT_PRIMARY);
        giftFallbackTitle.setTextSize(TypedValue.COMPLEX_UNIT_SP, 28);
        giftFallbackTitle.setGravity(Gravity.CENTER);
        giftFallbackBox.addView(giftFallbackTitle);

        giftFallbackSig = new TextView(this);
        giftFallbackSig.setTextColor(TEXT_SECONDARY);
        giftFallbackSig.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        giftFallbackSig.setPadding(0, dp(14), 0, 0);
        giftFallbackSig.setGravity(Gravity.CENTER);
        giftFallbackBox.addView(giftFallbackSig);

        container.addView(giftFallbackBox, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        giftStage = new GiftStage(this);
        giftStage.setVisibility(View.GONE);
        container.addView(giftStage, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        // Compact bottom-center translucent pill so it never covers corner seals or text
        giftUnboxPill = new TextView(this);
        giftUnboxPill.setText("轻触拆封 · 配对我的 Mac");
        giftUnboxPill.setTextColor(TEXT_PRIMARY);
        giftUnboxPill.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f);
        giftUnboxPill.setPadding(dp(14), dp(6), dp(14), dp(6));
        giftUnboxPill.setBackground(makePressableBg(0xB8161B22, 0xE6263244, 0x70F0F6FC, dp(1), dp(18)));
        giftUnboxPill.setClickable(true);
        giftUnboxPill.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                handleUnboxPillTap();
            }
        });

        FrameLayout.LayoutParams pillLp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        pillLp.bottomMargin = dp(8);
        container.addView(giftUnboxPill, pillLp);

        // Subtle top-right audio control capsule (mute / replay), hidden when no gift audio is stored
        giftAudioPill = new TextView(this);
        giftAudioPill.setText("♪ 重听配乐");
        giftAudioPill.setTextColor(TEXT_PRIMARY);
        giftAudioPill.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11f);
        giftAudioPill.setPadding(dp(11), dp(5), dp(11), dp(5));
        giftAudioPill.setBackground(makePressableBg(0x9E161B22, 0xD9263244, 0x55F0F6FC, dp(1), dp(16)));
        giftAudioPill.setClickable(true);
        giftAudioPill.setVisibility(View.GONE);
        giftAudioPill.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                handleGiftAudioPillTap();
            }
        });
        FrameLayout.LayoutParams audioLp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.TOP | Gravity.END);
        audioLp.topMargin = dp(10);
        audioLp.rightMargin = dp(12);
        container.addView(giftAudioPill, audioLp);

        return container;
    }

    private LinearLayout buildControlDockView() {
        LinearLayout dock = new LinearLayout(this);
        dock.setOrientation(LinearLayout.HORIZONTAL);
        dock.setGravity(Gravity.CENTER_VERTICAL);
        dock.setPadding(dp(6), dp(6), dp(6), dp(6));
        dock.setBackground(makeRoundedBg(0xE6161B22, BORDER_SUBTLE, dp(1), dp(18)));
        dock.setClickable(true); // absorb touches on dock background

        dock.addView(makeDockButton("上一页", new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                resetDockAutoHide();
                triggerAction("prev_page", null, "上一页");
            }
        }));

        dock.addView(makeDockButton("刷新/已读", new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                resetDockAutoHide();
                requestStatusRefresh();
            }
        }));

        dock.addView(makeDockButton("下一页", new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                resetDockAutoHide();
                triggerAction("next_page", null, "下一页");
            }
        }));

        dock.addView(makeDockButton("换风格", new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                resetDockAutoHide();
                triggerAction("next_theme", null, "切换风格");
            }
        }));

        dockBrightnessBtn = makeDockButton("亮度", new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                resetDockAutoHide();
                cycleBrightness();
            }
        });
        dock.addView(dockBrightnessBtn);

        dock.addView(makeDockButton("连接/设置", new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                hideControlDock();
                showPairingDrawer();
            }
        }));

        dock.addView(makeDockButton("返回小爱", new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                hideControlDock();
                returnToXiaoAiHome();
            }
        }));

        return dock;
    }

    private Button makeDockButton(String label, View.OnClickListener listener) {
        Button btn = new Button(this);
        btn.setText(label);
        btn.setAllCaps(false);
        btn.setSingleLine(true);
        btn.setTextColor(TEXT_PRIMARY);
        btn.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f);
        btn.setPadding(dp(8), dp(6), dp(8), dp(6));
        btn.setMinWidth(0);
        btn.setMinimumWidth(0);
        btn.setMinHeight(dp(44));
        btn.setMinimumHeight(dp(44));
        btn.setBackground(makePressableBg(0xFF21262D, 0xFF303B4A, 0xFF363D47, dp(1), dp(11)));
        btn.setOnClickListener(listener);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.leftMargin = dp(3);
        lp.rightMargin = dp(3);
        btn.setLayoutParams(lp);
        return btn;
    }

    private FrameLayout buildPairingDrawerView() {
        FrameLayout scrim = new FrameLayout(this);
        scrim.setBackgroundColor(0xCC06090F);
        scrim.setClickable(true);
        scrim.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                hidePairingDrawer();
            }
        });

        LinearLayout panel = new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setPadding(dp(18), dp(14), dp(18), dp(14));
        panel.setBackground(makeRoundedBg(SURFACE_GLASS, BORDER_SUBTLE, dp(1), dp(18)));
        panel.setClickable(true); // prevent clicks inside panel from closing drawer

        FrameLayout.LayoutParams panelLp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
        panelLp.setMargins(dp(20), dp(14), dp(20), dp(14));
        scrim.addView(panel, panelLp);

        // Header row
        LinearLayout header = new LinearLayout(this);
        header.setOrientation(LinearLayout.HORIZONTAL);
        header.setGravity(Gravity.CENTER_VERTICAL);
        header.setPadding(0, 0, 0, dp(10));

        TextView title = new TextView(this);
        title.setText("连接与设置");
        title.setTextColor(TEXT_PRIMARY);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 19);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        header.addView(title);

        drawerStatusBadge = new TextView(this);
        drawerStatusBadge.setTextColor(TEXT_PRIMARY);
        drawerStatusBadge.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        drawerStatusBadge.setPadding(dp(10), dp(4), dp(10), dp(4));
        LinearLayout.LayoutParams badgeLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        badgeLp.leftMargin = dp(12);
        header.addView(drawerStatusBadge, badgeLp);

        View spacer = new View(this);
        header.addView(spacer, new LinearLayout.LayoutParams(0, 1, 1f));

        Button closeBtn = makeActionButton("关闭", 0xFF21262D, 0xFF30363D, TEXT_PRIMARY);
        closeBtn.setPadding(dp(18), dp(6), dp(18), dp(6));
        closeBtn.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                hidePairingDrawer();
            }
        });
        header.addView(closeBtn);
        panel.addView(header);

        // Scrollable two-column content for 800x480 landscape
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        panel.addView(scroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        LinearLayout columns = new LinearLayout(this);
        columns.setOrientation(LinearLayout.HORIZONTAL);
        columns.setBaselineAligned(false);
        scroll.addView(columns, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // ---- Left Column: Connection & LAN Pairing ----
        LinearLayout leftCol = new LinearLayout(this);
        leftCol.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams leftLp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1.15f);
        leftLp.rightMargin = dp(12);
        columns.addView(leftCol, leftLp);

        drawerInfoText = new TextView(this);
        drawerInfoText.setTextColor(TEXT_SECONDARY);
        drawerInfoText.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
        drawerInfoText.setLineSpacing(dp(3), 1f);
        drawerInfoText.setPadding(dp(12), dp(10), dp(12), dp(10));
        drawerInfoText.setBackground(makeRoundedBg(SURFACE_CARD, BORDER_SUBTLE, dp(1), dp(12)));
        leftCol.addView(drawerInfoText, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        TextView lanHeading = new TextView(this);
        lanHeading.setText("局域网发现的 Mac");
        lanHeading.setTextColor(TEXT_SECONDARY);
        lanHeading.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
        lanHeading.setPadding(0, dp(10), 0, dp(6));
        leftCol.addView(lanHeading);

        drawerHostsList = new LinearLayout(this);
        drawerHostsList.setOrientation(LinearLayout.VERTICAL);
        leftCol.addView(drawerHostsList, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        // Prominent "连接家里 Wi-Fi" button
        Button wifiBtn = makeActionButton("连接家里 Wi-Fi", 0xFF1F6FEB, 0xFF388BFD, TEXT_PRIMARY);
        wifiBtn.setTextSize(TypedValue.COMPLEX_UNIT_SP, 14);
        wifiBtn.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                openWifiSettings();
            }
        });
        LinearLayout.LayoutParams wifiLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(44));
        wifiLp.topMargin = dp(10);
        leftCol.addView(wifiBtn, wifiLp);

        // Manual IP fallback row
        LinearLayout manualRow = new LinearLayout(this);
        manualRow.setOrientation(LinearLayout.HORIZONTAL);
        manualRow.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout.LayoutParams manualRowLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        manualRowLp.topMargin = dp(10);

        drawerManualIpInput = new EditText(this);
        drawerManualIpInput.setHint("手动输入 Mac IP (如 192.168.1.8)");
        drawerManualIpInput.setHintTextColor(TEXT_MUTED);
        drawerManualIpInput.setTextColor(TEXT_PRIMARY);
        drawerManualIpInput.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        drawerManualIpInput.setSingleLine(true);
        drawerManualIpInput.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        drawerManualIpInput.setImeOptions(EditorInfo.IME_ACTION_DONE);
        drawerManualIpInput.setPadding(dp(12), dp(8), dp(12), dp(8));
        drawerManualIpInput.setBackground(makeRoundedBg(0xFF0D1117, BORDER_SUBTLE, dp(1), dp(10)));
        drawerManualIpInput.setText(prefs.getManualHostIp());
        LinearLayout.LayoutParams inputLp = new LinearLayout.LayoutParams(0, dp(42), 1f);
        inputLp.rightMargin = dp(8);
        manualRow.addView(drawerManualIpInput, inputLp);

        Button connectIpBtn = makeActionButton("连接", 0xFF238636, 0xFF2EA043, TEXT_PRIMARY);
        connectIpBtn.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                handleManualIpConnect();
            }
        });
        manualRow.addView(connectIpBtn, new LinearLayout.LayoutParams(dp(72), dp(42)));
        leftCol.addView(manualRow, manualRowLp);

        // ---- Right Column: Brightness & Device Controls ----
        LinearLayout rightCol = new LinearLayout(this);
        rightCol.setOrientation(LinearLayout.VERTICAL);
        columns.addView(rightCol, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 0.95f));

        TextView brightLabel = new TextView(this);
        brightLabel.setText("屏幕亮度快捷调节");
        brightLabel.setTextColor(TEXT_SECONDARY);
        brightLabel.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
        brightLabel.setPadding(0, 0, 0, dp(6));
        rightCol.addView(brightLabel);

        LinearLayout brightRow = new LinearLayout(this);
        brightRow.setOrientation(LinearLayout.HORIZONTAL);
        final int[] levels = {20, 50, 80, 100};
        drawerBrightnessBtns = new Button[levels.length];
        for (int i = 0; i < levels.length; i++) {
            final int lvl = levels[i];
            Button b = makeActionButton(lvl + "%", SURFACE_CARD, 0xFF2B3545, TEXT_PRIMARY);
            b.setOnClickListener(new View.OnClickListener() {
                @Override
                public void onClick(View v) {
                    setBrightnessLevel(lvl, true);
                }
            });
            LinearLayout.LayoutParams bLp = new LinearLayout.LayoutParams(0, dp(42), 1f);
            if (i > 0) bLp.leftMargin = dp(6);
            brightRow.addView(b, bLp);
            drawerBrightnessBtns[i] = b;
        }
        rightCol.addView(brightRow, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        drawerAutostartBtn = makeActionButton("开机自动启动：已开启", SURFACE_CARD, 0xFF2B3545, TEXT_PRIMARY);
        drawerAutostartBtn.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                boolean next = !prefs.isAutostartEnabled();
                prefs.setAutostartEnabled(next);
                refreshDrawerUi();
                showFeedback(next ? "已开启开机自启动" : "已关闭开机自启动");
            }
        });
        LinearLayout.LayoutParams autoLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(42));
        autoLp.topMargin = dp(10);
        rightCol.addView(drawerAutostartBtn, autoLp);

        Button unpairBtn = makeActionButton("解绑当前电脑", 0xFF2C1D20, 0xFF42272B, 0xFFFFA198);
        unpairBtn.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                syncClient.unpairAndDisconnect();
                drawerManualIpInput.setText("");
                hasLiveFrame = false;
                clearFrameBitmaps();
                refreshDrawerUi();
                updatePrimaryLayerVisibility();
                showFeedback("已解绑，可重新配对电脑");
            }
        });
        LinearLayout.LayoutParams unpairLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(42));
        unpairLp.topMargin = dp(10);
        rightCol.addView(unpairBtn, unpairLp);

        drawerGiftReplayBtn = makeActionButton("重温开箱贺卡", 0xFF2A2138, 0xFF3C2F52, 0xFFD2A8FF);
        drawerGiftReplayBtn.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                hidePairingDrawer();
                Bitmap bmp = SyncClient.decodeRgb565File(prefs.getGiftCardFile());
                showGiftUnboxingScreen(prefs.getGiftTitle(), prefs.getGiftSignature(), bmp, true, false, true, 450L);
            }
        });
        LinearLayout.LayoutParams giftLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(42));
        giftLp.topMargin = dp(10);
        rightCol.addView(drawerGiftReplayBtn, giftLp);

        Button homeBtn = makeActionButton("返回小爱桌面", 0xFF21262D, 0xFF30363D, TEXT_PRIMARY);
        homeBtn.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                hidePairingDrawer();
                returnToXiaoAiHome();
            }
        });
        LinearLayout.LayoutParams homeLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(42));
        homeLp.topMargin = dp(10);
        rightCol.addView(homeBtn, homeLp);

        // Shown only when nobody is signed in to Xiaomi (a speaker given as a present).
        drawerMiLoginBtn = makeActionButton("登录小米账号", 0xFF21262D, 0xFF30363D, 0xFFFFB37A);
        drawerMiLoginBtn.setVisibility(View.GONE);
        drawerMiLoginBtn.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                hidePairingDrawer();
                startXiaomiSignIn();
            }
        });
        LinearLayout.LayoutParams miLp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(42));
        miLp.topMargin = dp(10);
        rightCol.addView(drawerMiLoginBtn, miLp);

        return scrim;
    }

    private Button makeActionButton(String text, int normalColor, int pressedColor, int textColor) {
        Button btn = new Button(this);
        btn.setText(text);
        btn.setAllCaps(false);
        btn.setTextColor(textColor);
        btn.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f);
        btn.setPadding(dp(12), dp(6), dp(12), dp(6));
        btn.setMinWidth(0);
        btn.setMinimumWidth(0);
        btn.setMinHeight(dp(40));
        btn.setMinimumHeight(dp(40));
        btn.setBackground(makePressableBg(normalColor, pressedColor, BORDER_SUBTLE, dp(1), dp(10)));
        return btn;
    }

    // ==================== Touch Gestures ====================

    private void setupTouchGestures(View root) {
        gestureDetector = new GestureDetector(this, new GestureDetector.SimpleOnGestureListener() {
            @Override
            public boolean onDown(MotionEvent e) {
                return true;
            }

            @Override
            public boolean onDoubleTap(MotionEvent e) {
                if (!swipeConsumed && !isDrawerOpen()) {
                    requestStatusRefresh();
                    return true;
                }
                return false;
            }

            @Override
            public boolean onSingleTapConfirmed(MotionEvent e) {
                if (!swipeConsumed && !isDrawerOpen()) {
                    toggleControlDock();
                    return true;
                }
                return false;
            }
        });

        View.OnTouchListener displayTouchListener = new View.OnTouchListener() {
            @Override
            public boolean onTouch(View v, MotionEvent event) {
                if (isDrawerOpen()) {
                    return false;
                }
                int action = event.getActionMasked();
                if (action == MotionEvent.ACTION_DOWN) {
                    touchDownX = event.getRawX();
                    touchDownY = event.getRawY();
                    swipeConsumed = false;
                } else if (action == MotionEvent.ACTION_UP) {
                    float dx = event.getRawX() - touchDownX;
                    float dy = event.getRawY() - touchDownY;
                    float absDx = Math.abs(dx);
                    float absDy = Math.abs(dy);
                    if (absDx > SWIPE_THRESHOLD_PX && absDx > absDy * 1.15f) {
                        swipeConsumed = true;
                        cancelGestureDetector(event);
                        if (dx < 0) {
                            triggerAction("next_page", null, "下一页");
                        } else {
                            triggerAction("prev_page", null, "上一页");
                        }
                        return true;
                    } else if (absDy > SWIPE_THRESHOLD_PX && absDy > absDx * 1.15f) {
                        swipeConsumed = true;
                        cancelGestureDetector(event);
                        if (dy < 0) {
                            triggerAction("next_theme", null, "切换风格");
                        } else {
                            triggerAction("prev_theme", null, "上一风格");
                        }
                        return true;
                    }
                }
                return gestureDetector.onTouchEvent(event);
            }
        };

        standbyContainer.setOnTouchListener(displayTouchListener);
        frameContainer.setOnTouchListener(displayTouchListener);
        giftContainer.setOnTouchListener(displayTouchListener);
    }

    // ==================== SyncClient & LanDiscovery Callbacks ====================

    @Override
    public void onStateChanged(final SyncClient.ConnectionState state, final String transport,
                               final String hostName, final String hostIp) {
        uiHandler.post(new Runnable() {
            @Override
            public void run() {
                connectionState = state;
                activeTransport = transport == null ? "" : transport;
                activeHostName = hostName == null ? "" : hostName;
                activeHostIp = hostIp == null ? "" : hostIp;

                if (state == SyncClient.ConnectionState.CONNECTED) {
                    macAsleep = false;
                    // Back online: the Mac preview adopts the page shown here.
                    reportPageOnScene = true;
                    uiHandler.removeCallbacks(goOfflineTask);
                    if (pendingUnboxNotify) {
                        pendingUnboxNotify = false;
                        syncClient.sendAction("unbox_dismissed", null);
                    }
                    String picked = prefs.getOfflineBuddy();
                    if (picked != null) {
                        prefs.setOfflineBuddy(null);
                        syncClient.sendAction("buddy:" + picked, null);
                    }
                    if (currentScene != null && currentScene.offline) {
                        scenePager.setLink("已连上电脑 · 正在同步", true, false);
                    }
                } else {
                    onLinkLost(state == SyncClient.ConnectionState.SLEEPING);
                }

                updatePrimaryLayerVisibility();
                updateStandbyStatusPill();
                refreshDrawerUi();
            }
        });
    }

    @Override
    public void onFrameBitmap(final long seq, final Bitmap bitmap, final String page, final String theme) {
        uiHandler.post(new Runnable() {
            @Override
            public void run() {
                if (isFinishing() || isDestroyed()) {
                    safeRecycle(bitmap);
                    return;
                }
                if (giftVisible && !giftReplayMode && prefs.isGiftSealed()) {
                    safeRecycle(bitmap);
                    return;
                }
                hasLiveFrame = true;
                if (currentScene != null && currentScene.offline) {
                    clearScene();
                }
                if (!giftVisible) {
                    updatePrimaryLayerVisibility();
                }
                crossfadeToBitmap(bitmap);
            }
        });
    }

    @Override
    public void onConfigChanged(final int brightness, final boolean nightDim,
                                final String standbyMode, final boolean keepAwake) {
        uiHandler.post(new Runnable() {
            @Override
            public void run() {
                applyScreenBrightness(brightness, nightDim);
                applyKeepAwakeFlag(keepAwake);
                refreshDrawerUi();
            }
        });
    }

    @Override
    public void onGiftSealed(final String title, final String signature, final Bitmap bmp, final boolean hasAudio) {
        uiHandler.post(new Runnable() {
            @Override
            public void run() {
                if (isFinishing() || isDestroyed()) {
                    safeRecycle(bmp);
                    return;
                }
                hideControlDock();
                hidePairingDrawer();
                showGiftUnboxingScreen(title, signature, bmp, false, false, false, 0L);
                showFeedback(hasAudio ? "贺卡与 15s 开箱音乐已离线封存，拔电送出即可" : "开箱贺卡已离线封存，拔电送出即可");
                refreshDrawerUi();
            }
        });
    }

    @Override
    public void onGiftRehearse(final String title, final String signature, final Bitmap bmp,
                               final File rehearsalAudio, final int volume) {
        uiHandler.post(new Runnable() {
            @Override
            public void run() {
                if (isFinishing() || isDestroyed()) {
                    safeRecycle(bmp);
                    return;
                }
                hideControlDock();
                hidePairingDrawer();
                final boolean hasAudio = rehearsalAudio != null && volume > 0;
                rehearsalAudioFile = hasAudio ? rehearsalAudio : null;
                rehearsalAudioVolume = volume;
                showGiftUnboxingScreen(title, signature, bmp, true, true, hasAudio, 800L);
                if (hasAudio) {
                    showFeedback("真机开箱试演（音量 " + volume + "%）");
                } else {
                    showFeedback("真机开箱试演（静音模式）");
                }
            }
        });
    }

    @Override
    public void onGiftCleared() {
        uiHandler.post(new Runnable() {
            @Override
            public void run() {
                exitGiftScreen();
                refreshDrawerUi();
            }
        });
    }

    @Override
    public void onSleep(final String reason) {
        uiHandler.post(new Runnable() {
            @Override
            public void run() {
                connectionState = SyncClient.ConnectionState.SLEEPING;
                onLinkLost(true);
                updatePrimaryLayerVisibility();
                updateStandbyStatusPill();
                refreshDrawerUi();
            }
        });
    }

    @Override
    public void onPage(final String key) {
        uiHandler.post(new Runnable() {
            @Override
            public void run() {
                showRemotePage(key);
            }
        });
    }

    /** The Mac preview was turned: turn here too, unless a finger is on the screen right now. */
    private void showRemotePage(String key) {
        if (!sceneActive || scenePager == null || giftVisible || prefs.isGiftSealed()
                || currentScene == null || currentScene.offline) {
            return;
        }
        String cur = scenePager.currentKey();
        if (key.equals(cur)) {
            return;
        }
        if (SystemClock.uptimeMillis() - ScenePage.lastTouchAt < PAGE_TOUCH_GUARD_MS) {
            reportPage(cur); // being used here: the Mac follows this side instead
            return;
        }
        remotePageKey = key;
        remotePageAt = SystemClock.uptimeMillis();
        scenePager.goTo(key, true);
    }

    /** Layouts that answer requests in their main card keep the full-screen overlay away. */
    private void updateApprovalInline() {
        if (approvalView == null || scenePager == null) {
            return;
        }
        boolean music = nowPlaying != null && nowPlaying.isExpanded();
        approvalView.setDeferred(!music && "hero".equals(scenePager.currentKey())
                && scenePager.current() instanceof DeckPage);
    }

    private void reportPage(String key) {
        if (syncClient != null && syncClient.isConnected() && !prefs.isGiftSealed()
                && currentScene != null && !currentScene.offline && !TextUtils.isEmpty(key)) {
            syncClient.sendAction("page:" + key, null);
        }
    }

    private void goHomePage() {
        if (sceneActive && scenePager != null && !"hero".equals(scenePager.currentKey())) {
            scenePager.goTo("hero", true);
        }
    }

    /** After a new scene: back to the main page when the layout changed or a task needs you. */
    private void followScene(Scene scene) {
        if (scene.offline) {
            return;
        }
        String state = scene.status != null && scene.status.state != null ? scene.status.state : "idle";
        boolean themeChanged = lastSceneTheme != null && !lastSceneTheme.equals(scene.theme);
        boolean needsYou = lastSceneState != null && !state.equals(lastSceneState)
                && ("waiting".equals(state) || "error".equals(state));
        long quiet = SystemClock.uptimeMillis() - ScenePage.lastTouchAt;
        if (reportPageOnScene) {
            reportPageOnScene = false;
            reportPage(scenePager.currentKey());
        }
        if (themeChanged || (needsYou && quiet > PAGE_ATTENTION_QUIET_MS)) {
            goHomePage();
        }
        lastSceneTheme = scene.theme;
        lastSceneState = state;
    }

    /** Night window and a quiet room: dim everything to the bedside lamp; daylight ends it. */
    private void checkNightLamp() {
        if (nightLamp == null) {
            return;
        }
        boolean want = false;
        if (sceneActive && currentScene != null && !isPaused && !giftVisible
                && (drawerScrim == null || drawerScrim.getVisibility() != View.VISIBLE)) {
            long quiet = SystemClock.uptimeMillis() - ScenePage.lastTouchAt;
            want = debugLamp || (currentScene.isNight(SystemClock.elapsedRealtime())
                    && quiet > NIGHT_LAMP_IDLE_MS);
        }
        if (want && !nightLamp.isShowing()) {
            hideControlDock();
            nightLamp.show();
            // The page under the lamp stops drawing until it is uncovered.
            uiHandler.postDelayed(new Runnable() {
                @Override
                public void run() {
                    updatePrimaryLayerVisibility();
                }
            }, 1700L);
            try {
                WindowManager.LayoutParams lp = getWindow().getAttributes();
                userBrightness = lp.screenBrightness;
                lp.screenBrightness = 0.03f;
                getWindow().setAttributes(lp);
            } catch (Exception ignored) {
            }
        } else if (!want && nightLamp.isShowing()) {
            nightLamp.hide();
            restoreLampBrightness();
            updatePrimaryLayerVisibility();
        }
    }

    private void restoreLampBrightness() {
        if (userBrightness < 0f) {
            return;
        }
        try {
            WindowManager.LayoutParams lp = getWindow().getAttributes();
            lp.screenBrightness = userBrightness;
            getWindow().setAttributes(lp);
        } catch (Exception ignored) {
        }
        userBrightness = -1f;
    }

    /** Left on another page and nobody touched it for a while: slide back to the main page. */
    private void checkPageIdle() {
        if (!sceneActive || scenePager == null || isPaused || giftVisible) {
            return;
        }
        long now = SystemClock.uptimeMillis();
        if (now - ScenePage.lastTouchAt > PAGE_IDLE_HOME_MS && now - pageChangedAt > PAGE_IDLE_HOME_MS) {
            goHomePage();
        }
    }

    @Override
    public void onChime(final String kind, final int volume) {
        chimePlayer.play(kind, volume);
    }

    @Override
    public void onHostsUpdated(final List<LanDiscovery.DiscoveredHost> hosts) {
        uiHandler.post(new Runnable() {
            @Override
            public void run() {
                discoveredHosts = hosts != null ? new ArrayList<>(hosts) : new ArrayList<LanDiscovery.DiscoveredHost>();
                updateStandbyStatusPill();
                refreshDrawerUi();
                if (syncClient != null) {
                    syncClient.notifyDiscoveryUpdated();
                }
            }
        });
    }

    // ==================== Frame Crossfade & Strict Bitmap Lifecycle ====================

    private void crossfadeToBitmap(final Bitmap incoming) {
        if (incoming == null) {
            return;
        }
        cancelCrossfadeAnimation();

        final ImageView targetView = showingA ? frameViewB : frameViewA;
        final ImageView outgoingView = showingA ? frameViewA : frameViewB;
        final Bitmap staleTargetBmp = showingA ? bitmapB : bitmapA;
        final Bitmap outgoingBmp = showingA ? bitmapA : bitmapB;

        // Release any stale bitmap on target slot first
        targetView.setImageDrawable(null);
        safeRecycle(staleTargetBmp);

        if (showingA) {
            bitmapB = incoming;
        } else {
            bitmapA = incoming;
        }
        showingA = !showingA;

        targetView.setImageBitmap(incoming);
        targetView.setVisibility(View.VISIBLE);
        targetView.bringToFront();

        if (outgoingBmp == null || outgoingView.getVisibility() != View.VISIBLE) {
            targetView.setAlpha(1f);
            outgoingView.setVisibility(View.GONE);
            outgoingView.setImageDrawable(null);
            safeRecycle(outgoingBmp);
            clearOutgoingRef(!showingA);
            return;
        }

        targetView.setAlpha(0f);
        ObjectAnimator fadeIn = ObjectAnimator.ofFloat(targetView, View.ALPHA, 0f, 1f);
        ObjectAnimator fadeOut = ObjectAnimator.ofFloat(outgoingView, View.ALPHA, 1f, 0f);

        final boolean outgoingIsA = !showingA;
        AnimatorSet set = new AnimatorSet();
        set.setDuration(CROSSFADE_MS);
        set.setInterpolator(new DecelerateInterpolator());
        set.playTogether(fadeIn, fadeOut);
        set.addListener(new AnimatorListenerAdapter() {
            private boolean cleaned = false;

            private void finishCleanup() {
                if (cleaned) {
                    return;
                }
                cleaned = true;
                targetView.setAlpha(1f);
                outgoingView.setAlpha(0f);
                outgoingView.setVisibility(View.GONE);
                outgoingView.setImageDrawable(null);
                safeRecycle(outgoingBmp);
                clearOutgoingRef(outgoingIsA);
                if (currentCrossfade == set) {
                    currentCrossfade = null;
                }
            }

            @Override
            public void onAnimationEnd(Animator animation) {
                finishCleanup();
            }

            @Override
            public void onAnimationCancel(Animator animation) {
                finishCleanup();
            }
        });
        currentCrossfade = set;
        set.start();
    }

    private void clearOutgoingRef(boolean isA) {
        if (isA) {
            bitmapA = null;
        } else {
            bitmapB = null;
        }
    }

    private void cancelCrossfadeAnimation() {
        if (currentCrossfade != null) {
            AnimatorSet anim = currentCrossfade;
            currentCrossfade = null;
            anim.cancel();
        }
    }

    private void clearFrameBitmaps() {
        cancelCrossfadeAnimation();
        if (frameViewA != null) {
            frameViewA.setImageDrawable(null);
            frameViewA.setVisibility(View.GONE);
        }
        if (frameViewB != null) {
            frameViewB.setImageDrawable(null);
            frameViewB.setVisibility(View.GONE);
        }
        safeRecycle(bitmapA);
        safeRecycle(bitmapB);
        bitmapA = null;
        bitmapB = null;
    }

    private void recycleAllBitmaps() {
        clearFrameBitmaps();
        clearScene();
        if (giftImageView != null) {
            giftImageView.setImageDrawable(null);
        }
        safeRecycle(giftBitmap);
        giftBitmap = null;
    }

    private static void safeRecycle(Bitmap bmp) {
        if (bmp != null && !bmp.isRecycled()) {
            try {
                bmp.recycle();
            } catch (Exception ignored) {
            }
        }
    }

    // ==================== Gift Unboxing & Layer Visibility ====================

    private void showGiftUnboxingScreen(String title, String signature, Bitmap bmp,
                                        boolean replayMode, boolean rehearseMode,
                                        boolean autoPlayAudio, long audioDelayMs) {
        giftVisible = true;
        giftReplayMode = replayMode;
        giftRehearseMode = rehearseMode;

        giftImageView.setImageDrawable(null);
        safeRecycle(giftBitmap);
        giftBitmap = bmp;

        if (bmp != null) {
            giftImageView.setImageBitmap(bmp);
            giftImageView.setVisibility(View.VISIBLE);
            giftFallbackBox.setVisibility(View.GONE);
        } else {
            giftImageView.setVisibility(View.GONE);
            giftFallbackBox.setVisibility(View.VISIBLE);
            giftFallbackTitle.setText(TextUtils.isEmpty(title) ? "一份专属 AI 桌搭礼物" : title);
            giftFallbackSig.setText(TextUtils.isEmpty(signature) ? "轻触底部拆封并配对你的 Mac" : signature);
        }

        // Layered cards play on the stage: wrapped first, the music starts when it is opened.
        giftCoverOpenedAt = 0L;
        GiftLayers layers = GiftLayers.load(rehearseMode ? prefs.getRehearsalLayersFile() : prefs.getGiftLayersFile());
        if (layers != null) {
            giftImageView.setVisibility(View.GONE);
            giftFallbackBox.setVisibility(View.GONE);
            giftStageIntro = true;
            giftUnboxPill.setVisibility(View.GONE);
            giftStage.start(layers, giftStageListener);
            autoPlayAudio = false;
        } else {
            giftStageIntro = false;
            giftStage.stop();
            giftStage.setVisibility(View.GONE);
            giftUnboxPill.setAlpha(1f);
            giftUnboxPill.setVisibility(View.VISIBLE);
        }

        if (rehearseMode) {
            giftUnboxPill.setText("结束试演 · 返回看板");
        } else if (replayMode) {
            giftUnboxPill.setText("返回主界面");
        } else {
            giftUnboxPill.setText("轻触拆封 · 配对我的 Mac");
        }
        updatePrimaryLayerVisibility();

        if (giftAudioPlayer != null) {
            giftAudioPlayer.stopImmediately();
        }
        if (!rehearseMode) {
            rehearsalAudioFile = null;
        }
        boolean hasAudio = currentGiftAudioFile() != null && currentGiftAudioVolume() > 0;
        if (autoPlayAudio && hasAudio) {
            startGiftAudioPlayback(audioDelayMs);
        } else {
            giftAudioPlaying = false;
            updateGiftAudioPill();
        }
    }

    private final GiftStage.Listener giftStageListener = new GiftStage.Listener() {
        @Override
        public long onGiftOpened() {
            long now = System.currentTimeMillis();
            long stored = giftRehearseMode ? 0L : prefs.getGiftOpenedAt();
            giftCoverOpenedAt = stored > 0L ? stored : now;
            if (currentGiftAudioFile() != null && currentGiftAudioVolume() > 0) {
                startGiftAudioPlayback(0L);
            }
            return giftCoverOpenedAt;
        }

        @Override
        public void onGiftIntroDone() {
            giftStageIntro = false;
            if (!giftVisible) {
                return;
            }
            giftUnboxPill.setAlpha(0f);
            giftUnboxPill.setVisibility(View.VISIBLE);
            giftUnboxPill.animate().alpha(1f).setDuration(700L).start();
            updateGiftAudioPill();
        }
    };

    private void startGiftAudioPlayback(long delayMs) {
        File audioFile = currentGiftAudioFile();
        if (giftAudioPlayer == null || audioFile == null) {
            giftAudioPlaying = false;
            updateGiftAudioPill();
            return;
        }
        int vol = currentGiftAudioVolume();
        if (vol <= 0) {
            vol = 55;
        }
        giftAudioPlayer.playDelayed(audioFile, vol, delayMs, new GiftAudioPlayer.StateListener() {
            @Override
            public void onAudioPlayingChanged(boolean playing) {
                giftAudioPlaying = playing;
                updateGiftAudioPill();
            }
        });
    }

    /** Audio for the gift screen currently shown: rehearsal cache while rehearsing, else the sealed gift's. */
    private File currentGiftAudioFile() {
        if (giftRehearseMode) {
            File f = rehearsalAudioFile;
            return (f != null && f.exists() && f.length() > 0) ? f : null;
        }
        return (prefs != null && prefs.hasGiftAudioFile()) ? prefs.getGiftAudioFile() : null;
    }

    private int currentGiftAudioVolume() {
        if (giftRehearseMode) {
            return rehearsalAudioVolume;
        }
        return prefs != null ? prefs.getGiftAudioVolume() : 0;
    }

    private void handleGiftAudioPillTap() {
        if (giftAudioPlayer == null || currentGiftAudioFile() == null) {
            updateGiftAudioPill();
            return;
        }
        if (giftAudioPlaying || giftAudioPlayer.isPlayingOrPending()) {
            giftAudioPlayer.fadeOutAndStop(350L);
            giftAudioPlaying = false;
            updateGiftAudioPill();
        } else {
            startGiftAudioPlayback(0L);
        }
    }

    private void updateGiftAudioPill() {
        if (giftAudioPill == null) {
            return;
        }
        boolean hasAudio = currentGiftAudioFile() != null && currentGiftAudioVolume() > 0;
        if (!giftVisible || !hasAudio || giftStageIntro) {
            giftAudioPill.setVisibility(View.GONE);
            return;
        }
        giftAudioPill.setVisibility(View.VISIBLE);
        giftAudioPill.setText(giftAudioPlaying ? "♪ 播放中 · 轻触静音" : "♪ 重听配乐");
    }

    private void handleUnboxPillTap() {
        if (giftAudioPlayer != null) {
            giftAudioPlayer.fadeOutAndStop(600L);
        }
        if (giftReplayMode || giftRehearseMode) {
            exitGiftScreen();
            return;
        }
        // Unbox sealed gift card: exit sealed lock while keeping gift_card.png & gift_audio for replay.
        // This is the real unboxing, so it fixes the date the tag's stamp shows from now on.
        if (prefs.getGiftOpenedAt() <= 0L) {
            prefs.setGiftOpenedAt(giftCoverOpenedAt > 0L ? giftCoverOpenedAt : System.currentTimeMillis());
        }
        prefs.setGiftSealed(false);
        pendingUnboxNotify = true;
        if (syncClient.isConnected()) {
            pendingUnboxNotify = false;
            syncClient.sendAction("unbox_dismissed", null);
            syncClient.requestImmediateFrameRefresh();
        }
        exitGiftScreen();
        showPairingDrawer();
    }

    private void exitGiftScreen() {
        giftVisible = false;
        giftStageIntro = false;
        if (giftStage != null) {
            giftStage.stop();
            giftStage.setVisibility(View.GONE);
        }
        if (giftUnboxPill != null) {
            giftUnboxPill.animate().cancel();
            giftUnboxPill.setAlpha(1f);
            giftUnboxPill.setVisibility(View.VISIBLE);
        }
        giftReplayMode = false;
        giftRehearseMode = false;
        rehearsalAudioFile = null;
        giftAudioPlaying = false;
        if (giftAudioPlayer != null) {
            giftAudioPlayer.fadeOutAndStop(600L);
        }
        updateGiftAudioPill();
        if (giftImageView != null) {
            giftImageView.setImageDrawable(null);
        }
        safeRecycle(giftBitmap);
        giftBitmap = null;
        updatePrimaryLayerVisibility();
    }

    private void updatePrimaryLayerVisibility() {
        if (giftVisible) {
            giftContainer.setVisibility(View.VISIBLE);
            frameContainer.setVisibility(View.GONE);
            standbyContainer.setVisibility(View.GONE);
        } else if (sceneActive) {
            giftContainer.setVisibility(View.GONE);
            frameContainer.setVisibility(View.GONE);
            standbyContainer.setVisibility(View.GONE);
            // Under a fully faded-in night lamp the pages need not draw at all.
            scenePager.setVisibility(nightLamp != null && nightLamp.isCovering() ? View.INVISIBLE : View.VISIBLE);
        } else if (connectionState == SyncClient.ConnectionState.CONNECTED && hasLiveFrame) {
            giftContainer.setVisibility(View.GONE);
            frameContainer.setVisibility(View.VISIBLE);
            standbyContainer.setVisibility(View.GONE);
        } else {
            giftContainer.setVisibility(View.GONE);
            frameContainer.setVisibility(View.GONE);
            standbyContainer.setVisibility(View.VISIBLE);
        }
        boolean pagerOn = sceneActive && !giftVisible;
        if (!pagerOn) {
            scenePager.setVisibility(View.GONE);
        }
        // 正在播放 or the faded-in night lamp covers the whole screen: the pages under it stop
        // their frame loops (hidden pages still asking for frames kept the window at ~56 fps).
        boolean covered = !giftVisible && ((nowPlaying != null && nowPlaying.isExpanded())
                || (nightLamp != null && nightLamp.isCovering()));
        if (covered && pagerOn) {
            scenePager.setVisibility(View.INVISIBLE);
        }
        scenePager.setRunning(pagerOn && !isPaused && !covered);
    }

    // ==================== Layered Scene ====================

    @Override
    public void onScene(final Scene scene, final Bitmap hero, final Bitmap gallery) {
        uiHandler.post(new Runnable() {
            @Override
            public void run() {
                if (isFinishing() || isDestroyed()
                        || (giftVisible && !giftReplayMode && prefs.isGiftSealed())) {
                    safeRecycle(hero);
                    safeRecycle(gallery);
                    return;
                }
                applyScene(scene, hero, gallery);
            }
        });
    }

    private void applyScene(Scene scene, Bitmap hero, Bitmap gallery) {
        if (heroPage == null) {
            AssetStore store = syncClient.assets();
            heroPage = new HeroPage(this, store);
            focusPage = new FocusPage(this, store);
            flapPage = new FlapPage(this, store);
            terminalPage = new TerminalPage(this, store);
            metroPage = new MetroPage(this, store);
            boardPage = new BoardPage(this, store);
            roomPage = new RoomPage(this, store);
            gardenPage = new GardenPage(this, store);
            cockpitPage = new CockpitPage(this, store);
            lanesPage = new LanesPage(this, store);
            bentoPage = new BentoPage(this, store);
            handPage = new HandPage(this, store);
            lensPage = new LensPage(this, store);
            weatherPage = new WeatherPage(this, store);
            newsPage = new NewsPage(this, store);
            todayPage = new TodayPage(this, store);
            quotaPage = new QuotaPage(this, store);
            companionPage = new CompanionPage(this, store);
            imagePage = new ImagePage(this, store);
            store.setOnLoaded(new Runnable() {
                @Override
                public void run() {
                    ScenePage cur = scenePager.current();
                    if (cur != null) {
                        cur.invalidate();
                    }
                }
            });
        }
        boolean first = currentScene == null;
        if (hero != null) {
            heroPage.setHeroBitmap(hero);
        }
        if (gallery != null) {
            imagePage.setImage(gallery);
        }
        if (!heroPage.hasHero()) {
            // UI lost the picture (e.g. after sleep): ask for it again with the next scene.
            syncClient.resetSceneCache();
        }

        if (!scene.offline) {
            uiHandler.removeCallbacks(goOfflineTask);
            scenePager.setLink(null, false, false);
        }
        currentHeroKind = debugHeroKind != null ? debugHeroKind : scene.heroKind;
        List<String> keys = new ArrayList<>();
        List<ScenePage> pages = new ArrayList<>();
        for (String k : scene.pages) {
            ScenePage p = pageFor(k);
            if (p != null && !keys.contains(k)) {
                keys.add(k);
                pages.add(p);
            }
        }
        if (keys.isEmpty()) {
            keys.add("hero");
            pages.add(pageFor("hero"));
        }
        if (scene.approval == null && debugApproval != null) {
            scene.approval = debugApproval;
        }
        for (ScenePage p : pages) {
            p.bind(scene, !first);
        }
        scenePager.setPages(keys, pages);
        currentScene = scene;
        if (nowPlaying != null) {
            nowPlaying.setScene(scene);
        }
        if (nightLamp != null) {
            nightLamp.bind(scene);
        }
        if (approvalView != null) {
            if (scene.approval == null && debugApproval != null) {
                scene.approval = debugApproval;
            }
            updateApprovalInline();
            approvalView.bind(scene);
            if (scene.approval != null) {
                // Someone needs an answer: wake from the lamp and stay awake meanwhile.
                ScenePage.lastTouchAt = SystemClock.uptimeMillis();
                debugLamp = false;
                checkNightLamp();
            }
        }
        followScene(scene);

        if (!sceneActive) {
            sceneActive = true;
            // The flat frame is no longer shown; free it.
            clearFrameBitmaps();
            ScenePage cur = scenePager.current();
            if (cur != null) {
                cur.onEnter();
            }
        }
        hasLiveFrame = true;
        if (!giftVisible) {
            updatePrimaryLayerVisibility();
        }
    }

    private ScenePage pageFor(String key) {
        if ("hero".equals(key)) {
            switch (currentHeroKind == null ? "" : currentHeroKind) {
                case "focus":
                    return focusPage;
                case "flap":
                    return flapPage;
                case "terminal":
                    return terminalPage;
                case "metro":
                    return metroPage;
                case "board":
                    return boardPage;
                case "room":
                    return roomPage;
                case "garden":
                    return gardenPage;
                case "cockpit":
                    return cockpitPage;
                case "lanes":
                    return lanesPage;
                case "bento":
                    return bentoPage;
                case "hand":
                    return handPage;
                case "lens":
                    return lensPage;
                case "weather":
                    return weatherPage;
                case "news":
                    return newsPage;
                default:
                    return heroPage;
            }
        } else if ("today".equals(key)) {
            return todayPage;
        } else if ("quota".equals(key)) {
            return quotaPage;
        } else if ("companion".equals(key)) {
            return companionPage;
        } else if ("gallery".equals(key)) {
            return imagePage;
        }
        return null;
    }

    /**
     * The computer went away. Keep what is on screen for a short while (most drops come back
     * within seconds), then switch to the offline scene; a sleeping Mac switches right away.
     */
    private void onLinkLost(boolean asleep) {
        if (currentScene != null && currentScene.offline && macAsleep == asleep) {
            return; // already showing it
        }
        macAsleep = asleep;
        if (hasLiveFrame && !sceneActive) {
            clearFrameBitmaps();
        }
        hasLiveFrame = false;
        uiHandler.removeCallbacks(goOfflineTask);
        if (currentScene != null && !currentScene.offline && !asleep) {
            scenePager.setLink("电脑断开了 · 正在重连", true, false);
            uiHandler.postDelayed(goOfflineTask, OFFLINE_GRACE_MS);
        } else {
            showOfflineScene();
        }
    }

    /**
     * Shows the buddy from the last scene the speaker kept. The buddy, its sounds and the clock
     * all keep working; Today / Quota are labelled with when they were last synced. Falls back
     * to the standby clock only if nothing was ever kept.
     */
    private void showOfflineScene() {
        uiHandler.removeCallbacks(goOfflineTask);
        if (connectionState == SyncClient.ConnectionState.CONNECTED || scenePager == null) {
            return;
        }
        long el = android.os.SystemClock.elapsedRealtime();
        String body = syncClient.readLastScene();
        Scene s = null;
        if (body != null) {
            try {
                s = Scene.parse(body, el);
            } catch (Exception e) {
                s = null;
            }
        }
        if (s == null || s.characters.isEmpty()) {
            if (currentScene != null) {
                clearScene();
            }
            updatePrimaryLayerVisibility();
            return;
        }
        long nowSec;
        if (currentScene != null) {
            nowSec = currentScene.nowSec(el);
        } else {
            // After a reboot: trust the speaker's clock unless it is clearly behind (no network
            // time yet), then carry on from when the data was kept.
            long wall = System.currentTimeMillis() / 1000L;
            nowSec = wall >= s.now - 120L ? wall : s.now;
        }
        boolean gift = prefs.isGiftSealed();
        s.goOffline(nowSec, el, gift, prefs.getOfflineBuddy());
        s.offlineNote = macAsleep ? "电脑睡着了" : "没连上电脑";
        syncClient.assets().setRevision(s.assetRev);
        applyScene(s, null, null);
        String when = s.syncedLabel(el);
        scenePager.setLink(gift ? "没连上电脑 · 轻触连接"
                : s.offlineNote + " · 数据截至 " + when, false, true);
    }

    private void clearScene() {
        sceneActive = false;
        currentScene = null;
        if (heroPage != null) {
            heroPage.release();
        }
        if (imagePage != null) {
            imagePage.release();
        }
        if (scenePager != null) {
            scenePager.setVisibility(View.GONE);
            scenePager.setRunning(false);
        }
    }

    // ==================== Standby Clock & UI Controls ====================

    private void updateStandbyClock() {
        if (clockTimeView == null || clockDateView == null) {
            return;
        }
        Date now = new Date();
        SimpleDateFormat timeFmt = new SimpleDateFormat("HH:mm", Locale.US);
        String timeStr = timeFmt.format(now);
        if (!timeStr.equals(lastClockText)) {
            lastClockText = timeStr;
            clockTimeView.setText(timeStr);
        }

        Calendar cal = Calendar.getInstance();
        int year = cal.get(Calendar.YEAR);
        int month = cal.get(Calendar.MONTH) + 1;
        int day = cal.get(Calendar.DAY_OF_MONTH);
        int dow = cal.get(Calendar.DAY_OF_WEEK) - 1;
        String weekday = (dow >= 0 && dow < CN_WEEKDAYS.length) ? CN_WEEKDAYS[dow] : "";
        String dateStr = String.format(Locale.CHINA, "%04d年%02d月%02d日 · %s", year, month, day, weekday);
        if (!dateStr.equals(lastDateText)) {
            lastDateText = dateStr;
            clockDateView.setText(dateStr);
        }
    }

    private void updateStandbyStatusPill() {
        if (standbyStatusText == null || standbyStatusDot == null) {
            return;
        }
        if (connectionState == SyncClient.ConnectionState.SLEEPING) {
            standbyStatusDot.setBackground(makeCircleBg(ACCENT_CYAN));
            standbyStatusText.setText("Mac 已休眠 · 等待唤醒");
            return;
        }
        if (connectionState == SyncClient.ConnectionState.CONNECTED) {
            standbyStatusDot.setBackground(makeCircleBg(ACCENT_GREEN));
            String mode = "usb".equals(activeTransport) ? "USB 直连"
                    : "ble".equals(activeTransport) ? "蓝牙" : "Wi-Fi";
            standbyStatusText.setText("已连接 " + activeHostName + " (" + mode + ") · 等待画面");
            return;
        }
        if (!discoveredHosts.isEmpty()) {
            standbyStatusDot.setBackground(makeCircleBg(ACCENT_CYAN));
            if (discoveredHosts.size() == 1) {
                standbyStatusText.setText("发现 " + discoveredHosts.get(0).hostName + " · 轻触连接");
            } else {
                standbyStatusText.setText("发现 " + discoveredHosts.size() + " 台 Mac · 轻触选择连接");
            }
            return;
        }
        String ip = NetworkUtils.getLocalIpv4(this);
        standbyStatusDot.setBackground(makeCircleBg(ACCENT_AMBER));
        if (!TextUtils.isEmpty(ip)) {
            standbyStatusText.setText("等待 Mac 连接 · 本机 IP " + ip);
        } else {
            standbyStatusText.setText("等待 Mac 连接 · 轻触连接 Wi-Fi");
        }
    }

    private void toggleControlDock() {
        if (controlDock.getVisibility() == View.VISIBLE) {
            hideControlDock();
        } else {
            showControlDock();
        }
    }

    private void showControlDock() {
        updateDockBrightnessLabel();
        controlDock.setVisibility(View.VISIBLE);
        controlDock.setAlpha(0f);
        controlDock.animate().alpha(1f).setDuration(160L).start();
        resetDockAutoHide();
    }

    private void hideControlDock() {
        uiHandler.removeCallbacks(hideDockTask);
        if (controlDock != null && controlDock.getVisibility() == View.VISIBLE) {
            controlDock.animate().alpha(0f).setDuration(160L)
                    .withEndAction(new Runnable() {
                        @Override
                        public void run() {
                            controlDock.setVisibility(View.GONE);
                        }
                    }).start();
        }
    }

    private void resetDockAutoHide() {
        uiHandler.removeCallbacks(hideDockTask);
        uiHandler.postDelayed(hideDockTask, DOCK_AUTO_HIDE_MS);
    }

    private void updateDockBrightnessLabel() {
        if (dockBrightnessBtn != null) {
            dockBrightnessBtn.setText("亮度 " + prefs.getBrightness() + "%");
        }
    }

    private void cycleBrightness() {
        int cur = prefs.getBrightness();
        int next;
        if (cur < 35) {
            next = 50;
        } else if (cur < 65) {
            next = 80;
        } else if (cur < 90) {
            next = 100;
        } else {
            next = 20;
        }
        setBrightnessLevel(next, true);
    }

    private void setBrightnessLevel(int level, boolean notifyHost) {
        prefs.setBrightness(level);
        prefs.setNightDim(false);
        applyScreenBrightness(level, false);
        updateDockBrightnessLabel();
        refreshDrawerUi();
        showFeedback("屏幕亮度 " + level + "%");
        if (notifyHost && syncClient.isConnected()) {
            syncClient.sendAction("brightness", level);
        }
    }

    private boolean refreshRequestPending;

    private void requestStatusRefresh() {
        if (refreshRequestPending) {
            return;
        }
        if (!syncClient.isConnected()) {
            showFeedback("未连接 Mac · 轻触设置配对");
            return;
        }
        refreshRequestPending = true;
        showFeedback("正在请求刷新…");
        syncClient.sendAction("confirm", null, sent -> uiHandler.post(() -> {
            refreshRequestPending = false;
            if (!isFinishing() && !isDestroyed()) {
                showFeedback(sent ? "已发送刷新请求" : "刷新请求失败 · 请重试");
            }
        }));
    }

    private void triggerAction(String action, Integer value, String label) {
        if (syncClient.isConnected()) {
            syncClient.sendAction(action, value);
            showFeedback(label);
        } else {
            showFeedback("未连接 Mac · 轻触设置配对");
        }
    }

    private void showFeedback(String msg) {
        if (feedbackPill == null || TextUtils.isEmpty(msg)) {
            return;
        }
        uiHandler.removeCallbacks(hideFeedbackTask);
        feedbackPill.setText(msg);
        feedbackPill.setVisibility(View.VISIBLE);
        feedbackPill.setAlpha(1f);
        uiHandler.postDelayed(hideFeedbackTask, TOAST_HIDE_MS);
    }

    // ==================== Pairing Overlay Drawer ====================

    private boolean isDrawerOpen() {
        return drawerScrim != null && drawerScrim.getVisibility() == View.VISIBLE;
    }

    private void showPairingDrawer() {
        hideControlDock();
        refreshDrawerUi();
        refreshMiLoginButton();
        drawerScrim.setVisibility(View.VISIBLE);
        drawerScrim.setAlpha(0f);
        drawerScrim.animate().alpha(1f).setDuration(180L).start();
    }

    private void hidePairingDrawer() {
        hideSoftKeyboard();
        if (drawerScrim != null && drawerScrim.getVisibility() == View.VISIBLE) {
            drawerScrim.animate().alpha(0f).setDuration(150L)
                    .withEndAction(new Runnable() {
                        @Override
                        public void run() {
                            drawerScrim.setVisibility(View.GONE);
                            applyImmersiveFullscreen();
                        }
                    }).start();
        }
    }

    private void refreshDrawerUi() {
        if (drawerScrim == null) {
            return;
        }

        // Status badge
        if (connectionState == SyncClient.ConnectionState.CONNECTED) {
            boolean isUsb = "usb".equals(activeTransport);
            drawerStatusBadge.setText(isUsb ? "USB 直连已连接"
                    : "ble".equals(activeTransport) ? "蓝牙已连接" : "Wi-Fi 已连接");
            drawerStatusBadge.setBackground(makeRoundedBg(0xFF1B4327, ACCENT_GREEN, dp(1), dp(12)));
        } else if (connectionState == SyncClient.ConnectionState.SLEEPING) {
            drawerStatusBadge.setText("Mac 休眠中");
            drawerStatusBadge.setBackground(makeRoundedBg(0xFF1A2D45, ACCENT_CYAN, dp(1), dp(12)));
        } else {
            drawerStatusBadge.setText("待机中");
            drawerStatusBadge.setBackground(makeRoundedBg(0xFF332713, ACCENT_AMBER, dp(1), dp(12)));
        }

        // Connection info block
        String localIp = NetworkUtils.getLocalIpv4(this);
        String usbStatus = ("usb".equals(activeTransport) && connectionState == SyncClient.ConnectionState.CONNECTED)
                ? "已通过 USB 隧道连接 (127.0.0.1:47891)"
                : "待机（插线并开启 Mac 端后自动 USB 直连）";
        String hostLine;
        if (connectionState == SyncClient.ConnectionState.CONNECTED) {
            hostLine = activeHostName + " (" + activeHostIp + ")";
        } else if (!TextUtils.isEmpty(prefs.getPairedHostName())) {
            hostLine = "已记住: " + prefs.getPairedHostName()
                    + (TextUtils.isEmpty(prefs.getLastHostIp()) ? "" : " (" + prefs.getLastHostIp() + ")");
        } else {
            hostLine = "尚未配对";
        }

        String info = "当前主机：" + hostLine
                + "\n本机 IP：" + (TextUtils.isEmpty(localIp) ? "未连接 Wi-Fi" : localIp)
                + "\nUSB 隧道：" + usbStatus
                + "\n" + (bleLink == null ? "蓝牙：未启用" : bleLink.describe())
                + "\n设备标识：" + prefs.getDeviceId() + " · v" + SyncClient.APP_VERSION;
        drawerInfoText.setText(info);

        // Discovered Macs list
        drawerHostsList.removeAllViews();
        if (discoveredHosts.isEmpty()) {
            TextView empty = new TextView(this);
            empty.setText("正在搜索同一 Wi-Fi 下的 Mac（端口 47892）...");
            empty.setTextColor(TEXT_MUTED);
            empty.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12.5f);
            empty.setPadding(dp(12), dp(10), dp(12), dp(10));
            empty.setBackground(makeRoundedBg(0xFF131820, BORDER_SUBTLE, dp(1), dp(10)));
            drawerHostsList.addView(empty, new LinearLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        } else {
            for (final LanDiscovery.DiscoveredHost host : discoveredHosts) {
                Button card = makeActionButton(
                        "连接 " + host.hostName + "  (" + host.ip + ")",
                        0xFF192B40, 0xFF264060, TEXT_PRIMARY);
                card.setGravity(Gravity.CENTER_VERTICAL | Gravity.START);
                card.setPadding(dp(14), dp(10), dp(14), dp(10));
                card.setOnClickListener(new View.OnClickListener() {
                    @Override
                    public void onClick(View v) {
                        prefs.setGiftSealed(false);
                        exitGiftScreen();
                        hidePairingDrawer();
                        showFeedback("正在连接 " + host.hostName + "...");
                        syncClient.connectToHost(host.ip, host.port, host.hostId, host.hostName, false);
                    }
                });
                LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT, dp(46));
                lp.bottomMargin = dp(6);
                drawerHostsList.addView(card, lp);
            }
        }

        // Brightness buttons highlight
        int curBrightness = prefs.getBrightness();
        int[] levels = {20, 50, 80, 100};
        if (drawerBrightnessBtns != null) {
            for (int i = 0; i < levels.length; i++) {
                boolean active = Math.abs(curBrightness - levels[i]) <= 12;
                drawerBrightnessBtns[i].setBackground(makePressableBg(
                        active ? 0xFF1F6FEB : SURFACE_CARD,
                        active ? 0xFF388BFD : 0xFF2B3545,
                        active ? ACCENT_CYAN : BORDER_SUBTLE,
                        dp(1), dp(10)));
            }
        }

        // Autostart toggle
        boolean autostart = prefs.isAutostartEnabled();
        drawerAutostartBtn.setText(autostart ? "开机自动启动：已开启" : "开机自动启动：已关闭");
        drawerAutostartBtn.setTextColor(autostart ? ACCENT_GREEN : TEXT_SECONDARY);

        // Gift replay button visibility
        drawerGiftReplayBtn.setVisibility(prefs.hasGiftCardFile() ? View.VISIBLE : View.GONE);
    }

    private void handleManualIpConnect() {
        String ip = drawerManualIpInput.getText().toString().trim();
        if (!NetworkUtils.isValidHostInput(ip)) {
            showFeedback("请输入有效的 IP 地址");
            return;
        }
        hideSoftKeyboard();
        prefs.setGiftSealed(false);
        exitGiftScreen();
        hidePairingDrawer();
        // Accept "ip:port" too: the Mac falls back to another port when 47891 is busy.
        int port = SyncClient.DEFAULT_PORT;
        int colon = ip.lastIndexOf(':');
        if (colon > 0 && ip.indexOf(':') == colon) {
            try {
                port = Integer.parseInt(ip.substring(colon + 1));
                ip = ip.substring(0, colon);
            } catch (NumberFormatException ignored) {
                port = SyncClient.DEFAULT_PORT;
            }
            if (port <= 0 || port > 65535) {
                showFeedback("端口无效");
                return;
            }
        }
        showFeedback("正在连接 " + ip + (port == SyncClient.DEFAULT_PORT ? "" : ":" + port) + "...");
        syncClient.connectToHost(ip, port, "", "Mac (" + ip + ")", true);
    }

    private void openWifiSettings() {
        try {
            Intent intent = new Intent(Settings.ACTION_WIFI_SETTINGS);
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            startActivity(intent);
        } catch (Exception e) {
            try {
                startActivity(new Intent(Settings.ACTION_SETTINGS));
            } catch (Exception ignored) {
                showFeedback("无法打开系统 Wi-Fi 设置");
            }
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (readDebugHero(intent) && currentScene != null) {
            applyScene(currentScene, null, null);
        }
    }

    private static boolean copyFile(File from, File to) {
        java.io.InputStream in = null;
        java.io.OutputStream out = null;
        try {
            in = new java.io.FileInputStream(from);
            out = new java.io.FileOutputStream(to);
            byte[] buf = new byte[64 * 1024];
            int n;
            while ((n = in.read(buf)) > 0) {
                out.write(buf, 0, n);
            }
            return true;
        } catch (java.io.IOException e) {
            android.util.Log.w("LX04Main", "copy " + from + ": " + e);
            return false;
        } finally {
            try {
                if (in != null) in.close();
                if (out != null) out.close();
            } catch (java.io.IOException ignored) {
            }
        }
    }

    private static AirPlay.NowPlaying demoNowPlaying(String spec) {
        AirPlay.NowPlaying n = AirPlay.now().copy();
        if (spec == null || spec.isEmpty()) {
            n.session = false;
            n.playing = false;
            n.endedAt = SystemClock.elapsedRealtime();
            return n;
        }
        String[] p = spec.split("\\|", -1);
        n.session = true;
        n.playing = !spec.endsWith("|paused");
        n.title = p[0];
        n.artist = p.length > 1 ? p[1] : "";
        n.album = p.length > 2 && !"paused".equals(p[2]) ? p[2] : "";
        n.sender = "我的 iPhone";
        n.canControl = true;
        n.durationMs = 263000L;
        n.positionMs = 71000L;
        n.positionAt = SystemClock.elapsedRealtime();
        if (n.art == null) {
            Bitmap art = Bitmap.createBitmap(320, 320, Bitmap.Config.ARGB_8888);
            android.graphics.Canvas c = new android.graphics.Canvas(art);
            android.graphics.Paint pa = new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
            pa.setShader(new android.graphics.LinearGradient(0, 0, 320, 320, 0xFF1F4E5F, 0xFFC8553D,
                    android.graphics.Shader.TileMode.CLAMP));
            c.drawRect(0, 0, 320, 320, pa);
            pa.setShader(null);
            pa.setColor(0xFFF2D0A4);
            c.drawCircle(210, 120, 58, pa);
            pa.setColor(0xCC0B1E26);
            c.drawRect(0, 230, 320, 320, pa);
            n.art = art;
            n.artColor = 0xFF6E5048;
            n.artVersion++;
        }
        return n;
    }

    private boolean readDebugHero(Intent intent) {
        if (intent != null && intent.hasExtra("approval") && currentScene != null && approvalView != null) {
            // Debug: a made-up request, to see the card (answers go nowhere useful).
            Scene.Approval a = new Scene.Approval();
            a.id = "debug" + SystemClock.uptimeMillis();
            a.agent = "Claude Code";
            a.title = "想运行命令";
            a.summary = intent.getStringExtra("approval");
            a.ws = "photo-diary";
            a.since = currentScene.nowSec(SystemClock.elapsedRealtime()) - 75;
            debugApproval = a;
            currentScene.approval = a;
            if (!intent.hasExtra("hero")) {
                return true; // re-apply, so a layout that shows requests itself picks it up
            }
        }
        if (intent != null && intent.hasExtra("airplay_log")) {
            // Debug: `--ei airplay_log 2` restarts the AirPlay engine with that log verbosity.
            Bundle b = new Bundle();
            b.putInt("log_verbosity", intent.getIntExtra("airplay_log", 0));
            AirPlayLink.start(this, b);
        }
        if (intent != null && intent.hasExtra("airplay_demo")) {
            // Debug: `--es airplay_demo "歌名|歌手|专辑"` shows 正在播放 with made-up data ("" ends it).
            AirPlay.publish(demoNowPlaying(intent.getStringExtra("airplay_demo")));
        }
        if (intent != null && intent.hasExtra("lamp")) {
            debugLamp = intent.getBooleanExtra("lamp", false);
        }
        if (intent != null && intent.hasExtra("gift_demo")) {
            // Debug: `--es gift_demo /data/local/tmp/gift_layers.bin [--es gift_demo_audio x.mp3]`
            // rehearses a layered gift card without a Mac.
            File layers = prefs.getRehearsalLayersFile();
            File audio = null;
            if (copyFile(new File(intent.getStringExtra("gift_demo")), layers)) {
                if (intent.hasExtra("gift_demo_audio")) {
                    File a = prefs.getRehearsalAudioFileForExt("mp3");
                    audio = copyFile(new File(intent.getStringExtra("gift_demo_audio")), a) ? a : null;
                }
                onGiftRehearse("", "", null, audio, audio != null ? 40 : 0);
            }
        }
        if (intent == null || !intent.hasExtra("hero")) {
            return false;
        }
        String k = intent.getStringExtra("hero");
        // Only real layouts; anything else (empty, a mangled shell argument) clears the override,
        // so a test can never leave the hero slot stuck on a still picture.
        debugHeroKind = k != null && java.util.Arrays.asList("focus", "flap", "terminal", "metro",
                "board", "room", "garden", "cockpit", "lanes", "bento", "hand", "lens", "weather", "news").contains(k) ? k : null;
        android.util.Log.i("LX04Hero", "debug hero = " + debugHeroKind);
        return true;
    }

    /** Shows 登录小米账号 when no Xiaomi account is on the speaker (asked off the UI thread). */
    private void refreshMiLoginButton() {
        if (drawerMiLoginBtn == null) {
            return;
        }
        new Thread(new Runnable() {
            @Override
            public void run() {
                final Boolean signedIn = XiaomiSetup.signedIn();
                uiHandler.post(new Runnable() {
                    @Override
                    public void run() {
                        drawerMiLoginBtn.setVisibility(Boolean.FALSE.equals(signedIn) ? View.VISIBLE : View.GONE);
                    }
                });
            }
        }, "mi-account").start();
    }

    /** Hands the screen to Xiaomi's own setup (terms, Wi-Fi, scan to add the speaker). */
    private void startXiaomiSignIn() {
        new Thread(new Runnable() {
            @Override
            public void run() {
                final boolean ok = XiaomiSetup.startSignIn();
                uiHandler.post(new Runnable() {
                    @Override
                    public void run() {
                        if (ok) {
                            finish();
                        } else {
                            Toast.makeText(MainActivity.this, "没能打开小米登录，请在 Mac 上重新一键配置后再试",
                                    Toast.LENGTH_LONG).show();
                        }
                    }
                });
            }
        }, "mi-signin").start();
    }

    private void returnToXiaoAiHome() {
        try {
            Intent home = new Intent(Intent.ACTION_MAIN);
            home.addCategory(Intent.CATEGORY_HOME);
            home.setFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            startActivity(home);
        } catch (Exception ignored) {
            finish();
        }
    }

    // ==================== Window & Visual Helpers ====================

    private void cancelGestureDetector(MotionEvent source) {
        if (gestureDetector == null || source == null) {
            return;
        }
        MotionEvent cancel = MotionEvent.obtain(source);
        cancel.setAction(MotionEvent.ACTION_CANCEL);
        gestureDetector.onTouchEvent(cancel);
        cancel.recycle();
    }

    @SuppressWarnings("deprecation")
    private void applyImmersiveFullscreen() {
        try {
            View decor = getWindow().getDecorView();
            decor.setSystemUiVisibility(
                    View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                            | View.SYSTEM_UI_FLAG_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                            | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                            | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                            | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
        } catch (Exception ignored) {
        }
    }

    private void applyKeepAwakeFlag(boolean keepAwake) {
        if (keepAwake) {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        } else {
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        }
    }

    private void applyScreenBrightness(int brightnessPercent, boolean nightDim) {
        try {
            int eff = nightDim ? Math.min(brightnessPercent, 20) : brightnessPercent;
            float norm = Math.max(0.05f, Math.min(1.0f, eff / 100.0f));
            if (nightLamp != null && nightLamp.isShowing()) {
                // The lamp keeps the backlight low; this is what to return to.
                userBrightness = norm;
                return;
            }
            WindowManager.LayoutParams lp = getWindow().getAttributes();
            lp.screenBrightness = norm;
            getWindow().setAttributes(lp);
        } catch (Exception ignored) {
        }
    }

    private void hideSoftKeyboard() {
        try {
            InputMethodManager imm = (InputMethodManager) getSystemService(INPUT_METHOD_SERVICE);
            View focus = getCurrentFocus();
            if (imm != null && focus != null) {
                imm.hideSoftInputFromWindow(focus.getWindowToken(), 0);
            }
        } catch (Exception ignored) {
        }
    }

    private int dp(int value) {
        return Math.round(value * density);
    }

    private static GradientDrawable makeRoundedBg(int fillColor, int strokeColor, int strokePx, int radiusPx) {
        GradientDrawable d = new GradientDrawable();
        d.setShape(GradientDrawable.RECTANGLE);
        d.setColor(fillColor);
        d.setCornerRadius(radiusPx);
        if (strokePx > 0) {
            d.setStroke(strokePx, strokeColor);
        }
        return d;
    }

    private static StateListDrawable makePressableBg(int normalColor, int pressedColor,
                                                     int strokeColor, int strokePx, int radiusPx) {
        StateListDrawable sld = new StateListDrawable();
        sld.addState(new int[]{android.R.attr.state_pressed},
                makeRoundedBg(pressedColor, strokeColor, strokePx, radiusPx));
        sld.addState(new int[]{},
                makeRoundedBg(normalColor, strokeColor, strokePx, radiusPx));
        return sld;
    }

    private static GradientDrawable makeCircleBg(int color) {
        GradientDrawable d = new GradientDrawable();
        d.setShape(GradientDrawable.OVAL);
        d.setColor(color);
        return d;
    }
}
