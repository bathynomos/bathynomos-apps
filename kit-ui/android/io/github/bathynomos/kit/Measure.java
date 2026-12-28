package io.github.bathynomos.kit;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.content.pm.PackageManager;
import android.hardware.display.DisplayManager;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.provider.MediaStore;
import android.util.Log;
import android.view.Display;
import android.view.MotionEvent;
import android.view.ViewConfiguration;
import android.widget.Toast;

import java.io.IOException;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/**
 * Notes when the finger, the pictures and the screen of this device do what they do,
 * during some gestures, in a file that the user may send: see {@code docs/measuring.md}.
 */
final class Measure implements DisplayManager.DisplayListener {
    private static final String TAG = "BathynomOS";
    private static final int GESTURES = 8;
    /** What the last gesture moves takes some time to stop, in milliseconds. */
    private static final long REST = 2_000;
    /** The user may have changed their mind, in milliseconds. */
    private static final long LONGEST = 90_000;

    /** The one under way, on the thread of the activity. */
    private static Measure current;

    private final Activity activity;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private final Runnable end = this::end;
    private final DisplayManager displays;
    private final Display display;
    private float fromX;
    private float fromY;
    /** The finger goes somewhere, alone. */
    private boolean isGesture;
    private int gestures;

    private Measure(Activity activity) {
        this.activity = activity;
        displays = (DisplayManager) activity.getSystemService(Context.DISPLAY_SERVICE);
        display = activity.getWindow().getDecorView().getDisplay();
    }

    static void start(Activity activity) {
        // Before Android 10, an application does not write there.
        if (current != null || Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
            return;
        }
        current = new Measure(activity);
        current.begin();
    }

    /** Each event of the fingers, before Qt. */
    static void hear(MotionEvent event) {
        if (current != null) {
            current.count(event);
        }
    }

    private void begin() {
        open();
        note("clock " + System.nanoTime() / 1e6);
        note("device " + Build.MANUFACTURER + " " + Build.MODEL + ", Android " + Build.VERSION.SDK_INT);
        note("application " + activity.getPackageName() + " " + version());
        final StringBuilder rates = new StringBuilder("rates");
        for (Display.Mode mode : display.getSupportedModes()) {
            rates.append(' ').append(mode.getPhysicalWidth()).append('@').append(mode.getRefreshRate());
        }
        note(rates.toString());
        final PowerManager power = (PowerManager) activity.getSystemService(Context.POWER_SERVICE);
        note("saver " + power.isPowerSaveMode() + ", heat " + power.getCurrentThermalStatus());
        note("density " + activity.getResources().getDisplayMetrics().density);
        onDisplayChanged(display.getDisplayId());
        displays.registerDisplayListener(this, handler);
        handler.postDelayed(end, LONGEST);
        say("0 / " + GESTURES);
    }

    private void count(MotionEvent event) {
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                fromX = event.getX();
                fromY = event.getY();
                isGesture = false;
                break;
            case MotionEvent.ACTION_MOVE:
                final int least = ViewConfiguration.get(activity).getScaledTouchSlop();
                isGesture |= event.getPointerCount() == 1
                        && Math.hypot(event.getX() - fromX, event.getY() - fromY) > least;
                break;
            case MotionEvent.ACTION_UP:
                if (isGesture && ++gestures == GESTURES) {
                    handler.removeCallbacks(end);
                    handler.postDelayed(end, REST);
                }
                break;
            default:
                break;
        }
    }

    private void end() {
        displays.unregisterDisplayListener(this);
        current = null;
        final String notes = close();
        // The disk may take its time.
        new Thread(() -> save(notes), "measure").start();
    }

    private void save(String notes) {
        final String name = activity.getPackageName().replaceAll(".*\\.", "")
                + new SimpleDateFormat("-yyyyMMdd-HHmmss", Locale.ROOT).format(new Date()) + ".txt";
        final ContentValues values = new ContentValues();
        values.put(MediaStore.Downloads.DISPLAY_NAME, name);
        values.put(MediaStore.Downloads.MIME_TYPE, "text/plain");
        final ContentResolver files = activity.getContentResolver();
        Uri file = null;
        try {
            file = files.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
            try (OutputStream out = files.openOutputStream(file)) {
                out.write(notes.getBytes(StandardCharsets.UTF_8));
            }
            say("✓ " + name);
        } catch (IOException | RuntimeException error) {
            // A provider refuses with any of them.
            Log.e(TAG, "what was measured is not written", error);
            say("✗");
            if (file != null) {
                forget(files, file);
            }
        }
    }

    private static void forget(ContentResolver files, Uri file) {
        try {
            files.delete(file, null, null);
        } catch (RuntimeException error) {
            Log.e(TAG, "a file that is not whole stays in the downloads", error);
        }
    }

    private void say(String words) {
        handler.post(() -> Toast.makeText(activity, words, Toast.LENGTH_LONG).show());
    }

    private String version() {
        try {
            return activity.getPackageManager().getPackageInfo(activity.getPackageName(), 0).versionName;
        } catch (PackageManager.NameNotFoundException impossible) {
            return "";
        }
    }

    @Override
    public void onDisplayChanged(int id) {
        if (id == display.getDisplayId()) {
            note("rate " + display.getRefreshRate());
        }
    }

    @Override
    public void onDisplayAdded(int id) {}

    @Override
    public void onDisplayRemoved(int id) {}

    /** See {@code kit-ui/cpp/measure_android.cpp}. */
    private static native void open();

    private static native void note(String line);

    private static native String close();
}
