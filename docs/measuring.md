# Measuring a scroll on a real device

A simulated screen does not show how a phone paces its pictures. The Android applications can note it, from version 0.4.2:

1. In the settings, open the updates, and tap the number of the version seven times. `0 / 8` shows for a moment.
2. Go to a list or a grid, and make the eight gestures to measure.
3. Two seconds after the last one, `✓` shows with the name of a file, which is in the downloads of the device. Nothing is sent.

It needs Android 10. A gesture is one finger that moves and leaves the screen. After 90 seconds, it stops with what it has.

Each line starts with the time when it was told, in milliseconds, on the clock of the application. `clock` gives that of Android at the same moment, which `touch` and `shown` use.

| Line | What follows |
| --- | --- |
| `device`, `application`, `rates`, `saver`, `density` | the model, the version, the rates of the screen, whether the battery saver is on and how hot the device is, the pixels in a point |
| `touch` | the step (0 pressed, 1 moved, 2 left, 3 lost), its time, x and y in points |
| `next` | the time that a picture shows and the place given to the view |
| `leave` | the speed of the finger that left, across and down, in points a second |
| `sync`, `draw`, `drawn`, `swap` | Qt prepares a picture, starts to draw it, ends, and has given it to Android |
| `tells` | what the device tells of each picture, in the order of `shown` |
| `shown` | the number of the picture, when its drawing was complete, when Android took it, and when the screen showed it, or `-`: a picture without the last one was most likely never shown |
| `rate` | the rate of the screen, which changed |
