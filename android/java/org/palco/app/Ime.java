package org.palco.app;

import android.app.Activity;
import android.content.Context;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.TextView;

/**
 * Text input for the native app. The system keyboard cannot send letters
 * such as "ç", "ã" or "é" straight to a native activity, so an invisible
 * one-pixel text box takes the keyboard instead; every change in it is
 * passed on to the app as typed text or a delete/enter key.
 */
public class Ime {
    static native void onText(String text);
    static native void onKey(int keyCode);

    static EditText edit;
    static String prev = "";
    static boolean muted = false;

    public static void show(final Activity a) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                if (edit == null) create(a);
                reset();
                edit.requestFocus();
                InputMethodManager imm = (InputMethodManager) a.getSystemService(Context.INPUT_METHOD_SERVICE);
                imm.showSoftInput(edit, 0);
            }
        });
    }

    public static void hide(final Activity a) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                if (edit == null) return;
                InputMethodManager imm = (InputMethodManager) a.getSystemService(Context.INPUT_METHOD_SERVICE);
                imm.hideSoftInputFromWindow(edit.getWindowToken(), 0);
                edit.clearFocus();
                Life.focus();
                reset();
            }
        });
    }

    /** Forget what was typed so far (the cursor moved in the app). */
    public static void restart(final Activity a) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                if (edit == null || !edit.hasFocus()) return;
                reset();
                InputMethodManager imm = (InputMethodManager) a.getSystemService(Context.INPUT_METHOD_SERVICE);
                imm.restartInput(edit);
            }
        });
    }

    /**
     * Close the app and open it again at once: when Android refuses to start
     * the browser's helper process, showing another app's window for a
     * moment and starting anew cures it (seen on a Lenovo tablet). It is the
     * small volume panel: it leaves our window in sight under it, without
     * which Android would not let us come back.
     */
    public static void reopen(final Activity a) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                final android.content.Intent i = a.getPackageManager().getLaunchIntentForPackage(a.getPackageName());
                if (i == null) return;
                i.addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK | android.content.Intent.FLAG_ACTIVITY_CLEAR_TASK);
                try {
                    a.startActivity(new android.content.Intent("android.settings.panel.action.VOLUME"));
                } catch (Exception e) {
                    android.util.Log.w("Palco", "browser: " + e);
                }
                new android.os.Handler(android.os.Looper.getMainLooper()).postDelayed(new Runnable() {
                    public void run() {
                        android.util.Log.i("Palco", "browser: opening the app again");
                        a.startActivity(i);
                        Runtime.getRuntime().exit(0);
                    }
                }, 900);
            }
        });
    }

    static void reset() {
        muted = true;
        edit.setText("");
        muted = false;
        prev = "";
    }

    static void create(Activity a) {
        edit = new EditText(a) {
            public boolean onKeyPreIme(int code, KeyEvent ev) {
                return Life.onBack(code, ev) || super.onKeyPreIme(code, ev);
            }
        };
        edit.setAlpha(0f);
        edit.setBackground(null);
        edit.setCursorVisible(false);
        edit.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_MULTI_LINE | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
        edit.setImeOptions(EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN);
        a.addContentView(edit, new ViewGroup.LayoutParams(1, 1));
        edit.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence s, int st, int c, int af) {}
            public void onTextChanged(CharSequence s, int st, int b, int c) {}
            public void afterTextChanged(Editable e) {
                if (muted) return;
                String now = e.toString();
                int n = Math.min(prev.length(), now.length());
                int p = 0;
                while (p < n && prev.charAt(p) == now.charAt(p)) p++;
                if (p > 0 && Character.isHighSurrogate(prev.charAt(p - 1))) p--;
                int gone = prev.codePointCount(p, prev.length());
                for (int i = 0; i < gone; i++) onKey(KeyEvent.KEYCODE_DEL);
                if (p < now.length()) onText(now.substring(p));
                prev = now;
                // keep the box short, but never while a word is being composed
                if (now.length() > 400 && BaseInputConnection.getComposingSpanStart(e) == -1) reset();
            }
        });
        edit.setOnKeyListener(new View.OnKeyListener() {
            public boolean onKey(View v, int code, KeyEvent ev) {
                if (ev.getAction() != KeyEvent.ACTION_DOWN) return false;
                if (code == KeyEvent.KEYCODE_DEL && edit.length() == 0) {
                    Ime.onKey(KeyEvent.KEYCODE_DEL);
                    return true;
                }
                if (code == KeyEvent.KEYCODE_ENTER) {
                    Ime.onKey(KeyEvent.KEYCODE_ENTER);
                    return true;
                }
                return false;
            }
        });
        edit.setOnEditorActionListener(new TextView.OnEditorActionListener() {
            public boolean onEditorAction(TextView v, int action, KeyEvent ev) {
                Ime.onKey(KeyEvent.KEYCODE_ENTER);
                return true;
            }
        });
    }
}
