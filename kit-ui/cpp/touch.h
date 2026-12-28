#pragma once

#include <QtQuick/QQuickItem>

namespace bathynomos::kit {

class Touch;

// Tells `Touch` whether the fingers or the keys of this window are used, and how
// the finger goes.
void watchTouch(QObject &window);

// Has the singleton of the view hear each press before the view does.
void tellPresses(Touch &touch);

// The view has the finger that is on the screen: the window does not hear where it
// goes any more, until the view lets it go or another one comes, which `Touch` tells.
void takeFinger(QQuickItem *view);
void letGo();
bool isTaken();

// How many pictures a second the screen says that it shows.
double refreshRate();

} // namespace bathynomos::kit
