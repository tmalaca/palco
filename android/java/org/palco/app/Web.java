package org.palco.app;

import android.app.Activity;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.view.ViewGroup;
import android.net.Uri;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ValueCallback;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import java.util.TreeMap;

/**
 * Some chord sites only answer real browsers. This loads a page in a
 * one-pixel, see-through WebView (the system's browser engine) and hands the
 * page's HTML back to the app once a second until the app has what it needs
 * (or 35 s pass).
 */
public class Web {
    static native void onPage(long token, String json);

    /** Sent instead of a page when the browser engine does not run at all. */
    static final String DEAD = "!dead";

    public static void load(final Activity a, final long token, final String url) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                final WebView w = new WebView(a);
                w.setAlpha(0f);
                w.getSettings().setJavaScriptEnabled(true);
                w.getSettings().setDomStorageEnabled(true);
                w.getSettings().setLoadsImagesAutomatically(false);
                w.setFocusable(false); // the Back button and the keyboard stay with the app
                final AdBlock guard = new AdBlock(Uri.parse(url).getHost());
                w.setWebViewClient(guard);
                // attached to the window so the page really runs
                a.addContentView(w, new ViewGroup.LayoutParams(1, 1));
                w.loadUrl(url);
                final ValueCallback<String> send = new ValueCallback<String>() {
                    public void onReceiveValue(String html) {
                        guard.alive = true;
                        onPage(token, html);
                    }
                };
                final Handler h = new Handler(Looper.getMainLooper());
                final int[] tries = {0};
                h.postDelayed(new Runnable() {
                    public void run() {
                        tries[0]++;
                        // not even an empty answer in 12 s: the engine is not running
                        boolean dead = guard.gone || (!guard.alive && tries[0] > 12);
                        if (dead && done != token) {
                            Log.w("Palco", "browser: the engine does not answer");
                            onPage(token, DEAD);
                        }
                        if (dead || tries[0] > 35 || done == token) {
                            w.stopLoading();
                            ViewGroup parent = (ViewGroup) w.getParent();
                            if (parent != null) parent.removeView(w);
                            w.destroy();
                            Log.i("Palco", guard.report());
                            return;
                        }
                        w.evaluateJavascript("document.readyState == 'loading' ? '' : document.documentElement.outerHTML", send);
                        h.postDelayed(this, 1000);
                    }
                }, 1000);
            }
        });
    }

    static volatile long done = 0;

    /**
     * Ad blocker: only the page's own site and its file server (sscdn.co for
     * Cifra Club) may load; ads, trackers and everything else get an empty
     * answer, so the page is ready sooner and nothing plays in the background.
     */
    static class AdBlock extends WebViewClient {
        final String site;
        final TreeMap<String, Integer> blocked = new TreeMap<String, Integer>();
        /** The page answered at least once; the engine crashed or was closed. */
        volatile boolean alive = false, gone = false;

        /** Without this, a crash of the browser would close the whole app. */
        public boolean onRenderProcessGone(WebView v, RenderProcessGoneDetail d) {
            gone = true;
            return true;
        }

        AdBlock(String host) {
            String h = host == null ? "" : host;
            String[] parts = h.split("\\.");
            // keep the last two parts, or three for addresses like x.com.br
            int keep = (parts.length >= 3 && parts[parts.length - 2].length() <= 3) ? 3 : 2;
            StringBuilder b = new StringBuilder();
            for (int i = Math.max(0, parts.length - keep); i < parts.length; i++) {
                if (b.length() > 0) b.append('.');
                b.append(parts[i]);
            }
            site = b.toString();
        }

        /** What was kept out, for the log. */
        String report() {
            synchronized (blocked) {
                int n = 0;
                for (int c : blocked.values()) n += c;
                return "ad blocker: " + n + " requests blocked from " + blocked.size() + " sites " + blocked.keySet();
            }
        }

        static boolean allowed(String host, String site) {
            if (host == null) return false;
            return host.equals(site) || host.endsWith("." + site) || host.equals("sscdn.co") || host.endsWith(".sscdn.co");
        }

        public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
            String host = r.getUrl().getHost();
            if (allowed(host, site)) return null;
            synchronized (blocked) {
                Integer n = blocked.get(String.valueOf(host));
                blocked.put(String.valueOf(host), n == null ? 1 : n + 1);
            }
            return new WebResourceResponse("text/plain", "utf-8", new java.io.ByteArrayInputStream(new byte[0]));
        }
    }

    /** The app has the page: close the browser for this request. */
    public static void finish(long token) {
        done = token;
    }
}
