pragma Singleton
import QtQuick
// What the window's shared parts note while a trace records: the hub listens and
// passes each note on. Off, nothing is noted.
QtObject {
    property bool on:false
    signal noted(string category, string event, var fields)
    function note(category, event, fields) { if(on) noted(category, event, fields || {}) }
}
