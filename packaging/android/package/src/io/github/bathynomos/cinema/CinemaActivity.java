package io.github.bathynomos.cinema;

import android.content.res.Configuration;

import io.github.bathynomos.kit.BathynomosActivity;

/** The launchers know the application by this name. */
public final class CinemaActivity extends BathynomosActivity {
    @Override
    protected void onUserLeaveHint() {
        super.onUserLeaveHint();
        PictureInPicture.leave(this);
    }

    @Override
    public void onPictureInPictureModeChanged(boolean isShown, Configuration configuration) {
        super.onPictureInPictureModeChanged(isShown, configuration);
        PictureInPicture.changed(this, isShown);
    }
}
