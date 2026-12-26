pragma Singleton
import QtQuick
// On a Mac, Qt calls the Command key Control and the Control key Meta, so that a program's Ctrl shortcuts are
// Command's there. What goes to another computer is the key that was really pressed: Control is its Ctrl, and
// Command the key with the Windows logo.
QtObject {
    readonly property bool mac:Qt.platform.os==="osx"
    readonly property int control:mac?Qt.MetaModifier:Qt.ControlModifier
    function key(pressed) {return !mac?pressed:pressed===Qt.Key_Control?Qt.Key_Meta:pressed===Qt.Key_Meta?Qt.Key_Control:pressed}
}
