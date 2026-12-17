// Included in both GNOME extension entry points by the Entropy installer.
// Keep these keys compatible with saved Text Expander exclusions.
function entropyApplicationKey(appId, wmClass) {
    for (const [raw, desktopId] of [[appId, true], [wmClass, false]]) {
        const value = typeof raw === 'string' ? raw.trim() : '';
        if (/^[A-Za-z0-9._ -]+$/.test(value)) {
            const normalized = value.toLowerCase();
            if (normalized.endsWith('.desktop') === desktopId)
                return `gnome:${normalized}`;
        }
    }
    return '';
}
