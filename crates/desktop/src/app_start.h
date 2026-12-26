#ifndef LINXTERM_APP_START_H
#define LINXTERM_APP_START_H
#include <QGuiApplication>
#include <memory>
#include <stdlib.h>

// On Windows, Qt rebuilds its arguments from the wide command line only when it is given the C
// runtime's own argv; any other copy, such as UTF-8 strings, is decoded in the 8-bit code page,
// which changes letters outside it (such as λ). So the window starts Qt with that argv there.
// Elsewhere this returns nothing and the usual constructor runs.
inline std::unique_ptr<QGuiApplication> new_gui_application_native() {
#ifdef Q_OS_WIN
    if (!__argv) return nullptr;
    // Qt keeps a reference to the count for the application's life.
    static int count = __argc;
    return std::make_unique<QGuiApplication>(count, __argv);
#else
    return nullptr;
#endif
}
#endif
