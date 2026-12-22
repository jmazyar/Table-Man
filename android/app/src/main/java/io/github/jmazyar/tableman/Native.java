package io.github.jmazyar.tableman;

/** The TableMan server (android/native, the same Rust server as on a computer). */
final class Native {
    static {
        System.loadLibrary("tableman_android");
    }

    private Native() {}

    /** Starts TableMan with its data in dataDir and waits until it listens. "" when it runs, else why not. */
    static native String start(String dataDir);

    /** What the screen shows, as JSON, or "null" before TableMan runs. */
    static native String status();

    /** Makes a backup copy now; the status shows the result. */
    static native void backUp();
}
