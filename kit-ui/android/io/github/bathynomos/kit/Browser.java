package io.github.bathynomos.kit;

import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;

/** The browser of the device, which downloads the updates: see {@code kit-ui/src/updates.rs}. */
final class Browser {
    private Browser() {}

    /** Televisions have none, though some open a page that says so. */
    static boolean isThere(Context context) {
        return Stage.isHandheld(context);
    }

    /** Whether one opens the address. */
    static boolean open(Context context, String address) {
        final Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(address))
                .addCategory(Intent.CATEGORY_BROWSABLE)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        // Whoever opens any address: the application of the site may take this one.
        intent.setSelector(new Intent(Intent.ACTION_VIEW, Uri.fromParts("https", "", null))
                .addCategory(Intent.CATEGORY_BROWSABLE));
        try {
            context.startActivity(intent);
            return true;
        } catch (ActivityNotFoundException missing) {
            return false;
        }
    }
}
