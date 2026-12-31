package org.palco.app;

import android.app.Activity;
import android.app.Fragment;
import android.app.FragmentManager;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.print.PageRange;
import android.print.PrintAttributes;
import android.print.PrintDocumentAdapter;
import android.print.PrintDocumentInfo;
import android.print.PrintManager;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * Files for a native activity, which never sees activity results itself:
 * a hidden fragment opens the system's file picker ("Abrir") or "Guardar como"
 * screen and gets the answer back. Picked files are copied into the app's own
 * folder and their paths handed to the app; printing goes through the system
 * print screen, and text is shared with any app (WhatsApp, e-mail...).
 */
public class Files {
    static native void onPicked(long token, String paths);
    static native void onSaved(long token, boolean ok);

    static final String TAG = "palco-files";

    /** Hidden fragment that starts one request and receives its result. */
    public static class Req extends Fragment {
        long token;
        boolean save;
        /** the file will be written again later, without asking */
        boolean keep;
        String src;
        Intent intent;
        boolean started;

        public Req() {}

        @Override
        public void onCreate(Bundle b) {
            super.onCreate(b);
            setRetainInstance(true);
            if (!started && intent != null) {
                started = true;
                try {
                    startActivityForResult(intent, 4711);
                } catch (Exception e) {
                    finish(false, null);
                }
            }
        }

        void finish(boolean ok, Intent data) {
            Activity a = getActivity();
            try {
                if (keep) {
                    onPicked(token, ok && data != null && data.getData() != null && a != null ? keepUri(a, data.getData()) : "");
                } else if (save) {
                    boolean done = false;
                    if (ok && data != null && data.getData() != null && a != null) {
                        done = copyTo(a, new File(src), data.getData());
                    }
                    onSaved(token, done);
                } else {
                    StringBuilder out = new StringBuilder();
                    if (ok && data != null && a != null) {
                        if (data.getClipData() != null) {
                            for (int i = 0; i < data.getClipData().getItemCount(); i++) {
                                String p = copyIn(a, data.getClipData().getItemAt(i).getUri());
                                if (p != null) out.append(p).append('\n');
                            }
                        } else if (data.getData() != null) {
                            String p = copyIn(a, data.getData());
                            if (p != null) out.append(p).append('\n');
                        }
                    }
                    onPicked(token, out.toString());
                }
            } catch (Throwable t) {
                if (save) onSaved(token, false); else onPicked(token, "");
            }
            if (a != null) {
                try {
                    a.getFragmentManager().beginTransaction().remove(this).commitAllowingStateLoss();
                } catch (Throwable t) {
                }
            }
        }

        @Override
        public void onActivityResult(int req, int result, Intent data) {
            finish(result == Activity.RESULT_OK, data);
        }
    }

    static void start(final Activity a, final Req r) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                FragmentManager fm = a.getFragmentManager();
                fm.beginTransaction().add(r, TAG + r.token).commitAllowingStateLoss();
            }
        });
    }

    /** "Abrir": pick one or more files of the given types (comma separated MIME types). */
    public static void pick(Activity a, long token, String mimes, boolean many) {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType("*/*");
        i.putExtra(Intent.EXTRA_MIME_TYPES, mimes.split(","));
        i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many);
        Req r = new Req();
        r.token = token;
        r.intent = i;
        start(a, r);
    }

    /** "Guardar como": let the person choose where a file made by the app goes. */
    public static void save(Activity a, long token, String src, String name, String mime) {
        Intent i = new Intent(Intent.ACTION_CREATE_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType(mime);
        i.putExtra(Intent.EXTRA_TITLE, name);
        Req r = new Req();
        r.token = token;
        r.save = true;
        r.src = src;
        r.intent = i;
        start(a, r);
    }

    /**
     * Choose once where a file goes (Google Drive, Dropbox, the device...) and
     * keep the right to write it again. Answers with its address, the name of
     * the app it lives in and "1" if that right was given.
     */
    public static void place(Activity a, long token, String name, String mime) {
        Intent i = new Intent(Intent.ACTION_CREATE_DOCUMENT);
        i.addCategory(Intent.CATEGORY_OPENABLE);
        i.setType(mime);
        i.putExtra(Intent.EXTRA_TITLE, name);
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        Req r = new Req();
        r.token = token;
        r.keep = true;
        r.intent = i;
        start(a, r);
    }

    static String keepUri(Activity a, Uri u) {
        String kept = "1";
        try {
            a.getContentResolver().takePersistableUriPermission(u, Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        } catch (Exception e) {
            kept = "0";
        }
        String app = "";
        try {
            android.content.pm.PackageManager pm = a.getPackageManager();
            app = pm.resolveContentProvider(u.getAuthority(), 0).applicationInfo.loadLabel(pm).toString();
        } catch (Exception e) {
        }
        return u + "\n" + (app.isEmpty() ? "-" : app) + "\n" + kept + "\n";
    }

    /** Write that file again, from the start, without showing anything. */
    public static void rewrite(final Activity a, final long token, final String src, final String uri) {
        new Thread(new Runnable() {
            public void run() {
                boolean ok = false;
                try {
                    // "wt": what was there is cut first, or a shorter file would keep the old end
                    pipe(new FileInputStream(src), a.getContentResolver().openOutputStream(Uri.parse(uri), "wt"));
                    ok = true;
                } catch (Throwable t) {
                }
                onSaved(token, ok);
            }
        }).start();
    }

    /** True if the microphone may be used; otherwise asks the person (answer comes later). */
    public static boolean askMic(final Activity a) {
        if (a.checkSelfPermission("android.permission.RECORD_AUDIO") == android.content.pm.PackageManager.PERMISSION_GRANTED) return true;
        a.runOnUiThread(new Runnable() {
            public void run() {
                a.requestPermissions(new String[] {"android.permission.RECORD_AUDIO"}, 8);
            }
        });
        return false;
    }

    /** Battery charge 0-100, or -1 if unknown. */
    public static int battery(Activity a) {
        try {
            android.os.BatteryManager bm = (android.os.BatteryManager) a.getSystemService(Context.BATTERY_SERVICE);
            return bm.getIntProperty(android.os.BatteryManager.BATTERY_PROPERTY_CAPACITY);
        } catch (Exception e) {
            return -1;
        }
    }

    /** Open a web address (YouTube, a site) in the app the phone uses for it. */
    public static void openUrl(final Activity a, final String url) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                try {
                    Intent i = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
                    i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    a.startActivity(i);
                } catch (Exception e) {
                }
            }
        });
    }

    /** The system screen with the USB network switch ("USB tethering"). */
    public static void usbSettings(final Activity a) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                String[] screens = {"android.settings.TETHER_SETTINGS", android.provider.Settings.ACTION_WIRELESS_SETTINGS, android.provider.Settings.ACTION_SETTINGS};
                for (String s : screens) {
                    try {
                        a.startActivity(new Intent(s));
                        return;
                    } catch (Exception e) {
                    }
                }
            }
        });
    }

    public static void shareText(final Activity a, final String subject, final String text) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                Intent i = new Intent(Intent.ACTION_SEND);
                i.setType("text/plain");
                i.putExtra(Intent.EXTRA_SUBJECT, subject);
                i.putExtra(Intent.EXTRA_TEXT, text);
                a.startActivity(Intent.createChooser(i, subject));
            }
        });
    }

    /** Print a PDF made by the app with the system print screen. */
    public static void print(final Activity a, final String path, final String job) {
        a.runOnUiThread(new Runnable() {
            public void run() {
                PrintManager pm = (PrintManager) a.getSystemService(Context.PRINT_SERVICE);
                pm.print(job, new PrintDocumentAdapter() {
                    @Override
                    public void onLayout(PrintAttributes o, PrintAttributes n, CancellationSignal c, LayoutResultCallback cb, Bundle extras) {
                        if (c.isCanceled()) {
                            cb.onLayoutCancelled();
                            return;
                        }
                        cb.onLayoutFinished(new PrintDocumentInfo.Builder(job + ".pdf").setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT).build(), true);
                    }

                    @Override
                    public void onWrite(PageRange[] pages, ParcelFileDescriptor dest, CancellationSignal c, WriteResultCallback cb) {
                        try {
                            InputStream in = new FileInputStream(path);
                            OutputStream out = new FileOutputStream(dest.getFileDescriptor());
                            pipe(in, out);
                            cb.onWriteFinished(new PageRange[] {PageRange.ALL_PAGES});
                        } catch (Exception e) {
                            cb.onWriteFailed(e.toString());
                        }
                    }
                }, null);
            }
        });
    }

    static void pipe(InputStream in, OutputStream out) throws java.io.IOException {
        byte[] buf = new byte[65536];
        int n;
        while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
        in.close();
        out.close();
    }

    static String nameOf(Activity a, Uri u) {
        String name = null;
        try {
            Cursor c = a.getContentResolver().query(u, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null);
            if (c != null) {
                if (c.moveToFirst()) name = c.getString(0);
                c.close();
            }
        } catch (Exception e) {
        }
        if (name == null || name.isEmpty()) name = "ficheiro";
        return name.replace('/', '_');
    }

    /** Copy a picked file into the app's folder; returns its path. */
    static String copyIn(Activity a, Uri u) {
        try {
            File dir = new File(a.getFilesDir(), "recebidos");
            dir.mkdirs();
            File f = new File(dir, System.currentTimeMillis() + "-" + nameOf(a, u));
            pipe(a.getContentResolver().openInputStream(u), new FileOutputStream(f));
            return f.getAbsolutePath();
        } catch (Exception e) {
            return null;
        }
    }

    static boolean copyTo(Activity a, File src, Uri u) {
        try {
            pipe(new FileInputStream(src), a.getContentResolver().openOutputStream(u));
            return true;
        } catch (Exception e) {
            return false;
        }
    }
}
