package io.github.jmazyar.tableman;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.provider.Settings;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.widget.Button;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONObject;

/**
 * The status screen: the same as the control panel window on a computer. It shows the address and
 * QR code for tablets, the connected devices and backups, and opens the dashboard in the browser.
 */
public final class MainActivity extends Activity {
    private static final int INK = Color.rgb(0x21, 0x35, 0x2f);
    private static final int MUTED = Color.rgb(0x5f, 0x6b, 0x66);
    private static final int ACCENT = Color.rgb(0x1f, 0x6f, 0x5c);

    private final Handler handler = new Handler(Looper.getMainLooper());
    private TextView restaurant, state, address, local, online, devices, backup, folder;
    private ImageView qr;
    private Button battery;
    private String dashboard, shownQr;

    private final Runnable refresh = new Runnable() {
        @Override
        public void run() {
            show();
            handler.postDelayed(this, 2000);
        }
    };

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        int pad = dp(20);
        page.setPadding(pad, pad, pad, pad);
        page.setBackgroundColor(Color.WHITE);

        restaurant = text(page, 26, INK, true);
        restaurant.setText("TableMan");
        state = text(page, 15, MUTED, false);
        heading(page, "On tablets and phones, open");
        address = text(page, 22, ACCENT, true);
        address.setTextIsSelectable(true);
        local = text(page, 15, MUTED, false);
        qr = new ImageView(this);
        qr.setAdjustViewBounds(true);
        LinearLayout.LayoutParams square = new LinearLayout.LayoutParams(dp(220), dp(220));
        square.topMargin = dp(8);
        page.addView(qr, square);
        online = text(page, 15, ACCENT, false);
        online.setTextIsSelectable(true);

        button(page, "Open the dashboard", v -> openDashboard());
        heading(page, "Connected tablets and phones");
        devices = text(page, 15, INK, false);
        heading(page, "Data and backups");
        backup = text(page, 15, INK, false);
        folder = text(page, 13, MUTED, false);
        button(page, "Back up now", v -> Native.backUp());
        battery = button(page, "Keep running with the screen off", v -> askBattery());
        button(page, "Stop TableMan", v -> confirmStop());

        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.addView(page);
        scroll.setBackgroundColor(Color.WHITE);
        // Android 15 draws apps under the status and navigation bars: keep the text clear of them.
        if (Build.VERSION.SDK_INT >= 30) {
            scroll.setOnApplyWindowInsetsListener((v, insets) -> {
                android.graphics.Insets bars = insets.getInsets(WindowInsets.Type.systemBars());
                v.setPadding(bars.left, bars.top, bars.right, bars.bottom);
                return insets;
            });
        }
        setContentView(scroll);

        if (Build.VERSION.SDK_INT >= 33) {
            requestPermissions(new String[] {"android.permission.POST_NOTIFICATIONS"}, 1);
        }
        startForegroundService(new Intent(this, ServerService.class));
    }

    @Override
    protected void onResume() {
        super.onResume();
        handler.post(refresh);
    }

    @Override
    protected void onPause() {
        handler.removeCallbacks(refresh);
        super.onPause();
    }

    private void show() {
        PowerManager power = getSystemService(PowerManager.class);
        battery.setVisibility(power.isIgnoringBatteryOptimizations(getPackageName()) ? View.GONE : View.VISIBLE);
        String problem = ServerService.error;
        JSONObject s = null;
        try {
            String json = Native.status();
            if (!"null".equals(json)) s = new JSONObject(json);
        } catch (Exception ignored) {
        }
        if (s == null) {
            state.setText(problem != null ? "TableMan could not start: " + problem : "Starting TableMan…");
            return;
        }
        String name = s.optString("restaurant", "");
        restaurant.setText(name.isEmpty() ? "TableMan" : name);
        state.setText("TableMan is running. Keep this tablet charging and on the restaurant's Wi-Fi.");
        dashboard = s.optString("dashboard", null);
        String url = s.isNull("address") ? null : s.optString("address");
        address.setText(url != null ? url : s.optString("no_address"));
        address.setTextColor(url != null ? ACCENT : INK);
        String localUrl = s.isNull("local_address") ? null : s.optString("local_address");
        local.setText(localUrl != null ? "or " + localUrl + " on devices that support it" : "");
        local.setVisibility(localUrl != null ? View.VISIBLE : View.GONE);
        JSONObject code = s.optJSONObject("qr");
        if (code == null) {
            qr.setVisibility(View.GONE);
            shownQr = null;
        } else if (!code.optString("modules").equals(shownQr)) {
            shownQr = code.optString("modules");
            qr.setImageBitmap(qrBitmap(code.optInt("width"), shownQr));
            qr.setVisibility(View.VISIBLE);
        }
        String link = s.isNull("online") ? null : s.optString("online");
        online.setText(link != null ? "Online for guests: " + link : "");
        online.setVisibility(link != null ? View.VISIBLE : View.GONE);
        devices.setText(s.optString("devices"));
        backup.setText(s.optString("backup"));
        folder.setText("Data folder: " + s.optString("data_folder"));
    }

    /** The QR code, drawn sharp with a white border of two modules. */
    private static Bitmap qrBitmap(int width, String modules) {
        int scale = 10, size = (width + 4) * scale;
        int[] pixels = new int[size * size];
        for (int y = 0; y < size; y++) {
            for (int x = 0; x < size; x++) {
                int mx = x / scale - 2, my = y / scale - 2;
                boolean dark = mx >= 0 && my >= 0 && mx < width && my < width && modules.charAt(my * width + mx) == '1';
                pixels[y * size + x] = dark ? INK : Color.WHITE;
            }
        }
        return Bitmap.createBitmap(pixels, size, size, Bitmap.Config.ARGB_8888);
    }

    private void openDashboard() {
        if (dashboard == null) {
            Toast.makeText(this, "TableMan is still starting.", Toast.LENGTH_SHORT).show();
            return;
        }
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(dashboard)));
        } catch (ActivityNotFoundException e) {
            Toast.makeText(this, "Install a web browser, such as Chrome, to open the dashboard.", Toast.LENGTH_LONG).show();
        }
    }

    /** Android otherwise pauses apps in the background to save battery, and tablets lose TableMan. */
    private void askBattery() {
        try {
            startActivity(new Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:" + getPackageName())));
        } catch (ActivityNotFoundException e) {
            startActivity(new Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS));
        }
    }

    private void confirmStop() {
        new AlertDialog.Builder(this)
                .setTitle("Stop TableMan?")
                .setMessage("Tablets, phones and guests cannot reach TableMan until you open this app again.")
                .setNegativeButton("Keep running", null)
                .setPositiveButton("Stop", (d, w) -> {
                    stopService(new Intent(this, ServerService.class));
                    finishAndRemoveTask();
                    // The server lives in this process: ending it stops TableMan.
                    android.os.Process.killProcess(android.os.Process.myPid());
                })
                .show();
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
        params.gravity = Gravity.START;
        parent.addView(view, params);
        return view;
    }

    private int dp(int value) {
        return Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value, getResources().getDisplayMetrics()));
    }
}
