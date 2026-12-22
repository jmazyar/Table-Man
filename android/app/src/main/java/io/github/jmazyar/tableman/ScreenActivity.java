package io.github.jmazyar.tableman;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Color;
import android.graphics.Typeface;
import android.net.Uri;
import android.net.nsd.NsdManager;
import android.net.nsd.NsdServiceInfo;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.print.PrintManager;
import android.provider.MediaStore;
import android.text.InputType;
import android.util.Base64;
import android.util.TypedValue;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.webkit.JavascriptInterface;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.io.File;
import java.io.FileOutputStream;
import java.io.OutputStream;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.nio.charset.StandardCharsets;
import java.util.ArrayDeque;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/**
 * Screen mode: this tablet shows TableMan from the device that runs it, on the restaurant's Wi-Fi,
 * full screen and without a browser around it. The page comes over the local network as in a
 * browser, so no https or internet is needed. Which screen it opens on (the kitchen display, the
 * bookings, ...) is chosen in TableMan itself, under "This device opens".
 */
public final class ScreenActivity extends Activity {
    private static final int INK = Color.rgb(0x21, 0x35, 0x2f);
    private static final int MUTED = Color.rgb(0x5f, 0x6b, 0x66);
    private static final int PICK_FILE = 2;
    /** Retrying while TableMan cannot be reached, such as while its tablet restarts. */
    private static final long RETRY = 8000;

    private final Handler handler = new Handler(Looper.getMainLooper());
    private SharedPreferences prefs;
    private WebView web;
    private View setup;
    private TextView message, looking;
    private LinearLayout found;
    private EditText typed;
    /** The TableMan to show, such as http://192.168.1.20:8080, or null before one is chosen. */
    private String server;
    private boolean failed;

    private NsdManager nsd;
    private NsdManager.DiscoveryListener discovery;
    private WifiManager.MulticastLock multicast;
    private final ArrayDeque<NsdServiceInfo> toResolve = new ArrayDeque<>();
    private boolean resolving;
    private final Set<String> shown = new HashSet<>();
    private ValueCallback<Uri[]> fileCallback;

    private final Runnable retry = () -> {
        if (server != null && failed) web.loadUrl(home());
    };

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        prefs = MainActivity.prefs(this);
        server = prefs.getString("server", null);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.WHITE);
        web = new WebView(this);
        root.addView(web, new FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));
        setup = buildSetup();
        root.addView(setup, new FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));
        setContentView(root);
        fullScreen();
        prepareWeb();

        if (server == null) {
            showSetup("Choose the TableMan to show. It runs on another tablet or computer on this Wi-Fi.");
        } else {
            setup.setVisibility(View.GONE);
            web.loadUrl(home());
        }
    }

    private String home() {
        return server + "/?owner=1";
    }

    private void prepareWeb() {
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        // Order alerts sound without a tap first.
        settings.setMediaPlaybackRequiresUserGesture(false);
        // Printing and saving files, which a browser would do (only TableMan's own pages load here).
        web.addJavascriptInterface(new Bridge(), "TableManScreen");
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                Uri url = request.getUrl();
                if (server != null && url.toString().startsWith(server + "/")) return false;
                // Other sites (payment providers, Google, maps, phone numbers) open in their apps.
                try {
                    startActivity(new Intent(Intent.ACTION_VIEW, url));
                } catch (ActivityNotFoundException ignored) {
                }
                return true;
            }

            @Override
            public void onPageStarted(WebView view, String url, android.graphics.Bitmap icon) {
                failed = false;
            }

            @Override
            public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                if (!request.isForMainFrame()) return;
                failed = true;
                showSetup("TableMan at " + server + " cannot be reached. Check that it is running and that this tablet is on the same Wi-Fi. Trying again…");
                handler.removeCallbacks(retry);
                handler.postDelayed(retry, RETRY);
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                if (failed) return;
                view.evaluateJavascript("window.print = () => TableManScreen.print();", null);
                handler.removeCallbacks(retry);
                stopLooking();
                setup.setVisibility(View.GONE);
            }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback, FileChooserParams params) {
                if (fileCallback != null) fileCallback.onReceiveValue(null);
                fileCallback = callback;
                try {
                    startActivityForResult(params.createIntent(), PICK_FILE);
                    return true;
                } catch (ActivityNotFoundException e) {
                    fileCallback = null;
                    return false;
                }
            }
        });
    }

    /** What the page asks of the app. Called on a background thread. */
    private final class Bridge {
        @JavascriptInterface
        public void print() {
            runOnUiThread(() -> getSystemService(PrintManager.class).print("TableMan", web.createPrintDocumentAdapter("TableMan"), null));
        }

        @JavascriptInterface
        public void save(String name, String type, String base64) {
            String safe = name.replaceAll("[^A-Za-z0-9._-]", "_");
            String where;
            try {
                byte[] data = Base64.decode(base64, Base64.DEFAULT);
                where = write(safe, type, data);
            } catch (Exception e) {
                where = null;
            }
            String text = where != null ? "Saved " + safe + " to " + where + "." : "Could not save " + safe + ".";
            runOnUiThread(() -> Toast.makeText(ScreenActivity.this, text, Toast.LENGTH_LONG).show());
        }
    }

    /** Saves into Downloads, where the Files app shows it. Returns where, for the message. */
    private String write(String name, String type, byte[] data) throws Exception {
        if (Build.VERSION.SDK_INT >= 29) {
            ContentValues values = new ContentValues();
            values.put(MediaStore.Downloads.DISPLAY_NAME, name);
            values.put(MediaStore.Downloads.MIME_TYPE, type);
            Uri uri = getContentResolver().insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
            if (uri == null) throw new IllegalStateException("no Downloads");
            try (OutputStream out = getContentResolver().openOutputStream(uri)) {
                out.write(data);
            }
            return "Downloads";
        }
        // Older Android: the app's own folder, without asking for storage access.
        File folder = getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS);
        if (folder == null) folder = getFilesDir();
        File file = new File(folder, name);
        try (OutputStream out = new FileOutputStream(file)) {
            out.write(data);
        }
        return file.getParent();
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == PICK_FILE && fileCallback != null) {
            fileCallback.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result, data));
            fileCallback = null;
        }
    }

    // ---- Choosing the TableMan to show ----

    private View buildSetup() {
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        int pad = dp(24);
        page.setPadding(pad, pad, pad, pad);
        TextView title = text(page, 26, INK, true);
        title.setText("Show a TableMan screen");
        message = text(page, 16, INK, false);

        heading(page, "TableMan on this Wi-Fi");
        looking = text(page, 15, MUTED, false);
        found = new LinearLayout(this);
        found.setOrientation(LinearLayout.VERTICAL);
        page.addView(found);

        heading(page, "Or type its address");
        TextView hint = text(page, 15, MUTED, false);
        hint.setText("As shown on the TableMan tablet or window, such as 192.168.1.20:8080.");
        typed = new EditText(this);
        typed.setSingleLine(true);
        typed.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        typed.setImeOptions(EditorInfo.IME_ACTION_GO);
        typed.setOnEditorActionListener((v, action, event) -> {
            openTyped();
            return true;
        });
        page.addView(typed);
        button(page, "Open", v -> openTyped());

        heading(page, "This tablet");
        button(page, "Run TableMan on this tablet instead", v -> runHere());

        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setBackgroundColor(Color.WHITE);
        scroll.addView(page);
        return scroll;
    }

    private void showSetup(String text) {
        message.setText(text);
        if (server != null && typed.getText().length() == 0) typed.setText(server.replaceFirst("^http://", ""));
        setup.setVisibility(View.VISIBLE);
        startLooking();
    }

    private void openTyped() {
        String text = typed.getText().toString().trim();
        if (text.isEmpty()) return;
        Uri uri = Uri.parse(text.contains("://") ? text : "http://" + text);
        if (uri.getAuthority() == null || uri.getAuthority().isEmpty()) {
            Toast.makeText(this, "That is not an address, such as 192.168.1.20:8080.", Toast.LENGTH_LONG).show();
            return;
        }
        use(uri.getScheme() + "://" + uri.getAuthority(), null);
    }

    private void use(String url, String name) {
        server = url;
        prefs.edit().putString("server", url).putString("server_name", name).apply();
        message.setText("Opening " + url + "…");
        web.clearHistory();
        web.loadUrl(home());
    }

    private void runHere() {
        MainActivity.setMode(this, "server");
        startActivity(new Intent(this, MainActivity.class));
        finish();
    }

    /** Finds TableMan by the name it announces on the network (mdns.rs), like a printer. */
    private void startLooking() {
        if (discovery != null) return;
        looking.setText("Looking…");
        nsd = getSystemService(NsdManager.class);
        WifiManager wifi = (WifiManager) getApplicationContext().getSystemService(Context.WIFI_SERVICE);
        if (wifi != null) {
            multicast = wifi.createMulticastLock("TableMan:find");
            multicast.setReferenceCounted(false);
            multicast.acquire();
        }
        discovery = new NsdManager.DiscoveryListener() {
            @Override
            public void onStartDiscoveryFailed(String type, int code) {
                handler.post(() -> {
                    discovery = null;
                    looking.setText("This tablet cannot look on the network. Type the address below.");
                });
            }

            @Override
            public void onStopDiscoveryFailed(String type, int code) {
            }

            @Override
            public void onDiscoveryStarted(String type) {
            }

            @Override
            public void onDiscoveryStopped(String type) {
            }

            @Override
            public void onServiceFound(NsdServiceInfo info) {
                handler.post(() -> {
                    toResolve.add(info);
                    resolveNext();
                });
            }

            @Override
            public void onServiceLost(NsdServiceInfo info) {
            }
        };
        try {
            nsd.discoverServices("_http._tcp", NsdManager.PROTOCOL_DNS_SD, discovery);
        } catch (RuntimeException e) {
            discovery = null;
            looking.setText("This tablet cannot look on the network. Type the address below.");
        }
    }

    private void stopLooking() {
        if (discovery != null) {
            try {
                nsd.stopServiceDiscovery(discovery);
            } catch (RuntimeException ignored) {
            }
            discovery = null;
        }
        toResolve.clear();
        if (multicast != null && multicast.isHeld()) multicast.release();
    }

    /** Android resolves one service at a time. */
    @SuppressWarnings("deprecation")
    private void resolveNext() {
        if (resolving || discovery == null || toResolve.isEmpty()) return;
        resolving = true;
        nsd.resolveService(toResolve.poll(), new NsdManager.ResolveListener() {
            @Override
            public void onResolveFailed(NsdServiceInfo info, int code) {
                handler.post(() -> {
                    resolving = false;
                    resolveNext();
                });
            }

            @Override
            public void onServiceResolved(NsdServiceInfo info) {
                handler.post(() -> {
                    resolving = false;
                    found(info);
                    resolveNext();
                });
            }
        });
    }

    @SuppressWarnings("deprecation")
    private void found(NsdServiceInfo info) {
        Map<String, byte[]> attributes = info.getAttributes();
        byte[] path = attributes == null ? null : attributes.get("path");
        // Printers and TVs announce themselves the same way; TableMan says where its dashboard is.
        if (path == null || !"/?owner=1".equals(new String(path, StandardCharsets.UTF_8))) return;
        InetAddress host = info.getHost();
        if (!(host instanceof Inet4Address)) return;
        String url = "http://" + host.getHostAddress() + ":" + info.getPort();
        String name = info.getServiceName();
        // The TableMan tablet got another address from the Wi-Fi: follow it.
        if (failed && name.equals(prefs.getString("server_name", null)) && !url.equals(server)) {
            use(url, name);
            return;
        }
        if (!shown.add(url)) return;
        looking.setText("Tap the one to show:");
        button(found, name + "  ·  " + url, v -> use(url, name));
    }

    // ---- The window ----

    @SuppressWarnings("deprecation")
    private void fullScreen() {
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = getWindow().getInsetsController();
            if (controller != null) {
                controller.hide(WindowInsets.Type.systemBars());
                controller.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            }
        } else {
            getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                    | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                    | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                    | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        }
    }

    @Override
    public void onWindowFocusChanged(boolean focus) {
        super.onWindowFocusChanged(focus);
        if (focus) fullScreen();
    }

    /** Back goes back in TableMan; at its start it offers to change the TableMan or leave. */
    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (setup.getVisibility() != View.VISIBLE && web.canGoBack()) {
            web.goBack();
            return;
        }
        new AlertDialog.Builder(this)
                .setTitle("TableMan screen")
                .setItems(new String[] {"Choose another TableMan", "Run TableMan on this tablet instead", "Close"}, (d, which) -> {
                    if (which == 0) showSetup("Choose the TableMan to show. It runs on another tablet or computer on this Wi-Fi.");
                    else if (which == 1) runHere();
                    else finish();
                })
                .setNegativeButton("Stay", null)
                .show();
    }

    @Override
    protected void onResume() {
        super.onResume();
        web.onResume();
    }

    @Override
    protected void onPause() {
        web.onPause();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        handler.removeCallbacksAndMessages(null);
        stopLooking();
        web.destroy();
        super.onDestroy();
    }

    private TextView text(LinearLayout parent, int sp, int color, boolean bold) {
        TextView view = new TextView(this);
        view.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        view.setTextColor(color);
        if (bold) view.setTypeface(Typeface.DEFAULT_BOLD);
        view.setPadding(0, dp(2), 0, dp(2));
        parent.addView(view);
        return view;
    }

    private void heading(LinearLayout parent, String title) {
        TextView view = text(parent, 13, MUTED, true);
        view.setText(title.toUpperCase());
        view.setPadding(0, dp(18), 0, dp(2));
    }

    private Button button(LinearLayout parent, String label, View.OnClickListener action) {
        Button view = new Button(this);
        view.setText(label);
        view.setAllCaps(false);
        view.setMinHeight(dp(52));
        view.setOnClickListener(action);
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        params.topMargin = dp(10);
        parent.addView(view, params);
        return view;
    }

    private int dp(int value) {
        return Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value, getResources().getDisplayMetrics()));
    }
}
