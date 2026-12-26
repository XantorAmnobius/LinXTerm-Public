import QtQuick
import QtWebEngine

// The profile that keeps sign-ins, made the way Qt 6.9 and later make one: its place on disk is
// given before it exists. Extensions can be switched on only for a profile made this way; one made
// as a WebEngineProfile element stops the engine when an extension is enabled. Older Qt has no
// such type, and BrowserProfiles.qml then makes the profile as before, without extensions.
WebEngineProfilePrototype {
}
