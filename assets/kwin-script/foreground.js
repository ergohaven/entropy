// Loaded once per Entropy process. KWin calls back on every focus, title or
// class change instead of Entropy loading a fresh script to ask each time.
const SERVICE = "@ENTROPY_BUS_NAME@";
const OBJECT_PATH = "/org/ergohaven/Entropy/KWinForeground1";
const INTERFACE = "org.ergohaven.Entropy.KWinForeground1";

let current = null;

function windowPid(window) {
    // A missing X11 PID can be -1. Use the resource class in that case.
    return Math.max(0, Number(window.pid) || 0);
}

function report() {
    const window = workspace.activeWindow;
    const payload = window ? {
        caption: String(window.caption || ""),
        resourceClass: String(window.resourceClass || ""),
        pid: windowPid(window)
    } : null;
    callDBus(SERVICE, OBJECT_PATH, INTERFACE, "ActiveWindow", JSON.stringify(payload));
}

function activated(window) {
    if (current) {
        try {
            current.captionChanged.disconnect(report);
            current.windowClassChanged.disconnect(report);
        } catch (error) {
            // The previous window may already be gone.
        }
    }
    current = window;
    if (current) {
        // Profiles match the class as well as the title, and a window can
        // change either while it keeps the focus.
        current.captionChanged.connect(report);
        current.windowClassChanged.connect(report);
    }
    report();
}

workspace.windowActivated.connect(activated);
activated(workspace.activeWindow);

// X11 cannot enumerate native Wayland windows.
// Keep the picker independent of focus and avoid sending background titles.
let lastList = "";
function isApplication(window) {
    return window && (window.normalWindow || (window.dialog && !window.transient));
}

function reportWindows() {
    const windows = [];
    const seen = new Set();
    for (const window of workspace.windowList()) {
        if (isApplication(window) && !window.skipTaskbar) {
            const resourceClass = String(window.resourceClass || "");
            const pid = windowPid(window);
            const key = pid + ":" + resourceClass;
            if ((!pid && !resourceClass) || seen.has(key)) continue;
            seen.add(key);
            windows.push({ resourceClass, pid });
        }
    }
    const payload = JSON.stringify(windows);
    if (payload !== lastList) {
        callDBus(SERVICE, OBJECT_PATH, INTERFACE, "WindowList", payload);
        lastList = payload;
    }
}

function watchWindow(window) {
    try {
        window.windowClassChanged.connect(reportWindows);
        window.skipTaskbarChanged.connect(reportWindows);
    } catch (error) {
        // A closing window must not prevent the initial snapshot.
    }
}

workspace.windowAdded.connect(function (window) {
    if (!isApplication(window)) return;
    watchWindow(window);
    reportWindows();
});
workspace.windowRemoved.connect(function (window) {
    if (!isApplication(window)) return;
    try {
        window.windowClassChanged.disconnect(reportWindows);
        window.skipTaskbarChanged.disconnect(reportWindows);
    } catch (error) {
        // KWin may already have destroyed the window.
    }
    reportWindows();
});
for (const window of workspace.windowList()) {
    if (isApplication(window)) watchWindow(window);
}
reportWindows();
