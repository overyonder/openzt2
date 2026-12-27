package com.fanomdev.openzt2;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.database.Cursor;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.DocumentsContract;
import android.util.Log;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import org.json.JSONArray;
import org.json.JSONObject;

/**
 * The app's front page.
 *
 * <p>This activity is deliberately plain Java: it must start even when the
 * native library fails to load, so it can explain what went wrong and show the
 * crash log. The UI is built in three destinations (Home, Game files and
 * Diagnostics) so the main screen stays focused while every diagnostic detail
 * from the old single-page launcher is still one tap away.</p>
 */
public class LauncherActivity extends Activity {
    private static final int REQUEST_PICK_FOLDER = 0x5a32;
    private static final int REQUEST_PICK_FILES = 0x5a33;
    private static final String[] REQUIRED = {"x300_000.z2f", "x301_000.z2f", "x302_000.z2f"};
    private static final long WATCHDOG_MS = 8000;

    // Where the launcher looks for a newer build. GitHub's "latest release"
    // endpoint skips drafts and pre-releases, so publishing a normal release
    // is all it takes for the update button to appear in every installed copy
    // of this build. Release tags must end in "-v<build number>".
    private static final String UPDATE_REPO = "fanomdev/openzt2";
    private static final String UPDATE_API_LATEST =
            "https://api.github.com/repos/" + UPDATE_REPO + "/releases/latest";
    private static final String UPDATE_RELEASE_PAGE =
            "https://github.com/" + UPDATE_REPO + "/releases/latest";
    private static final Pattern UPDATE_TAG_BUILD =
            Pattern.compile("(?i)[-_]v(\\d+)$");
    private static final long UPDATE_RECHECK_MS = 10 * 60 * 1000L;
    private static final int UPDATE_MAX_RESPONSE_BYTES = 256 * 1024;

    private static final int TAB_HOME = 0;
    private static final int TAB_FILES = 1;
    private static final int TAB_DIAGNOSTICS = 2;

    // Shared palette with the in-game settings overlay: warm near-black green
    // surfaces, parchment text, restrained leaf action colour and brass warning.
    private static final int COLOR_BG = 0xFF0B110E;
    private static final int COLOR_SURFACE = 0xFF121A15;
    private static final int COLOR_SURFACE_RAISED = 0xFF18231D;
    private static final int COLOR_SURFACE_HIGH = 0xFF1E2C24;
    private static final int COLOR_BORDER = 0xFF26352C;
    private static final int COLOR_BORDER_STRONG = 0xFF34473B;
    private static final int COLOR_TEXT = 0xFFF3F1E7;
    private static final int COLOR_MUTED = 0xFFA7B3A7;
    private static final int COLOR_SUBTLE = 0xFF7E8D81;
    private static final int COLOR_ACCENT = 0xFF15803D;
    private static final int COLOR_ACCENT_PRESSED = 0xFF0E5A2B;
    private static final int COLOR_ACCENT_SOFT = 0xFF1B3528;
    private static final int COLOR_ACCENT_TEXT = 0xFF8FD3A8;
    private static final int COLOR_SUCCESS = 0xFF7CCB98;
    private static final int COLOR_WARNING = 0xFFD7B56D;
    private static final int COLOR_ERROR = 0xFFE58A74;

    private static final int TONE_NEUTRAL = 0;
    private static final int TONE_SUCCESS = 1;
    private static final int TONE_WARNING = 2;
    private static final int TONE_ERROR = 3;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private long startTapMs = 0;
    private boolean watchdogArmed = false;
    private volatile boolean importInProgress = false;

    private LinearLayout root;
    private LinearLayout bottomNav;
    private LinearLayout bottomNavRow;
    private final List<LinearLayout> pageColumns = new ArrayList<LinearLayout>();
    private final View[] screens = new View[3];
    private final LinearLayout[] navItems = new LinearLayout[3];
    private final FrameLayout[] navIconWraps = new FrameLayout[3];
    private final IconView[] navIcons = new IconView[3];
    private final TextView[] navLabels = new TextView[3];
    private int activeTab = TAB_HOME;

    // Home
    private LinearLayout homeStatusCard;
    private IconView homeStatusIcon;
    private TextView homeStatusTitle;
    private TextView homeStatusBody;
    private TextView startButton;
    private TextView homeOpenFilesButton;

    // Update check
    private LinearLayout updateCard;
    private TextView updateBody;
    private TextView updateButton;
    private TextView checkUpdateButton;
    private volatile boolean updateCheckRunning = false;
    private long lastUpdateCheckMs = 0;
    private int updateBuild = 0;
    private int remoteLatestBuild = 0;
    private String updateUrl;
    private String updatePage;

    // Game files
    private IconView filesSummaryIcon;
    private TextView filesSummaryTitle;
    private final IconView[] fileStateIcons = new IconView[REQUIRED.length];
    private final TextView[] fileStateLabels = new TextView[REQUIRED.length];
    private TextView filesExtras;
    private LinearLayout filesStatusRow;
    private IconView filesStatusIcon;
    private TextView filesStatusText;
    private TextView reportView;

    // Diagnostics
    private LinearLayout diagnosticsStatusRow;
    private IconView diagnosticsStatusIcon;
    private TextView diagnosticsStatusText;
    private TextView logView;

    private final Runnable watchdog = new Runnable() {
        @Override public void run() {
            if (!watchdogArmed) { return; }
            watchdogArmed = false;
            String text = readCrashLog();
            if (text.length() == 0 || !text.contains("[stage] native entry reached")) {
                long waited = (System.currentTimeMillis() - startTapMs) / 1000;
                String msg = "The game's native code did not start within " + waited
                        + " seconds. The library may have failed to load, or the game process closed "
                        + "before it could run. The log below shows how far startup reached.";
                appendToLog("[java] watchdog: " + msg);
                applyDiagnosticsStatus(msg, TONE_ERROR);
                applyFilesStatus(msg, TONE_ERROR);
                refreshLog();
                switchTab(TAB_DIAGNOSTICS, true);
            } else if (!text.contains("[stage] game process confirmed")) {
                String msg = "Native code started, but the game process check did not complete. "
                        + "The game-mode marker was not found. The log below has the details.";
                appendToLog("[java] watchdog: " + msg);
                applyDiagnosticsStatus(msg, TONE_ERROR);
                applyFilesStatus(msg, TONE_ERROR);
                refreshLog();
                switchTab(TAB_DIAGNOSTICS, true);
            }
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        logFileStatic = logDir();

        root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(COLOR_BG);

        FrameLayout host = new FrameLayout(this);
        screens[TAB_HOME] = buildHomeScreen();
        screens[TAB_FILES] = buildFilesScreen();
        screens[TAB_DIAGNOSTICS] = buildDiagnosticsScreen();
        for (View screen : screens) {
            screen.setVisibility(View.GONE);
            host.addView(screen, new FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.MATCH_PARENT,
                    FrameLayout.LayoutParams.MATCH_PARENT));
        }

        bottomNav = buildBottomNav();
        LinearLayout.LayoutParams hostParams = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1f);
        root.addView(host, hostParams);
        root.addView(bottomNav, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        setContentView(root);
        // Must run after setContentView: on Android 11 (API 30)
        // PhoneWindow.getInsetsController() throws NullPointerException
        // until the decor view has been installed.
        configureWindow();
        applyWindowInsets();
        applyResponsivePadding();
        switchTab(TAB_HOME, false);
        refreshLog();
        updateFileStatus();
    }

    private void configureWindow() {
        Window window = getWindow();
        window.addFlags(android.view.WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            // Android 15 enforces edge-to-edge for targetSdk 35, and doing it
            // ourselves keeps older releases consistent. The root padding
            // from the insets listener keeps content clear of the bars.
            window.setDecorFitsSystemWindows(false);
            window.setStatusBarColor(Color.TRANSPARENT);
            window.setNavigationBarColor(Color.TRANSPARENT);
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                window.setStatusBarContrastEnforced(false);
                window.setNavigationBarContrastEnforced(false);
            }
            WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                controller.setSystemBarsAppearance(
                        0,
                        WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                                | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS);
            }
        } else {
            window.setStatusBarColor(COLOR_BG);
            window.setNavigationBarColor(COLOR_BG);
        }
    }

    private void applyWindowInsets() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            root.setPadding(0, 0, 0, 0);
            return;
        }
        root.setOnApplyWindowInsetsListener(new View.OnApplyWindowInsetsListener() {
            @Override public WindowInsets onApplyWindowInsets(View view, WindowInsets insets) {
                android.graphics.Insets bars = insets.getInsets(
                        WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                view.setPadding(bars.left, bars.top, bars.right, bars.bottom);
                return insets;
            }
        });
        root.requestApplyInsets();
    }

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        applyResponsivePadding();
    }

    private void applyResponsivePadding() {
        int side = pageSidePadding();
        for (LinearLayout column : pageColumns) {
            column.setPadding(side, dp(20), side, dp(28));
        }
        if (bottomNavRow != null) {
            bottomNavRow.setPadding(side, 0, side, 0);
        }
    }

    private int pageSidePadding() {
        float widthDp = getResources().getDisplayMetrics().widthPixels
                / getResources().getDisplayMetrics().density;
        if (widthDp >= 600f) {
            return Math.max(dp(20), Math.round((widthDp - 560f) / 2f));
        }
        return dp(20);
    }

    // ---- Home --------------------------------------------------------------

    private View buildHomeScreen() {
        LinearLayout column = newScreenColumn();

        LinearLayout brand = new LinearLayout(this);
        brand.setOrientation(LinearLayout.HORIZONTAL);
        brand.setGravity(Gravity.CENTER_VERTICAL);

        ImageView logo = new ImageView(this);
        logo.setScaleType(ImageView.ScaleType.CENTER_CROP);
        logo.setContentDescription("Zoo Tycoon 2");
        int logoId = getResources().getIdentifier(
                "zoo_tycoon_2_logo", "drawable", getPackageName());
        if (logoId != 0) {
            logo.setImageResource(logoId);
        } else {
            logo.setBackground(shape(COLOR_SURFACE_RAISED, COLOR_BORDER, 1, 16));
        }
        brand.addView(logo, new LinearLayout.LayoutParams(dp(76), dp(76)));

        LinearLayout brandText = new LinearLayout(this);
        brandText.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams brandTextParams = wrapParams();
        brandTextParams.setMarginStart(dp(14));
        brandText.addView(label("OpenZT2", 27f, COLOR_TEXT, true));
        TextView subtitle = label("Zoo Tycoon 2 for Android", 13f, COLOR_MUTED, false);
        LinearLayout.LayoutParams subtitleParams = wrapParams();
        subtitleParams.topMargin = dp(3);
        brandText.addView(subtitle, subtitleParams);
        brand.addView(brandText, brandTextParams);
        column.addView(brand, matchWrap());

        homeStatusCard = new LinearLayout(this);
        homeStatusCard.setOrientation(LinearLayout.VERTICAL);
        homeStatusCard.setPadding(dp(16), dp(16), dp(16), dp(16));
        homeStatusCard.setBackground(shape(COLOR_SURFACE, COLOR_BORDER, 1, 18));
        LinearLayout.LayoutParams cardParams = matchWrap();
        cardParams.topMargin = dp(22);
        column.addView(homeStatusCard, cardParams);

        LinearLayout statusHeader = new LinearLayout(this);
        statusHeader.setOrientation(LinearLayout.HORIZONTAL);
        statusHeader.setGravity(Gravity.CENTER_VERTICAL);
        homeStatusIcon = new IconView(this);
        statusHeader.addView(homeStatusIcon, new LinearLayout.LayoutParams(dp(24), dp(24)));
        homeStatusTitle = label("", 18f, COLOR_TEXT, true);
        LinearLayout.LayoutParams titleParams = wrapParams();
        titleParams.setMarginStart(dp(10));
        statusHeader.addView(homeStatusTitle, titleParams);
        homeStatusCard.addView(statusHeader, matchWrap());

        homeStatusBody = label("", 14f, COLOR_MUTED, false);
        homeStatusBody.setLineSpacing(dp(2), 1f);
        LinearLayout.LayoutParams bodyParams = matchWrap();
        bodyParams.topMargin = dp(10);
        homeStatusCard.addView(homeStatusBody, bodyParams);

        startButton = makeButton("Start game", BUTTON_PRIMARY, new View.OnClickListener() {
            @Override public void onClick(View view) {
                Validation validation = validateInstallation();
                appendToLog("[java] START GAME tapped, " + validation.summaryLine());
                if (!validation.ok) {
                    applyFilesStatus(validation.userMessage(), TONE_ERROR);
                    applyDiagnosticsStatus(validation.userMessage(), TONE_ERROR);
                    appendToDetailLog(validation);
                    renderValidation(validation);
                    refreshLog();
                    switchTab(TAB_FILES, true);
                    return;
                }
                validation.logStages();
                try {
                    // Clear the previous marker so a stale marker from an old
                    // run can never make the launcher process look like game.
                    clearGameModeMarker();
                    startTapMs = System.currentTimeMillis();
                    watchdogArmed = true;
                    handler.removeCallbacks(watchdog);
                    handler.postDelayed(watchdog, WATCHDOG_MS);
                    Intent intent = new Intent(LauncherActivity.this, GameActivity.class);
                    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    startActivity(intent);
                } catch (Throwable error) {
                    watchdogArmed = false;
                    Log.e("OpenZT2", "Could not start game", error);
                    String msg = "Could not start the game: " + error;
                    appendToLog("[java] startActivity failed: " + error);
                    applyFilesStatus(msg, TONE_ERROR);
                    applyDiagnosticsStatus(msg, TONE_ERROR);
                    refreshLog();
                    switchTab(TAB_DIAGNOSTICS, true);
                }
            }
        });
        LinearLayout.LayoutParams startParams = matchWrap();
        startParams.topMargin = dp(16);
        homeStatusCard.addView(startButton, startParams);

        homeOpenFilesButton = makeButton("Open game files", BUTTON_SECONDARY,
                new View.OnClickListener() {
                    @Override public void onClick(View view) {
                        switchTab(TAB_FILES, true);
                    }
                });
        LinearLayout.LayoutParams openParams = matchWrap();
        openParams.topMargin = dp(10);
        homeStatusCard.addView(homeOpenFilesButton, openParams);

        // Shown only when a newer release has been found.
        updateCard = new LinearLayout(this);
        updateCard.setOrientation(LinearLayout.VERTICAL);
        updateCard.setPadding(dp(16), dp(16), dp(16), dp(16));
        updateCard.setBackground(shape(COLOR_ACCENT_SOFT, COLOR_BORDER_STRONG, 1, 18));
        updateCard.setVisibility(View.GONE);
        LinearLayout.LayoutParams updateParams = matchWrap();
        updateParams.topMargin = dp(12);
        column.addView(updateCard, updateParams);

        LinearLayout updateHeader = new LinearLayout(this);
        updateHeader.setOrientation(LinearLayout.HORIZONTAL);
        updateHeader.setGravity(Gravity.CENTER_VERTICAL);
        IconView updateIcon = new IconView(this);
        updateIcon.setIcon(IconView.ICON_DOWNLOAD);
        updateIcon.setTint(COLOR_ACCENT_TEXT);
        updateHeader.addView(updateIcon, new LinearLayout.LayoutParams(dp(24), dp(24)));
        TextView updateTitle = label("Update available", 18f, COLOR_TEXT, true);
        LinearLayout.LayoutParams updateTitleParams = wrapParams();
        updateTitleParams.setMarginStart(dp(10));
        updateHeader.addView(updateTitle, updateTitleParams);
        updateCard.addView(updateHeader, matchWrap());

        updateBody = label("", 14f, COLOR_MUTED, false);
        updateBody.setLineSpacing(dp(2), 1f);
        LinearLayout.LayoutParams updateBodyParams = matchWrap();
        updateBodyParams.topMargin = dp(10);
        updateCard.addView(updateBody, updateBodyParams);

        updateButton = makeButton("Download update", BUTTON_SECONDARY,
                new View.OnClickListener() {
                    @Override public void onClick(View view) {
                        openUpdate();
                    }
                });
        LinearLayout.LayoutParams updateButtonParams = matchWrap();
        updateButtonParams.topMargin = dp(14);
        updateCard.addView(updateButton, updateButtonParams);

        TextView sectionTitle = label("Getting started", 15f, COLOR_TEXT, true);
        LinearLayout.LayoutParams sectionParams = matchWrap();
        sectionParams.topMargin = dp(24);
        column.addView(sectionTitle, sectionParams);

        TextView help = label(
                "Import the Zoo Tycoon 2 folder that contains Game Files, or pick "
                        + "x300_000.z2f, x301_000.z2f and x302_000.z2f yourself. "
                        + "Extra .z2f archives are copied too, then Start game becomes available.",
                14f, COLOR_MUTED, false);
        help.setLineSpacing(dp(3), 1f);
        LinearLayout.LayoutParams helpParams = matchWrap();
        helpParams.topMargin = dp(8);
        column.addView(help, helpParams);

        return wrapInScroll(column);
    }

    // ---- Game files --------------------------------------------------------

    private View buildFilesScreen() {
        LinearLayout column = newScreenColumn();

        column.addView(label("Game files", 26f, COLOR_TEXT, true), matchWrap());
        TextView intro = label("The three archives needed to start the game.", 14f, COLOR_MUTED, false);
        LinearLayout.LayoutParams introParams = matchWrap();
        introParams.topMargin = dp(4);
        column.addView(intro, introParams);

        LinearLayout summaryCard = new LinearLayout(this);
        summaryCard.setOrientation(LinearLayout.VERTICAL);
        summaryCard.setPadding(dp(16), dp(16), dp(16), dp(16));
        summaryCard.setBackground(shape(COLOR_SURFACE, COLOR_BORDER, 1, 18));
        LinearLayout.LayoutParams summaryParams = matchWrap();
        summaryParams.topMargin = dp(18);
        column.addView(summaryCard, summaryParams);

        LinearLayout summaryHeader = new LinearLayout(this);
        summaryHeader.setOrientation(LinearLayout.HORIZONTAL);
        summaryHeader.setGravity(Gravity.CENTER_VERTICAL);
        filesSummaryIcon = new IconView(this);
        summaryHeader.addView(filesSummaryIcon, new LinearLayout.LayoutParams(dp(24), dp(24)));
        filesSummaryTitle = label("", 17f, COLOR_TEXT, true);
        LinearLayout.LayoutParams summaryTitleParams = wrapParams();
        summaryTitleParams.setMarginStart(dp(10));
        summaryHeader.addView(filesSummaryTitle, summaryTitleParams);
        summaryCard.addView(summaryHeader, matchWrap());

        for (int i = 0; i < REQUIRED.length; i++) {
            if (i == 0) {
                View spacer = new View(this);
                LinearLayout.LayoutParams spacerParams = new LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT, dp(12));
                summaryCard.addView(spacer, spacerParams);
            } else {
                View divider = new View(this);
                divider.setBackgroundColor(COLOR_BORDER);
                LinearLayout.LayoutParams dividerParams = new LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT, dp(1));
                dividerParams.topMargin = dp(10);
                dividerParams.bottomMargin = dp(10);
                summaryCard.addView(divider, dividerParams);
            }
            LinearLayout fileRow = new LinearLayout(this);
            fileRow.setOrientation(LinearLayout.HORIZONTAL);
            fileRow.setGravity(Gravity.CENTER_VERTICAL);
            fileStateIcons[i] = new IconView(this);
            fileRow.addView(fileStateIcons[i], new LinearLayout.LayoutParams(dp(20), dp(20)));
            TextView name = label(REQUIRED[i], 14f, COLOR_TEXT, false);
            name.setTypeface(Typeface.create("monospace", Typeface.NORMAL));
            LinearLayout.LayoutParams nameParams = new LinearLayout.LayoutParams(0,
                    LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
            nameParams.setMarginStart(dp(10));
            fileRow.addView(name, nameParams);
            fileStateLabels[i] = label("", 13f, COLOR_MUTED, true);
            LinearLayout.LayoutParams stateParams = wrapParams();
            stateParams.setMarginStart(dp(8));
            fileRow.addView(fileStateLabels[i], stateParams);
            summaryCard.addView(fileRow, matchWrap());
        }

        filesExtras = label("", 13f, COLOR_MUTED, false);
        LinearLayout.LayoutParams extrasParams = matchWrap();
        extrasParams.topMargin = dp(12);
        summaryCard.addView(filesExtras, extrasParams);

        filesStatusRow = buildStatusBanner();
        filesStatusIcon = (IconView) filesStatusRow.getChildAt(0);
        filesStatusText = (TextView) filesStatusRow.getChildAt(1);
        LinearLayout.LayoutParams filesStatusParams = matchWrap();
        filesStatusParams.topMargin = dp(12);
        column.addView(filesStatusRow, filesStatusParams);

        TextView importFolderButton = makeButton("Import Game Files folder", BUTTON_PRIMARY,
                new View.OnClickListener() {
                    @Override public void onClick(View view) { pickFolder(); }
                });
        LinearLayout.LayoutParams folderParams = matchWrap();
        folderParams.topMargin = dp(20);
        column.addView(importFolderButton, folderParams);

        TextView pickFilesButton = makeButton("Pick .z2f files", BUTTON_SECONDARY,
                new View.OnClickListener() {
                    @Override public void onClick(View view) { pickFiles(); }
                });
        LinearLayout.LayoutParams pickParams = matchWrap();
        pickParams.topMargin = dp(10);
        column.addView(pickFilesButton, pickParams);

        TextView validateButton = makeButton("Validate files", BUTTON_GHOST,
                new View.OnClickListener() {
                    @Override public void onClick(View view) {
                        Validation validation = validateInstallation();
                        validation.logStages();
                        appendToLog("[java] VALIDATE tapped, " + validation.summaryLine());
                        renderValidation(validation);
                        applyFilesStatus(validation.ok
                                ? "All game files are present. Tap Start game."
                                : validation.userMessage(),
                                validation.ok ? TONE_SUCCESS : TONE_ERROR);
                        applyDiagnosticsStatus(validation.summaryLine(),
                                validation.ok ? TONE_SUCCESS : TONE_WARNING);
                        refreshLog();
                    }
                });
        LinearLayout.LayoutParams validateParams = matchWrap();
        validateParams.topMargin = dp(8);
        column.addView(validateButton, validateParams);

        TextView note = label(
                "Only .z2f archives and the loose ztapp4.xml file are copied. "
                        + "Expansions load automatically when present.",
                12f, COLOR_SUBTLE, false);
        note.setLineSpacing(dp(2), 1f);
        LinearLayout.LayoutParams noteParams = matchWrap();
        noteParams.topMargin = dp(8);
        column.addView(note, noteParams);

        TextView reportTitle = label("Compatibility report", 15f, COLOR_TEXT, true);
        LinearLayout.LayoutParams reportTitleParams = matchWrap();
        reportTitleParams.topMargin = dp(24);
        column.addView(reportTitle, reportTitleParams);

        reportView = label("", 12f, COLOR_MUTED, false);
        reportView.setTypeface(Typeface.create("monospace", Typeface.NORMAL));
        reportView.setLineSpacing(dp(3), 1f);
        reportView.setPadding(dp(14), dp(12), dp(14), dp(12));
        reportView.setBackground(shape(COLOR_SURFACE, COLOR_BORDER, 1, 12));
        LinearLayout.LayoutParams reportParams = matchWrap();
        reportParams.topMargin = dp(8);
        column.addView(reportView, reportParams);

        return wrapInScroll(column);
    }

    // ---- Diagnostics -------------------------------------------------------

    private View buildDiagnosticsScreen() {
        LinearLayout column = newScreenColumn();

        column.addView(label("Diagnostics", 26f, COLOR_TEXT, true), matchWrap());
        TextView intro = label("Startup status and the latest crash log.", 14f, COLOR_MUTED, false);
        LinearLayout.LayoutParams introParams = matchWrap();
        introParams.topMargin = dp(4);
        column.addView(intro, introParams);

        diagnosticsStatusRow = buildStatusBanner();
        diagnosticsStatusIcon = (IconView) diagnosticsStatusRow.getChildAt(0);
        diagnosticsStatusText = (TextView) diagnosticsStatusRow.getChildAt(1);
        LinearLayout.LayoutParams statusParams = matchWrap();
        statusParams.topMargin = dp(18);
        column.addView(diagnosticsStatusRow, statusParams);

        LinearLayout logFileCard = new LinearLayout(this);
        logFileCard.setOrientation(LinearLayout.VERTICAL);
        logFileCard.setPadding(dp(16), dp(14), dp(16), dp(14));
        logFileCard.setBackground(shape(COLOR_SURFACE, COLOR_BORDER, 1, 14));
        LinearLayout.LayoutParams logFileParams = matchWrap();
        logFileParams.topMargin = dp(12);
        column.addView(logFileCard, logFileParams);

        logFileCard.addView(label("Log file", 12f, COLOR_SUBTLE, true), matchWrap());
        TextView fileName = label("openzt2-crash.log", 14f, COLOR_TEXT, true);
        LinearLayout.LayoutParams fileNameParams = matchWrap();
        fileNameParams.topMargin = dp(2);
        logFileCard.addView(fileName, fileNameParams);

        TextView folderLabel = label("Folder", 12f, COLOR_SUBTLE, true);
        LinearLayout.LayoutParams folderLabelParams = matchWrap();
        folderLabelParams.topMargin = dp(12);
        logFileCard.addView(folderLabel, folderLabelParams);
        TextView folderPath = label("", 12f, COLOR_MUTED, false);
        folderPath.setTypeface(Typeface.create("monospace", Typeface.NORMAL));
        folderPath.setLineSpacing(dp(2), 1f);
        try {
            folderPath.setText(logDir().getAbsolutePath());
        } catch (Exception error) {
            folderPath.setText("Folder path unavailable: " + error);
        }
        LinearLayout.LayoutParams folderPathParams = matchWrap();
        folderPathParams.topMargin = dp(2);
        logFileCard.addView(folderPath, folderPathParams);

        TextView clearLogButton = makeButton("Clear log", BUTTON_DANGER,
                new View.OnClickListener() {
                    @Override public void onClick(View view) {
                        try { new File(logDir(), "openzt2-crash.log").delete(); } catch (Exception ignored) {}
                        refreshLog();
                        applyDiagnosticsStatus("Log cleared.", TONE_SUCCESS);
                    }
                });
        LinearLayout.LayoutParams clearParams = matchWrap();
        clearParams.topMargin = dp(20);
        column.addView(clearLogButton, clearParams);

        TextView showFolderButton = makeButton("Show log folder", BUTTON_SECONDARY,
                new View.OnClickListener() {
                    @Override public void onClick(View view) {
                        try {
                            applyDiagnosticsStatus("Log folder: " + logDir().getAbsolutePath(),
                                    TONE_NEUTRAL);
                        } catch (Exception error) {
                            applyDiagnosticsStatus("Could not find the log folder: " + error,
                                    TONE_ERROR);
                        }
                    }
                });
        LinearLayout.LayoutParams showParams = matchWrap();
        showParams.topMargin = dp(10);
        column.addView(showFolderButton, showParams);

        TextView copyPathButton = makeButton("Copy folder path", BUTTON_GHOST,
                new View.OnClickListener() {
                    @Override public void onClick(View view) {
                        try {
                            ClipboardManager clipboard = (ClipboardManager) getSystemService(
                                    Context.CLIPBOARD_SERVICE);
                            if (clipboard != null) {
                                clipboard.setPrimaryClip(ClipData.newPlainText(
                                        "OpenZT2 log folder", logDir().getAbsolutePath()));
                                applyDiagnosticsStatus("Folder path copied.", TONE_SUCCESS);
                            }
                        } catch (Exception error) {
                            applyDiagnosticsStatus("Could not copy the log folder: " + error,
                                    TONE_ERROR);
                        }
                    }
                });
        LinearLayout.LayoutParams copyParams = matchWrap();
        copyParams.topMargin = dp(8);
        column.addView(copyPathButton, copyParams);

        checkUpdateButton = makeButton("Check for updates", BUTTON_SECONDARY,
                new View.OnClickListener() {
                    @Override public void onClick(View view) {
                        startUpdateCheck(true);
                    }
                });
        LinearLayout.LayoutParams checkUpdateParams = matchWrap();
        checkUpdateParams.topMargin = dp(20);
        column.addView(checkUpdateButton, checkUpdateParams);

        TextView logTitle = label("Crash log", 15f, COLOR_TEXT, true);
        LinearLayout.LayoutParams logTitleParams = matchWrap();
        logTitleParams.topMargin = dp(24);
        column.addView(logTitle, logTitleParams);

        TextView logHint = label("Last 120 lines of openzt2-crash.log", 12f, COLOR_SUBTLE, false);
        LinearLayout.LayoutParams logHintParams = matchWrap();
        logHintParams.topMargin = dp(2);
        column.addView(logHint, logHintParams);

        logView = label("", 11f, COLOR_MUTED, false);
        logView.setTypeface(Typeface.create("monospace", Typeface.NORMAL));
        logView.setLineSpacing(dp(3), 1f);
        logView.setPadding(dp(14), dp(12), dp(14), dp(12));
        logView.setBackground(shape(COLOR_SURFACE, COLOR_BORDER, 1, 12));
        LinearLayout.LayoutParams logParams = matchWrap();
        logParams.topMargin = dp(8);
        column.addView(logView, logParams);

        return wrapInScroll(column);
    }

    // ---- Update check ------------------------------------------------------
    // Looks up the latest published GitHub release in the background. Nothing
    // here touches game files, saves or the native library; a newer build only
    // adds the update card on Home and opens the download in the browser.

    private int installedVersionCode() {
        try {
            PackageInfo info = getPackageManager().getPackageInfo(getPackageName(), 0);
            if (Build.VERSION.SDK_INT >= 28) {
                return (int) info.getLongVersionCode();
            }
            return info.versionCode;
        } catch (Exception error) {
            return 0;
        }
    }

    private void startUpdateCheck(final boolean manual) {
        if (updateCheckRunning) {
            if (manual) {
                applyDiagnosticsStatus("Still checking for updates...", TONE_NEUTRAL);
            }
            return;
        }
        long now = SystemClock.elapsedRealtime();
        // elapsedRealtime can be below the throttle window right after boot,
        // so a zero timestamp means "never checked", not "checked long ago".
        if (!manual && lastUpdateCheckMs != 0
                && now - lastUpdateCheckMs < UPDATE_RECHECK_MS) {
            return;
        }
        updateCheckRunning = true;
        lastUpdateCheckMs = now;
        if (manual) {
            applyDiagnosticsStatus("Checking for updates...", TONE_NEUTRAL);
        }
        final int installed = installedVersionCode();
        Thread worker = new Thread(new Runnable() {
            @Override public void run() {
                try {
                    final ReleaseInfo info = fetchLatestRelease();
                    handler.post(new Runnable() {
                        @Override public void run() {
                            updateCheckRunning = false;
                            applyUpdateResult(info, installed, manual);
                        }
                    });
                } catch (final Exception error) {
                    handler.post(new Runnable() {
                        @Override public void run() {
                            updateCheckRunning = false;
                            appendToLog("[java] update check failed: " + error);
                            if (manual) {
                                applyDiagnosticsStatus(
                                        "Could not check for updates: " + describeError(error),
                                        TONE_ERROR);
                            }
                        }
                    });
                }
            }
        }, "openzt2-update-check");
        worker.setDaemon(true);
        worker.start();
    }

    private static class ReleaseInfo {
        int build;
        String tag;
        String assetUrl;
        String pageUrl;
    }

    private ReleaseInfo fetchLatestRelease() throws Exception {
        HttpURLConnection connection = null;
        try {
            connection = (HttpURLConnection) new URL(UPDATE_API_LATEST).openConnection();
            connection.setConnectTimeout(6000);
            connection.setReadTimeout(6000);
            connection.setRequestMethod("GET");
            connection.setInstanceFollowRedirects(true);
            connection.setRequestProperty("Accept", "application/vnd.github+json");
            connection.setRequestProperty("User-Agent", "OpenZT2-Android");
            int status = connection.getResponseCode();
            if (status != 200) {
                throw new Exception("GitHub returned HTTP " + status);
            }
            InputStream in = connection.getInputStream();
            String body;
            try {
                ByteArrayOutputStream buffer = new ByteArrayOutputStream();
                byte[] chunk = new byte[8192];
                int total = 0;
                int read;
                while ((read = in.read(chunk)) != -1) {
                    total += read;
                    if (total > UPDATE_MAX_RESPONSE_BYTES) {
                        throw new Exception("release information was too large");
                    }
                    buffer.write(chunk, 0, read);
                }
                body = new String(buffer.toByteArray(), StandardCharsets.UTF_8);
            } finally {
                try { in.close(); } catch (Exception ignored) {}
            }

            JSONObject json = new JSONObject(body);
            String tag = json.optString("tag_name", "");
            Matcher matcher = UPDATE_TAG_BUILD.matcher(tag);
            if (!matcher.find()) {
                throw new Exception("latest release tag has no build number");
            }
            ReleaseInfo info = new ReleaseInfo();
            info.tag = tag;
            info.build = Integer.parseInt(matcher.group(1));
            String page = json.optString("html_url", "");
            info.pageUrl = isHttpsUrl(page) ? page : UPDATE_RELEASE_PAGE;
            info.assetUrl = pickAssetUrl(json.optJSONArray("assets"), preferredAbiPrefix());
            return info;
        } finally {
            if (connection != null) { connection.disconnect(); }
        }
    }

    /**
     * Asset name prefix for this device's CPU. The app ships 64-bit builds
     * only, so a device that could install it reports arm64-v8a or x86_64.
     */
    private static String preferredAbiPrefix() {
        String[] abis = Build.SUPPORTED_ABIS;
        if (abis != null) {
            for (String abi : abis) {
                if ("arm64-v8a".equals(abi)) { return "openzt2-arm64-"; }
                if ("x86_64".equals(abi)) { return "openzt2-x86_64-"; }
            }
            for (String abi : abis) {
                if (abi == null) { continue; }
                if (abi.startsWith("arm64")) { return "openzt2-arm64-"; }
                if (abi.startsWith("x86_64")) { return "openzt2-x86_64-"; }
            }
        }
        return null;
    }

    private static String pickAssetUrl(JSONArray assets, String prefix) {
        if (assets == null || prefix == null || prefix.length() == 0) { return null; }
        String firstMatch = null;
        for (int i = 0; i < assets.length(); i++) {
            JSONObject asset = assets.optJSONObject(i);
            if (asset == null) { continue; }
            String name = asset.optString("name", "");
            String lower = name.toLowerCase(Locale.ROOT);
            if (!name.startsWith(prefix) || !lower.endsWith(".apk")) { continue; }
            String url = asset.optString("browser_download_url", "");
            if (!isHttpsUrl(url)) { continue; }
            // The small APK is the same build and a far smaller download.
            if (lower.endsWith("-small.apk")) { return url; }
            if (firstMatch == null) { firstMatch = url; }
        }
        return firstMatch;
    }

    private static boolean isHttpsUrl(String value) {
        if (value == null) { return false; }
        String lower = value.toLowerCase(Locale.ROOT);
        return lower.startsWith("https://") && lower.length() > "https://".length();
    }

    private void applyUpdateResult(ReleaseInfo info, int installed, boolean manual) {
        remoteLatestBuild = info.build;
        updatePage = info.pageUrl;
        updateUrl = info.assetUrl;
        appendToLog("[java] update check: installed " + installed + ", latest " + info.build
                + " (" + info.tag + ")");
        if (updateBody == null || updateCard == null || updateButton == null) { return; }
        if (info.build > installed) {
            updateBody.setText("Build " + info.build + " is available. Your saves and game "
                    + "files stay.");
            updateButton.setText(updateUrl != null ? "Download update" : "Open release page");
            updateCard.setVisibility(View.VISIBLE);
            if (manual) {
                applyDiagnosticsStatus("Update available: build " + info.build
                        + ". Open Home to download it.", TONE_SUCCESS);
            }
        } else {
            updateCard.setVisibility(View.GONE);
            if (manual) {
                if (info.build == installed) {
                    applyDiagnosticsStatus("You're on the latest build (build " + installed + ").",
                            TONE_SUCCESS);
                } else {
                    applyDiagnosticsStatus("You're on build " + installed + ", newer than the "
                            + "latest release (build " + info.build + ").", TONE_NEUTRAL);
                }
            }
        }
    }

    private void openUpdate() {
        String target = updateUrl != null ? updateUrl : updatePage;
        if (!isHttpsUrl(target)) { target = UPDATE_RELEASE_PAGE; }
        try {
            Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(target));
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            startActivity(intent);
            appendToLog("[java] opening update link: " + target);
        } catch (Exception error) {
            // No browser on the device: copy the link so it can be pasted elsewhere.
            appendToLog("[java] could not open update link: " + error);
            try {
                ClipboardManager clipboard = (ClipboardManager) getSystemService(
                        Context.CLIPBOARD_SERVICE);
                if (clipboard != null) {
                    clipboard.setPrimaryClip(ClipData.newPlainText("OpenZT2 update link", target));
                    updateBody.setText("Build " + remoteLatestBuild + " is available. No browser "
                            + "opened, so the download link was copied to the clipboard.");
                    return;
                }
            } catch (Exception ignored) {}
            updateBody.setText("Build " + remoteLatestBuild + " is available, but no browser "
                    + "could be opened. The download is on the GitHub releases page.");
        }
    }

    private static String describeError(Exception error) {
        String message = error.getMessage();
        if (message == null || message.trim().length() == 0) {
            return error.getClass().getSimpleName();
        }
        return message;
    }

    // ---- Navigation and shared pieces --------------------------------------

    private LinearLayout buildBottomNav() {
        LinearLayout nav = new LinearLayout(this);
        nav.setOrientation(LinearLayout.VERTICAL);
        nav.setBackgroundColor(COLOR_BG);

        View divider = new View(this);
        divider.setBackgroundColor(COLOR_BORDER);
        nav.addView(divider, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(1)));

        bottomNavRow = new LinearLayout(this);
        bottomNavRow.setOrientation(LinearLayout.HORIZONTAL);
        bottomNavRow.setGravity(Gravity.CENTER_VERTICAL);
        bottomNavRow.setMinimumHeight(dp(63));
        nav.addView(bottomNavRow, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(63)));

        String[] labels = {"Home", "Game files", "Diagnostics"};
        for (int i = 0; i < labels.length; i++) {
            final int tab = i;
            LinearLayout item = new LinearLayout(this);
            item.setOrientation(LinearLayout.VERTICAL);
            item.setGravity(Gravity.CENTER);
            item.setClickable(true);
            item.setFocusable(true);
            item.setContentDescription(labels[i]);
            Drawable ripple = new RippleDrawable(ColorStateList.valueOf(0x22FFFFFF),
                    new ColorDrawable(Color.TRANSPARENT), null);
            item.setBackground(ripple);
            item.setOnClickListener(new View.OnClickListener() {
                @Override public void onClick(View view) { switchTab(tab, true); }
            });
            item.setPadding(dp(2), dp(4), dp(2), dp(4));

            FrameLayout iconWrap = new FrameLayout(this);
            iconWrap.setLayoutParams(new LinearLayout.LayoutParams(dp(44), dp(26)));
            IconView icon = new IconView(this);
            icon.setIcon(i == TAB_HOME ? IconView.ICON_HOME
                    : i == TAB_FILES ? IconView.ICON_FOLDER : IconView.ICON_PULSE);
            FrameLayout.LayoutParams iconParams = new FrameLayout.LayoutParams(dp(20), dp(20));
            iconParams.gravity = Gravity.CENTER;
            iconWrap.addView(icon, iconParams);
            item.addView(iconWrap);

            TextView label = label(labels[i], 11f, COLOR_MUTED, true);
            // One line that shrinks to fit its third of the bar, so larger
            // system font settings never push the tab labels into each other.
            label.setMaxLines(1);
            label.setGravity(Gravity.CENTER);
            label.setAutoSizeTextTypeUniformWithConfiguration(
                    9, 11, 1, TypedValue.COMPLEX_UNIT_SP);
            LinearLayout.LayoutParams labelParams = new LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT);
            labelParams.topMargin = dp(2);
            item.addView(label, labelParams);

            navItems[i] = item;
            navIconWraps[i] = iconWrap;
            navIcons[i] = icon;
            navLabels[i] = label;
            bottomNavRow.addView(item, new LinearLayout.LayoutParams(
                    0, LinearLayout.LayoutParams.MATCH_PARENT, 1f));
        }
        return nav;
    }

    private void switchTab(int tab, boolean animate) {
        if (tab < 0 || tab >= screens.length) { return; }
        activeTab = tab;
        for (int i = 0; i < screens.length; i++) {
            boolean selected = i == tab;
            screens[i].setVisibility(selected ? View.VISIBLE : View.GONE);
            navItems[i].setSelected(selected);
            navIcons[i].setTint(selected ? COLOR_ACCENT_TEXT : COLOR_MUTED);
            navLabels[i].setTextColor(selected ? COLOR_TEXT : COLOR_MUTED);
            navIconWraps[i].setBackground(selected
                    ? shape(COLOR_ACCENT_SOFT, 0, 0, 13)
                    : new ColorDrawable(Color.TRANSPARENT));
        }
        if (animate) {
            View screen = screens[tab];
            screen.animate().cancel();
            screen.setAlpha(0f);
            screen.setTranslationY(dp(8));
            screen.animate().alpha(1f).translationY(0f).setDuration(160).start();
        }
    }

    private interface ButtonStyle {
        int fill();
        int pressedFill();
        int stroke();
        int text();
        int ripple();
    }

    private static final ButtonStyle BUTTON_PRIMARY = new ButtonStyle() {
        @Override public int fill() { return COLOR_ACCENT; }
        @Override public int pressedFill() { return COLOR_ACCENT_PRESSED; }
        @Override public int stroke() { return 0; }
        @Override public int text() { return Color.WHITE; }
        @Override public int ripple() { return 0x40FFFFFF; }
    };

    private static final ButtonStyle BUTTON_SECONDARY = new ButtonStyle() {
        @Override public int fill() { return COLOR_SURFACE_RAISED; }
        @Override public int pressedFill() { return COLOR_SURFACE_HIGH; }
        @Override public int stroke() { return COLOR_BORDER_STRONG; }
        @Override public int text() { return COLOR_TEXT; }
        @Override public int ripple() { return 0x338FD3A8; }
    };

    private static final ButtonStyle BUTTON_GHOST = new ButtonStyle() {
        @Override public int fill() { return Color.TRANSPARENT; }
        @Override public int pressedFill() { return COLOR_SURFACE_RAISED; }
        @Override public int stroke() { return COLOR_BORDER; }
        @Override public int text() { return COLOR_ACCENT_TEXT; }
        @Override public int ripple() { return 0x338FD3A8; }
    };

    private static final ButtonStyle BUTTON_DANGER = new ButtonStyle() {
        @Override public int fill() { return Color.TRANSPARENT; }
        @Override public int pressedFill() { return 0xFF2A1C18; }
        @Override public int stroke() { return 0xFF4A2F29; }
        @Override public int text() { return COLOR_ERROR; }
        @Override public int ripple() { return 0x33E58A74; }
    };

    private TextView makeButton(String text, final ButtonStyle style, View.OnClickListener click) {
        TextView button = new TextView(this);
        button.setText(text);
        button.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f);
        button.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        button.setTextColor(style.text());
        button.setGravity(Gravity.CENTER);
        button.setIncludeFontPadding(false);
        button.setMinHeight(dp(50));
        button.setPadding(dp(16), dp(13), dp(16), dp(13));
        button.setClickable(true);
        button.setFocusable(true);
        button.setBackground(pressedBackground(style.fill(), style.pressedFill(), style.stroke(),
                12, style.ripple()));
        button.setOnClickListener(click);
        return button;
    }

    private LinearLayout buildStatusBanner() {
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.TOP);
        row.setPadding(dp(12), dp(11), dp(12), dp(11));
        row.setBackground(shape(COLOR_SURFACE_RAISED, COLOR_BORDER, 1, 12));

        IconView icon = new IconView(this);
        LinearLayout.LayoutParams iconParams = new LinearLayout.LayoutParams(dp(20), dp(20));
        iconParams.topMargin = dp(1);
        row.addView(icon, iconParams);

        TextView text = label("", 13f, COLOR_TEXT, false);
        text.setLineSpacing(dp(2), 1f);
        text.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        LinearLayout.LayoutParams textParams = new LinearLayout.LayoutParams(0,
                LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
        textParams.setMarginStart(dp(10));
        row.addView(text, textParams);
        return row;
    }

    private LinearLayout newScreenColumn() {
        LinearLayout column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setPadding(dp(20), dp(20), dp(20), dp(28));
        pageColumns.add(column);
        return column;
    }

    private ScrollView wrapInScroll(LinearLayout column) {
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.setClipToPadding(false);
        // Let the scroll view itself take initial focus. Otherwise it jumps
        // straight to the first button when a destination becomes visible,
        // hiding the screen heading at the top.
        scroll.setFocusable(true);
        scroll.setFocusableInTouchMode(true);
        scroll.setDescendantFocusability(ViewGroup.FOCUS_AFTER_DESCENDANTS);
        scroll.addView(column, new ScrollView.LayoutParams(
                ScrollView.LayoutParams.MATCH_PARENT, ScrollView.LayoutParams.WRAP_CONTENT));
        return scroll;
    }

    private TextView label(String value, float sizeSp, int color, boolean medium) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(TypedValue.COMPLEX_UNIT_SP, sizeSp);
        view.setTextColor(color);
        view.setTypeface(Typeface.create(medium ? "sans-serif-medium" : "sans-serif",
                Typeface.NORMAL));
        view.setIncludeFontPadding(false);
        return view;
    }

    private LinearLayout.LayoutParams matchWrap() {
        return new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
    }

    private LinearLayout.LayoutParams wrapParams() {
        return new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT);
    }

    private GradientDrawable shape(int fill, int stroke, int strokeDp, int radiusDp) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setShape(GradientDrawable.RECTANGLE);
        drawable.setColor(fill);
        drawable.setCornerRadius(dp(radiusDp));
        if (stroke != 0 && strokeDp > 0) {
            drawable.setStroke(dp(strokeDp), stroke);
        }
        return drawable;
    }

    private Drawable pressedBackground(int fill, int pressedFill, int stroke, int radiusDp,
                                       int rippleColor) {
        GradientDrawable normal = shape(fill, stroke, stroke == 0 ? 0 : 1, radiusDp);
        GradientDrawable pressed = shape(pressedFill, stroke, stroke == 0 ? 0 : 1, radiusDp);
        android.graphics.drawable.StateListDrawable states =
                new android.graphics.drawable.StateListDrawable();
        states.addState(new int[]{android.R.attr.state_pressed}, pressed);
        states.addState(new int[]{}, normal);
        return new RippleDrawable(ColorStateList.valueOf(rippleColor), states, null);
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    // ---- Validation and UI state ------------------------------------------

    private void updateFileStatus() {
        try {
            Validation validation = validateInstallation();
            renderValidation(validation);
            if (importInProgress) { return; }
            if (validation.ok) {
                String msg = "All game files are present. Tap Start game.";
                applyFilesStatus(msg, TONE_SUCCESS);
                applyDiagnosticsStatus(validation.summaryLine(), TONE_SUCCESS);
            } else {
                applyFilesStatus(validation.userMessage(), TONE_ERROR);
                applyDiagnosticsStatus(validation.summaryLine(), TONE_WARNING);
            }
        } catch (Exception error) {
            applyFilesStatus("Could not check the game files: " + error, TONE_ERROR);
        }
    }

    private void renderValidation(Validation validation) {
        int readyCount = validation.present.size();
        boolean ready = validation.ok;
        homeStatusCard.setBackground(shape(ready ? 0xFF111E17 : COLOR_SURFACE,
                ready ? 0xFF24412E : COLOR_BORDER, 1, 18));
        homeStatusIcon.setIcon(ready ? IconView.ICON_CHECK_CIRCLE : IconView.ICON_ALERT_CIRCLE);
        homeStatusIcon.setTint(ready ? COLOR_SUCCESS : COLOR_WARNING);
        homeStatusTitle.setText(ready ? "Ready to play" : "Game files needed");
        homeStatusBody.setText(ready
                ? "All three required archives are present and readable."
                : readyCount + " of 3 required archives ready. Add the missing files in Game files.");
        homeOpenFilesButton.setVisibility(ready ? View.GONE : View.VISIBLE);
        startButton.setEnabled(ready);
        startButton.setAlpha(ready ? 1f : 0.42f);
        startButton.setClickable(ready);

        filesSummaryIcon.setIcon(ready ? IconView.ICON_CHECK_CIRCLE : IconView.ICON_ALERT_CIRCLE);
        filesSummaryIcon.setTint(ready ? COLOR_SUCCESS : COLOR_WARNING);
        filesSummaryTitle.setText(readyCount + " of 3 required files ready");

        for (int i = 0; i < REQUIRED.length; i++) {
            String state = "Missing";
            int tone = TONE_WARNING;
            for (String line : validation.lines) {
                if (line.startsWith("OK " + REQUIRED[i])) {
                    state = "Ready";
                    tone = TONE_SUCCESS;
                    break;
                }
                if (line.startsWith("BAD " + REQUIRED[i])) {
                    state = "Invalid";
                    tone = TONE_ERROR;
                } else if (line.startsWith("UNREADABLE") && state.equals("Missing")) {
                    state = "Unavailable";
                    tone = TONE_ERROR;
                }
            }
            fileStateLabels[i].setText(state);
            fileStateLabels[i].setTextColor(tone == TONE_SUCCESS ? COLOR_SUCCESS
                    : tone == TONE_ERROR ? COLOR_ERROR : COLOR_WARNING);
            fileStateIcons[i].setIcon(tone == TONE_SUCCESS
                    ? IconView.ICON_CHECK_CIRCLE : IconView.ICON_ALERT_CIRCLE);
            fileStateIcons[i].setTint(tone == TONE_SUCCESS ? COLOR_SUCCESS
                    : tone == TONE_ERROR ? COLOR_ERROR : COLOR_WARNING);
        }

        int extras = 0;
        for (String line : validation.lines) {
            if (line.startsWith("OK ") && line.contains(" extra .z2f archive")) {
                try {
                    extras = Integer.parseInt(line.substring(3, line.indexOf(" extra")));
                } catch (Exception ignored) {}
            }
        }
        if (extras > 0) {
            filesExtras.setVisibility(View.VISIBLE);
            filesExtras.setText(extras == 1
                    ? "1 extra archive will load too"
                    : extras + " extra archives will load too");
        } else {
            filesExtras.setVisibility(View.GONE);
        }
        reportView.setText(validation.report());
    }

    private void applyFilesStatus(String text, int tone) {
        applyStatusBanner(filesStatusIcon, filesStatusText, text, tone);
    }

    private void applyDiagnosticsStatus(String text, int tone) {
        applyStatusBanner(diagnosticsStatusIcon, diagnosticsStatusText, text, tone);
    }

    private void applyStatusBanner(IconView icon, TextView text, String message, int tone) {
        if (icon == null || text == null) { return; }
        icon.setIcon(tone == TONE_SUCCESS ? IconView.ICON_CHECK_CIRCLE
                : tone == TONE_NEUTRAL ? IconView.ICON_INFO : IconView.ICON_ALERT_CIRCLE);
        icon.setTint(tone == TONE_SUCCESS ? COLOR_SUCCESS
                : tone == TONE_ERROR ? COLOR_ERROR
                : tone == TONE_WARNING ? COLOR_WARNING : COLOR_ACCENT_TEXT);
        text.setText(message);
    }

    private static int toneForMessage(String text) {
        if (text == null) { return TONE_NEUTRAL; }
        if (text.startsWith("Yes it does.") || text.startsWith("All game files")
                || text.startsWith("Log cleared.") || text.startsWith("Folder path copied.")
                || text.startsWith("Log folder:")) {
            return TONE_SUCCESS;
        }
        if (text.startsWith("No it doesn't") || text.startsWith("Could not")
                || text.startsWith("No writable") || text.startsWith("No folder")
                || text.startsWith("No files") || text.startsWith("This device has no")
                || text.startsWith("Game files are not ready") || text.startsWith("Missing ")
                || text.startsWith("Bad ") || text.startsWith("Unreadable ")
                || text.startsWith("The game's native")) {
            return TONE_ERROR;
        }
        return TONE_NEUTRAL;
    }

    // ---- Installation validation -------------------------------------------
    // The native entry point must never run with a broken install: it only
    // gets here when every required .z2f is present, non-empty and readable,
    // and its ZIP header is intact. Anything else is shown here, in Java,
    // with the exact file to fix.

    private static class Validation {
        boolean ok;
        String directory = "";
        final List<String> present = new ArrayList<String>();
        final List<String> lines = new ArrayList<String>();

        String summaryLine() {
            return ok ? "install OK, " + present.size() + " archive(s) ready"
                    : "install NOT ready";
        }

        String userMessage() {
            StringBuilder out = new StringBuilder("Game files are not ready. Fix these, then try Start game again:\n");
            for (String line : lines) {
                if (line.startsWith("MISSING") || line.startsWith("BAD") || line.startsWith("UNREADABLE")) {
                    out.append(line).append("\n");
                }
            }
            out.append("Folder checked: ").append(directory);
            return out.toString();
        }

        String report() {
            StringBuilder out = new StringBuilder("Compatibility report\nFolder: " + directory + "\n");
            for (String line : lines) { out.append(line).append("\n"); }
            out.append(ok ? "Ready to launch." : "Not ready. Fix the lines above.");
            return out.toString();
        }

        void logStages() {
            for (String line : lines) { appendToLogStatic(line); }
        }
    }

    private Validation validateInstallation() {
        Validation validation = new Validation();
        File dir = archiveTarget();
        if (dir == null) {
            validation.lines.add("UNREADABLE app folder is not available");
            return validation;
        }
        validation.directory = dir.getAbsolutePath();
        boolean allOk = true;
        for (String required : REQUIRED) {
            File file = new File(dir, required);
            if (!file.exists()) {
                validation.lines.add("MISSING " + required + " - copy it into the app folder");
                allOk = false;
                continue;
            }
            long size = file.length();
            if (size <= 0) {
                validation.lines.add("BAD " + required + " is empty (0 bytes) - copy it again");
                allOk = false;
                continue;
            }
            String problem = checkReadableZipHeader(file);
            if (problem != null) {
                validation.lines.add("BAD " + required + " " + problem);
                allOk = false;
                continue;
            }
            validation.present.add(required);
            validation.lines.add("OK " + required + " (" + size + " bytes)");
        }
        // Any other .z2f files (expansions) are loaded after the base set in
        // alphabetical order; they enrich the game but are not required here.
        File[] entries = dir.listFiles();
        int extra = 0;
        if (entries != null) {
            for (File entry : entries) {
                String name = entry.getName();
                if (name.toLowerCase(Locale.ROOT).endsWith(".z2f")
                        && !isRequired(name)) {
                    extra++;
                }
            }
        }
        if (extra > 0) {
            validation.lines.add("OK " + extra + " extra .z2f archive(s) found and will load");
        }
        validation.ok = allOk;
        return validation;
    }

    private static boolean isRequired(String name) {
        for (String required : REQUIRED) {
            if (required.equalsIgnoreCase(name)) { return true; }
        }
        return false;
    }

    // The original game keeps this loose UI descriptor next to the archives.
    // The UI loader needs it for the tooltip root, so it is imported as well.
    private static boolean isLooseGameFile(String name) {
        return name.equalsIgnoreCase("ztapp4.xml");
    }

    private String checkReadableZipHeader(File file) {
        FileInputStream in = null;
        try {
            in = new FileInputStream(file);
            byte[] header = new byte[4];
            int read = in.read(header);
            if (read < 4) { return "is truncated"; }
            // .z2f archives are ZIP files: local file header PK\x03\x04, or
            // an empty archive PK\x05\x06. Anything else means a bad copy.
            boolean zip = header[0] == 'P' && header[1] == 'K'
                    && ((header[2] == 3 && header[3] == 4)
                        || (header[2] == 5 && header[3] == 6));
            if (!zip) { return "is not a ZIP archive (bad header) - copy it again"; }
            return null;
        } catch (Exception error) {
            return "cannot be read: " + error;
        } finally {
            if (in != null) { try { in.close(); } catch (Exception ignored) {} }
        }
    }

    private void clearGameModeMarker() {
        try { new File(logDir(), "game-mode.txt").delete(); } catch (Exception ignored) {}
    }

    private void appendToDetailLog(Validation validation) {
        for (String line : validation.lines) { appendToLog(line); }
    }

    private static void appendToLogStatic(String line) {
        // Validation runs on the UI thread before START; the instance method
        // needs an Activity context, so write through the same file helper.
        appendLogLineToFile(line);
    }

    private static volatile File logFileStatic;

    private static void appendLogLineToFile(String line) {
        FileOutputStream out = null;
        try {
            File dir = logDirStatic();
            if (dir == null) { return; }
            out = new FileOutputStream(new File(dir, "openzt2-crash.log"), true);
            out.write((line + "\n").getBytes("UTF-8"));
            out.flush();
        } catch (Exception ignored) {
        } finally {
            if (out != null) { try { out.close(); } catch (Exception ignored) {} }
        }
    }

    private static File logDirStatic() {
        // The launcher instance sets this in onCreate before any validation.
        return logFileStatic;
    }

    @Override
    protected void onResume() {
        super.onResume();
        clearGameModeMarker();
        if (watchdogArmed) {
            handler.removeCallbacks(watchdog);
            handler.postDelayed(watchdog, 1500);
        }
        if (logView != null) { refreshLog(); }
        updateFileStatus();
        startUpdateCheck(false);
    }

    @Override
    protected void onDestroy() {
        handler.removeCallbacks(watchdog);
        super.onDestroy();
    }

    private File logDir() {
        File dir = getExternalFilesDir(null);
        if (dir == null) { dir = getFilesDir(); }
        return dir;
    }

    private String readCrashLog() {
        try {
            File file = new File(logDir(), "openzt2-crash.log");
            return readFile(file);
        } catch (Exception ignored) {
            return "";
        }
    }

    private void appendToLog(String line) {
        java.io.FileOutputStream out = null;
        try {
            out = new java.io.FileOutputStream(new File(logDir(), "openzt2-crash.log"), true);
            out.write((line + "\n").getBytes("UTF-8"));
            out.flush();
        } catch (Exception ignored) {
        } finally {
            if (out != null) { try { out.close(); } catch (Exception ignored) {} }
        }
    }

    private void pickFolder() {
        try {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                    | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION
                    | Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
            startActivityForResult(intent, REQUEST_PICK_FOLDER);
        } catch (Exception error) {
            setStatus("This device has no folder picker: " + error);
        }
    }

    private void pickFiles() {
        try {
            Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            intent.setType("*/*");
            intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION
                    | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
            startActivityForResult(intent, REQUEST_PICK_FILES);
        } catch (Exception error) {
            setStatus("This device has no file picker: " + error);
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (resultCode != Activity.RESULT_OK || data == null) {
            // onResume refreshes the status right after this callback, so post
            // the cancellation notice to land once that refresh has finished.
            handler.post(new Runnable() {
                @Override public void run() { setStatus("Import cancelled."); }
            });
            return;
        }
        final File destination = archiveTarget();
        if (requestCode == REQUEST_PICK_FOLDER) {
            final Uri tree = data.getData();
            if (tree == null) { setStatus("No folder was picked."); return; }
            try { getContentResolver().takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION); }
            catch (Exception ignored) {}
            importInProgress = true;
            setStatus("Searching the folder for .z2f archives...");
            new Thread(new Runnable() {
                @Override public void run() { importTree(tree, destination); }
            }).start();
        } else if (requestCode == REQUEST_PICK_FILES) {
            final List<Uri> picked = new ArrayList<Uri>();
            ClipData clip = data.getClipData();
            if (clip != null) {
                for (int i = 0; i < clip.getItemCount(); i++) {
                    if (clip.getItemAt(i).getUri() != null) { picked.add(clip.getItemAt(i).getUri()); }
                }
            } else if (data.getData() != null) {
                picked.add(data.getData());
            }
            if (picked.isEmpty()) { setStatus("No files were picked."); return; }
            for (Uri uri : picked) {
                try { getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION); }
                catch (Exception ignored) {}
            }
            importInProgress = true;
            setStatus("Checking the selected files...");
            new Thread(new Runnable() {
                @Override public void run() { importFiles(picked, destination); }
            }).start();
        }
    }

    private File archiveTarget() {
        File target = getExternalFilesDir(null);
        if (target == null) { target = getFilesDir(); }
        if (target != null) { target.mkdirs(); }
        return target;
    }

    private static class FoundArchive {
        final Uri uri; final String name;
        FoundArchive(Uri uri, String name) { this.uri = uri; this.name = name; }
    }

    private void importTree(Uri tree, File target) {
        if (target == null) {
            importInProgress = false;
            setStatus("No writable app folder is available.");
            return;
        }
        List<FoundArchive> found = new ArrayList<FoundArchive>();
        int[] visited = {0};
        try {
            String rootId = DocumentsContract.getTreeDocumentId(tree);
            collect(tree, rootId, found, 0, visited);
        } catch (Exception error) {
            importInProgress = false;
            setStatus("Could not read that folder: " + error);
            return;
        }
        if (found.isEmpty()) {
            importInProgress = false;
            setStatus("No it doesn't. No .z2f game files inside that folder. Pick the Zoo Tycoon 2 folder that contains Game Files, or use Pick .z2f files.");
            return;
        }
        copyAll(found, target);
    }

    private void importFiles(List<Uri> picked, File target) {
        if (target == null) {
            importInProgress = false;
            setStatus("No writable app folder is available.");
            return;
        }
        List<FoundArchive> found = new ArrayList<FoundArchive>();
        for (Uri uri : picked) {
            String name = displayName(uri);
            if (name != null && (name.toLowerCase(Locale.ROOT).endsWith(".z2f")
                    || isLooseGameFile(name))) {
                found.add(new FoundArchive(uri, name));
            }
        }
        if (found.isEmpty()) {
            importInProgress = false;
            setStatus("No it doesn't. Those files are not .z2f game archives. Pick x300_000.z2f, x301_000.z2f and x302_000.z2f.");
            return;
        }
        copyAll(found, target);
    }

    private String displayName(Uri uri) {
        String[] columns = {DocumentsContract.Document.COLUMN_DISPLAY_NAME};
        Cursor cursor = null;
        try {
            cursor = getContentResolver().query(uri, columns, null, null, null);
            if (cursor != null && cursor.moveToFirst()) { return cursor.getString(0); }
        } catch (Exception ignored) {
        } finally {
            if (cursor != null) { cursor.close(); }
        }
        String path = uri.getLastPathSegment();
        return path == null ? null : path;
    }

    private void copyAll(List<FoundArchive> found, final File target) {
        int copied = 0; int failed = 0; int archives = 0;
        for (int i = 0; i < found.size(); i++) {
            FoundArchive archive = found.get(i);
            setStatus("Copying " + (i + 1) + "/" + found.size() + " - " + archive.name);
            File out = new File(target, archive.name);
            InputStream in = null; OutputStream os = null;
            try {
                in = getContentResolver().openInputStream(archive.uri);
                os = new FileOutputStream(out);
                if (in == null) { failed++; continue; }
                byte[] buffer = new byte[1 << 20];
                int read;
                while ((read = in.read(buffer)) > 0) { os.write(buffer, 0, read); }
                copied++;
                if (archive.name.toLowerCase(Locale.ROOT).endsWith(".z2f")) { archives++; }
            } catch (Exception error) {
                failed++; out.delete();
            } finally {
                try { if (in != null) in.close(); } catch (Exception ignored) {}
                try { if (os != null) os.close(); } catch (Exception ignored) {}
            }
        }
        StringBuilder message = new StringBuilder();
        if (archives > 0) { message.append("Yes it does. "); } else { message.append("No it doesn't. "); }
        message.append(archives).append(" .z2f game archive(s) imported");
        if (failed > 0) { message.append(", ").append(failed).append(" failed"); }
        if (archives > 0) { message.append(". Now tap Start game."); }
        importInProgress = false;
        setStatus(message.toString());
    }

    private void collect(Uri tree, String parentId, List<FoundArchive> out, int depth, int[] visited) {
        if (depth > 12 || out.size() >= 1024 || visited[0] >= 4000) { return; }
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, parentId);
        String[] columns = {
                DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE,
        };
        Cursor cursor = null;
        try {
            cursor = getContentResolver().query(children, columns, null, null, null);
            if (cursor == null) { return; }
            while (cursor.moveToNext()) {
                if (++visited[0] > 4000 || out.size() >= 1024) { return; }
                String id = cursor.getString(0);
                String name = cursor.getString(1);
                String mime = cursor.getString(2);
                if (DocumentsContract.Document.MIME_TYPE_DIR.equals(mime)) {
                    collect(tree, id, out, depth + 1, visited);
                } else if (name != null && (name.toLowerCase(Locale.ROOT).endsWith(".z2f")
                        || isLooseGameFile(name))) {
                    out.add(new FoundArchive(DocumentsContract.buildDocumentUriUsingTree(tree, id), name));
                }
            }
        } catch (Exception ignored) {
        } finally {
            if (cursor != null) { cursor.close(); }
        }
    }

    private void setStatus(final String text) {
        runOnUiThread(new Runnable() {
            @Override public void run() {
                int tone = toneForMessage(text);
                applyFilesStatus(text, tone);
                applyDiagnosticsStatus(text, tone);
                if (text.startsWith("Yes it does.")) { updateFileStatus(); }
            }
        });
    }

    private void refreshLog() {
        try {
            String text = readCrashLog();
            if (text.length() == 0) {
                logView.setText("No log entries yet.\nStart the game once and any crash report will appear here.");
            } else {
                logView.setText(text);
            }
        } catch (Exception ignored) {
            logView.setText("Could not read the crash log.");
        }
    }

    private String readFile(java.io.File file) {
        StringBuilder out = new StringBuilder();
        java.io.BufferedReader reader = null;
        try {
            reader = new java.io.BufferedReader(new java.io.FileReader(file));
            String line;
            java.util.ArrayDeque<String> tail = new java.util.ArrayDeque<String>();
            int shown = 0;
            while ((line = reader.readLine()) != null) {
                tail.addLast(line);
                if (tail.size() > 120) { tail.pollFirst(); }
                shown++;
            }
            for (String s : tail) { out.append(s).append("\n"); }
            if (shown > 120) { out.append("... earlier lines hidden\n"); }
        } catch (Exception ignored) {
            return "";
        } finally {
            if (reader != null) { try { reader.close(); } catch (Exception ignored) {} }
        }
        return out.toString();
    }

    /**
     * Small stroke icon drawn on a 24-unit grid. Keeping the icons in code
     * avoids a drawable dependency and keeps the launcher building with the
     * no-Gradle package script.
     */
    private static class IconView extends View {
        static final int ICON_HOME = 0;
        static final int ICON_FOLDER = 1;
        static final int ICON_PULSE = 2;
        static final int ICON_CHECK_CIRCLE = 3;
        static final int ICON_ALERT_CIRCLE = 4;
        static final int ICON_INFO = 5;
        static final int ICON_DOWNLOAD = 6;

        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Path path = new Path();
        private int icon = ICON_INFO;

        IconView(Context context) {
            super(context);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeCap(Paint.Cap.ROUND);
            paint.setStrokeJoin(Paint.Join.ROUND);
            paint.setStrokeWidth(1.75f);
            paint.setColor(COLOR_TEXT);
            setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        }

        void setIcon(int icon) {
            this.icon = icon;
            invalidate();
        }

        void setTint(int color) {
            if (paint.getColor() != color) {
                paint.setColor(color);
                invalidate();
            }
        }

        @Override protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            float size = Math.min(getWidth(), getHeight());
            if (size <= 0f) { return; }
            canvas.save();
            canvas.translate((getWidth() - size) / 2f, (getHeight() - size) / 2f);
            canvas.scale(size / 24f, size / 24f);
            paint.setStyle(Paint.Style.STROKE);
            path.reset();
            switch (icon) {
                case ICON_HOME:
                    path.moveTo(3f, 10.8f);
                    path.lineTo(12f, 3.8f);
                    path.lineTo(21f, 10.8f);
                    canvas.drawPath(path, paint);
                    path.reset();
                    path.moveTo(5.5f, 9.5f);
                    path.lineTo(5.5f, 19.5f);
                    path.lineTo(18.5f, 19.5f);
                    path.lineTo(18.5f, 9.5f);
                    canvas.drawPath(path, paint);
                    path.reset();
                    path.moveTo(9.8f, 19.5f);
                    path.lineTo(9.8f, 14f);
                    path.lineTo(14.2f, 14f);
                    path.lineTo(14.2f, 19.5f);
                    canvas.drawPath(path, paint);
                    break;
                case ICON_FOLDER:
                    path.moveTo(3f, 7.2f);
                    path.lineTo(3f, 18.2f);
                    path.quadTo(3f, 19.6f, 4.4f, 19.6f);
                    path.lineTo(19.6f, 19.6f);
                    path.quadTo(21f, 19.6f, 21f, 18.2f);
                    path.lineTo(21f, 9.4f);
                    path.quadTo(21f, 8f, 19.6f, 8f);
                    path.lineTo(11.3f, 8f);
                    path.lineTo(9.3f, 5.8f);
                    path.lineTo(4.4f, 5.8f);
                    path.quadTo(3f, 5.8f, 3f, 7.2f);
                    canvas.drawPath(path, paint);
                    break;
                case ICON_PULSE:
                    path.moveTo(2.8f, 12.2f);
                    path.lineTo(7.2f, 12.2f);
                    path.lineTo(9.6f, 5.6f);
                    path.lineTo(14f, 18.6f);
                    path.lineTo(16.4f, 12.2f);
                    path.lineTo(21.2f, 12.2f);
                    canvas.drawPath(path, paint);
                    break;
                case ICON_CHECK_CIRCLE:
                    canvas.drawCircle(12f, 12f, 9f, paint);
                    path.moveTo(8f, 12.2f);
                    path.lineTo(11f, 15.2f);
                    path.lineTo(16.2f, 9.4f);
                    canvas.drawPath(path, paint);
                    break;
                case ICON_ALERT_CIRCLE:
                    canvas.drawCircle(12f, 12f, 9f, paint);
                    canvas.drawLine(12f, 7.6f, 12f, 13f, paint);
                    paint.setStyle(Paint.Style.FILL);
                    canvas.drawCircle(12f, 16.3f, 1.15f, paint);
                    break;
                case ICON_DOWNLOAD:
                    path.moveTo(12f, 4.2f);
                    path.lineTo(12f, 14.4f);
                    canvas.drawPath(path, paint);
                    path.reset();
                    path.moveTo(7.8f, 10.4f);
                    path.lineTo(12f, 14.6f);
                    path.lineTo(16.2f, 10.4f);
                    canvas.drawPath(path, paint);
                    path.reset();
                    path.moveTo(5f, 19.2f);
                    path.lineTo(19f, 19.2f);
                    canvas.drawPath(path, paint);
                    break;
                case ICON_INFO:
                default:
                    canvas.drawCircle(12f, 12f, 9f, paint);
                    canvas.drawLine(12f, 11f, 12f, 16.2f, paint);
                    paint.setStyle(Paint.Style.FILL);
                    canvas.drawCircle(12f, 7.8f, 1.15f, paint);
                    break;
            }
            canvas.restore();
        }
    }
}
