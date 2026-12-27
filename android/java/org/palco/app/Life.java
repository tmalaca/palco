package org.palco.app;

import android.app.Activity;
import android.app.Application;
import android.content.Context;
import android.content.Intent;
import android.graphics.Rect;
import android.os.Bundle;
import android.os.Process;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewTreeObserver;

/**
 * The Back button, and leaving the app cleanly.
 *
 * Back: a native activity never sees it, so an invisible one-pixel view that
 * has the focus takes it and passes it on to the app.
 *
 * Leaving: the app draws for as long as its process lives, so a screen that
 * Android closes or builds again (a new letter size or language, for example)
 * would wait for it forever and end in "Palco isn't responding". The process
 * ends with its screen instead: every change is already saved by then.
 */
public class Life {
    static View back;

    /** The Back button, for a view that has the focus. */
    static boolean onBack(int code, KeyEvent ev) {
        if (code != KeyEvent.KEYCODE_BACK) return false;
        if (ev.getAction() == KeyEvent.ACTION_UP && !ev.isCanceled()) Ime.onKey(KeyEvent.KEYCODE_BACK);
        return true;
    }

    static class BackView extends View {
        BackView(Context c) {
            super(c);
            setFocusable(true);
            setFocusableInTouchMode(true);
            setDefaultFocusHighlightEnabled(false);
        }

        public boolean onKeyPreIme(int code, KeyEvent ev) {
            return onBack(code, ev) || super.onKeyPreIme(code, ev);
        }
    }

    /** Give the focus back to the Back button's view (the keyboard closed). */
    static void focus() {
        if (back != null) back.requestFocus();
    }

    /** Back with nothing left to close: the app goes to the background. */
    public static void home(final Activity a) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                a.moveTaskToBack(true);
            }
        });
    }

    public static void watch(final Activity a) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                if (back != null) return;
                back = new BackView(a);
                a.addContentView(back, new ViewGroup.LayoutParams(1, 1));
                focus();
                followBars(a.getWindow().getDecorView());
                a.getApplication().registerActivityLifecycleCallbacks(new Application.ActivityLifecycleCallbacks() {
                    public void onActivityStopped(Activity b) {
                        if (b == a && (a.isFinishing() || a.isChangingConfigurations())) end(a);
                    }

                    public void onActivityPreDestroyed(Activity b) {
                        if (b == a) end(a);
                    }

                    public void onActivityCreated(Activity b, Bundle s) {}
                    public void onActivityStarted(Activity b) {}
                    public void onActivityResumed(Activity b) {}
                    public void onActivityPaused(Activity b) {}
                    public void onActivitySaveInstanceState(Activity b, Bundle s) {}
                    public void onActivityDestroyed(Activity b) {}
                });
            }
        });
    }

    /**
     * The system bars moved with nothing touched (light/dark change): draw again around them.
     *
     * Coming back with Android's own panel open, the app is told about the bars while they are
     * still moving and never about where they stop, so the screen stayed too low. Laying the
     * view out once more, when the window has the focus again, makes Android say it anew.
     */
    static void followBars(final View decor) {
        final Rect last = new Rect();
        final Runnable draw = new Runnable() {
            public void run() {
                Ime.onKey(0);
            }
        };
        final Runnable settle = new Runnable() {
            public void run() {
                ViewGroup c = decor.findViewById(android.R.id.content);
                if (c != null && c.getChildCount() > 0) c.getChildAt(0).requestLayout();
                decor.postDelayed(draw, 60);
            }
        };
        decor.getViewTreeObserver().addOnWindowFocusChangeListener(new ViewTreeObserver.OnWindowFocusChangeListener() {
            public void onWindowFocusChanged(boolean has) {
                if (!has) return;
                decor.postDelayed(settle, 80);
                decor.postDelayed(settle, 600);
            }
        });
        decor.getViewTreeObserver().addOnGlobalLayoutListener(new ViewTreeObserver.OnGlobalLayoutListener() {
            public void onGlobalLayout() {
                View c = decor.findViewById(android.R.id.content);
                if (c == null) return;
                Rect r = new Rect(c.getPaddingLeft(), c.getPaddingTop(), c.getWidth(), c.getHeight());
                int[] at = new int[2];
                c.getLocationInWindow(at);
                r.offset(at[0], at[1]);
                if (r.equals(last)) return;
                last.set(r);
                decor.postDelayed(draw, 30);
                decor.postDelayed(draw, 200);
                decor.removeCallbacks(settle);
                decor.postDelayed(settle, 400);
            }
        });
    }

    static void end(Activity a) {
        if (a.isChangingConfigurations() && !a.isFinishing()) {
            // Android is building the screen again: open the app anew
            a.startActivity(Intent.makeRestartActivityTask(a.getComponentName()));
        }
        Process.killProcess(Process.myPid());
    }
}
