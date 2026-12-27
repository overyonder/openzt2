package com.fanomdev.openzt2;

import android.app.NativeActivity;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;

import java.io.File;
import java.io.FileOutputStream;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/**
 * Game process.
 *
 * <p>Launched by {@link LauncherActivity} into its own process so the game gets
 * a fresh event loop. The flag is set before {@code super.onCreate} because
 * that call enters the native {@code android_main}.</p>
 */
public class GameActivity extends NativeActivity {
    private static volatile boolean gameMode = false;

    /**
     * Whether the phone's status bar is hidden while the game runs. The game
     * pads its own HUD against the system bars, but the top of the screen is
     * where the authored save/settings buttons sit, and a visible status bar
     * covers and swallows taps on them. Default is hidden; the in-game settings
     * panel can turn it back on.
     */
    private volatile boolean statusBarHidden = true;

    /**
     * Whether a swipe is allowed to reveal the status bar. When off, the bar is
     * hidden again as soon as the system shows it, so dragging near the top of
     * the screen cannot leave it covering the game's buttons.
     */
    private volatile boolean statusBarRevealBlocked = true;

    /** Read by the Rust entry point to choose the game instead of the launcher. */
    public static boolean isGameMode() {
        return gameMode;
    }

    /**
     * Applies the phone status-bar policy. Called from the game through JNI on
     * the render thread, so it hops to the UI thread.
     */
    public void applySystemBars(final boolean hideStatusBar, final boolean blockReveal) {
        statusBarHidden = hideStatusBar;
        statusBarRevealBlocked = blockReveal;
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                applySystemBarsOnUiThread();
            }
        });
    }

    private void applySystemBarsOnUiThread() {
        Window window = getWindow();
        if (window == null) {
            return;
        }
        View decor = window.getDecorView();
        if (decor == null) {
            return;
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            // Hidden: draw edge to edge so the game uses the whole screen.
            // Visible: let the system reserve the bar's height, so the game's
            // own top row moves below it instead of hiding underneath.
            window.setDecorFitsSystemWindows(!statusBarHidden);
            WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                if (statusBarHidden) {
                    controller.hide(WindowInsets.Type.statusBars());
                    controller.setSystemBarsBehavior(
                            WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                } else {
                    controller.show(WindowInsets.Type.statusBars());
                }
            }
        } else {
            int flags = statusBarHidden
                    ? View.SYSTEM_UI_FLAG_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | (statusBarRevealBlocked
                            ? View.SYSTEM_UI_FLAG_IMMERSIVE
                            : View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY)
                    : 0;
            decor.setSystemUiVisibility(flags);
        }
        if (statusBarRevealBlocked) {
            installStatusBarRehide(decor);
        }
    }

    /**
     * Hides the status bar again whenever the system reveals it. Android always
     * allows a swipe to show a hidden bar; re-hiding it is the only way to keep
     * it off the game's top row of buttons. The system still draws it for the
     * moment of the swipe, which also gives the player a clock and battery.
     */
    private void installStatusBarRehide(final View decor) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            decor.setOnApplyWindowInsetsListener(new View.OnApplyWindowInsetsListener() {
                @Override
                public WindowInsets onApplyWindowInsets(View view, WindowInsets insets) {
                    if (statusBarHidden
                            && statusBarRevealBlocked
                            && insets.isVisible(WindowInsets.Type.statusBars())) {
                        Window window = getWindow();
                        WindowInsetsController controller = window == null
                                ? null
                                : window.getInsetsController();
                        if (controller != null) {
                            controller.hide(WindowInsets.Type.statusBars());
                        }
                    }
                    return insets;
                }
            });
            decor.requestApplyInsets();
        } else {
            decor.setOnSystemUiVisibilityChangeListener(new View.OnSystemUiVisibilityChangeListener() {
                @Override
                public void onSystemUiVisibilityChange(int visibility) {
                    if (statusBarHidden
                            && statusBarRevealBlocked
                            && (visibility & View.SYSTEM_UI_FLAG_FULLSCREEN) == 0) {
                        applySystemBarsOnUiThread();
                    }
                }
            });
        }
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        // Leaving and returning to the game, such as after the system dialog
        // for a permission, restores the system bars.
        if (hasFocus) {
            applySystemBarsOnUiThread();
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        gameMode = true;
        appendLog("[java] GameActivity onCreate, native library not loaded yet");
        // Before the native loop starts: the first frame should already be
        // full screen, otherwise the status bar flashes over the game.
        applySystemBarsOnUiThread();
        // The Rust entry point in the :game process checks this marker file
        // because /proc/self/cmdline content differs between OEM builds. It
        // is removed by the launcher on every STOP return.
        writeGameModeMarker();
        try {
            super.onCreate(savedInstanceState);
            appendLog("[java] GameActivity onCreate returned (game loop ended or suspended)");
        } catch (Throwable error) {
            Log.e("OpenZT2", "GameActivity failed", error);
            appendLog("[java] GameActivity onCreate threw: " + error);
            finish();
        }
    }

    private void writeGameModeMarker() {
        FileOutputStream out = null;
        try {
            File dir = getExternalFilesDir(null);
            if (dir == null) { dir = getFilesDir(); }
            out = new FileOutputStream(new File(dir, "game-mode.txt"));
            out.write("game\n".getBytes("UTF-8"));
            out.flush();
        } catch (Exception ignored) {
        } finally {
            if (out != null) { try { out.close(); } catch (Exception ignored) {} }
        }
    }

    private void appendLog(String line) {
        FileOutputStream out = null;
        try {
            File dir = getExternalFilesDir(null);
            if (dir == null) { dir = getFilesDir(); }
            String stamp = new SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US).format(new Date());
            out = new FileOutputStream(new File(dir, "openzt2-crash.log"), true);
            out.write(("[" + stamp + "] " + line + "\n").getBytes("UTF-8"));
            out.flush();
        } catch (Exception ignored) {
        } finally {
            if (out != null) { try { out.close(); } catch (Exception ignored) {} }
        }
    }
}
