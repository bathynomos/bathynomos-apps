#pragma once

#include <QtQuick/QQuickItem>

namespace bathynomos::kit {

class Touch;

// Tells `Touch` whether the fingers or the keys of this window are used, and how
// the finger goes.
void watchTouch(QObject &window);

// Has the singleton of the view hear each press before the view does.
void tellPresses(Touch &touch);

// The view, or none, has the finger that is on the screen: the window does not hear
// where it goes any more.
void takeFinger(QQuickItem *view);
bool isTaken();

} // namespace bathynomos::kit
