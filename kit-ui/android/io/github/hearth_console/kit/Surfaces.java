package io.github.hearth_console.kit;

import android.app.Activity;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewTreeObserver;

/**
 * Tells Qt twice of each surface of its window, as the application opens and as it
 * comes back. Qt 6.8 asks Android for a surface, and only then notes that it did:
 * one that comes in between is ignored, and Qt waits for it without end, behind a
 * black screen.
 */
final class Surfaces implements ViewTreeObserver.OnGlobalLayoutListener {
    /** Well after Qt has noted that it asked, in milliseconds. */
    private static final long LATER = 1_000;

    private final View window;
    private SurfaceView last;

    private Surfaces(View window) {
        this.window = window;
    }

    static void watch(Activity activity) {
        final View window = activity.getWindow().getDecorView();
        window.getViewTreeObserver().addOnGlobalLayoutListener(new Surfaces(window));
    }

    /** Before Android makes the surface of a view that has just come. */
    @Override
    public void onGlobalLayout() {
        final SurfaceView view = find(window);
        if (view != null && view != last) {
            view.getHolder().addCallback(new Again(view));
        }
        last = view;
    }

    /** The view of Qt, which hears of its own surface. */
    private static SurfaceView find(View view) {
        if (view instanceof SurfaceView && view instanceof SurfaceHolder.Callback) {
            return (SurfaceView) view;
        }
        if (view instanceof ViewGroup) {
            final ViewGroup group = (ViewGroup) view;
            for (int place = 0; place < group.getChildCount(); ++place) {
                final SurfaceView found = find(group.getChildAt(place));
                if (found != null) {
                    return found;
                }
            }
        }
        return null;
    }

    /** Tells the view of Qt of its first surface again. */
    private static final class Again implements SurfaceHolder.Callback {
        private final SurfaceView view;

        Again(SurfaceView view) {
            this.view = view;
        }

        @Override
        public void surfaceCreated(SurfaceHolder holder) {}

        @Override
        public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
            holder.removeCallback(this);
            view.postDelayed(() -> {
                // Qt hears of a later one by itself.
                if (holder.getSurface().isValid()) {
                    ((SurfaceHolder.Callback) view)
                            .surfaceChanged(holder, format, view.getWidth(), view.getHeight());
                }
            }, LATER);
        }

        @Override
        public void surfaceDestroyed(SurfaceHolder holder) {}
    }
}
