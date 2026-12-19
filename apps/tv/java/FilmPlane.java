package app.music.tv;

import android.app.Activity;
import android.graphics.PixelFormat;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;

/**
 * The film's own layer on the screen, under the app's window.
 *
 * A song's film plays on a SurfaceView, so the TV's video hardware shows each
 * decoded frame itself, as it does for any video app: the GPU draws nothing
 * for it, and the app's window above it (transparent while the film shows)
 * is drawn again only when the words on it change. Drawn by the GPU under the
 * UI instead, a film dropped three or four frames a second on the TV at home.
 *
 * The app is a NativeActivity, which owns its window's surface: Android lays
 * out the views added here but never draws them, which is all a SurfaceView
 * needs. src/visuals/film/android.rs loads this class and plays into it.
 */
public final class FilmPlane implements SurfaceHolder.Callback {
    /**
     * Into Rust: the surface to play on, or null when it goes away. Returns
     * only once the decoder has let go of the surface that goes.
     */
    static native void surface(Surface surface);

    private final Activity activity;
    private final Handler main = new Handler(Looper.getMainLooper());
    private FrameLayout layer;

    /**
     * Make the app's window one that can be seen through. Android makes its
     * surface again for that, so do it as the app starts.
     */
    public FilmPlane(final Activity activity) {
        this.activity = activity;
        main.post(new Runnable() {
            @Override
            public void run() {
                activity.getWindow().setFormat(PixelFormat.TRANSLUCENT);
            }
        });
    }

    /** Put the layer up, its buffers `width` by `height`, stretched to the screen. */
    public void show(final int width, final int height) {
        main.post(new Runnable() {
            @Override
            public void run() {
                if (layer != null) {
                    return;
                }
                layer = new FrameLayout(activity);
                SurfaceView plane = new SurfaceView(activity);
                plane.getHolder().setFixedSize(width, height);
                plane.getHolder().addCallback(FilmPlane.this);
                layer.addView(plane, fill());
                // Android cuts the window away where nothing but a
                // SurfaceView shows, and would cut the UI away with it. A
                // view that says it draws, over the whole plane, stops that.
                View keep = new View(activity);
                keep.setWillNotDraw(false);
                layer.addView(keep, fill());
                activity.addContentView(layer, fill());
            }
        });
    }

    /** Take the layer down: nothing shows under the window any more. */
    public void hide() {
        main.post(new Runnable() {
            @Override
            public void run() {
                if (layer == null) {
                    return;
                }
                ((ViewGroup) layer.getParent()).removeView(layer);
                layer = null;
            }
        });
    }

    private static FrameLayout.LayoutParams fill() {
        return new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
                Gravity.FILL);
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        surface(holder.getSurface());
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {}

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        surface(null);
    }
}
