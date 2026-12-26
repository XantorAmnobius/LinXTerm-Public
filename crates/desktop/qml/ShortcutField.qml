import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// A keyboard shortcut chosen by pressing it: click, press the keys, and it is
// written as LinXTerm writes shortcuts, such as Ctrl+Alt+PgDown. Escape leaves it as it was;
// Clear takes it away. LinXTerm checks it when it is saved.
RowLayout {
    id:field
    property string sequence:""
    property bool listening:false
    signal chosen(string sequence)
    spacing:4
    function keyName(key,text){
        if(key>=Qt.Key_A && key<=Qt.Key_Z)return String.fromCharCode(key)
        if(key>=Qt.Key_0 && key<=Qt.Key_9)return String.fromCharCode(key)
        if(key>=Qt.Key_F1 && key<=Qt.Key_F24)return "F"+(key-Qt.Key_F1+1)
        const named={[Qt.Key_PageUp]:"PgUp",[Qt.Key_PageDown]:"PgDown",[Qt.Key_Home]:"Home",[Qt.Key_End]:"End",[Qt.Key_Insert]:"Ins",[Qt.Key_Delete]:"Del",[Qt.Key_Left]:"Left",[Qt.Key_Right]:"Right",[Qt.Key_Up]:"Up",[Qt.Key_Down]:"Down",[Qt.Key_Space]:"Space"}
        return named[key] || ""
    }
    // The text a key press makes, or "" while only modifiers are held.
    function describe(key,modifiers){
        const name=keyName(key)
        if(!name)return ""
        const parts=[]
        if(modifiers & Qt.ControlModifier)parts.push("Ctrl")
        if(modifiers & Qt.AltModifier)parts.push("Alt")
        if(modifiers & Qt.ShiftModifier)parts.push("Shift")
        if(modifiers & Qt.MetaModifier)parts.push("Meta")
        parts.push(name)
        return parts.join("+")
    }
    Button {
        id:catcher
        objectName:field.objectName.length?field.objectName+"Keys":""
        Layout.fillWidth:true
        Layout.preferredWidth:180
        focusPolicy:Qt.StrongFocus
        text:field.listening?"Press the keys…":(field.sequence.length?field.sequence:"None")
        font.pixelSize:AppStyle.Typography.px(12)
        onClicked:{field.listening=true;forceActiveFocus()}
        onActiveFocusChanged:if(!activeFocus)field.listening=false
        Keys.onPressed:function(event){
            if(!field.listening)return
            event.accepted=true
            if(event.key===Qt.Key_Escape && event.modifiers===Qt.NoModifier){field.listening=false;return}
            const made=field.describe(event.key,event.modifiers)
            if(!made)return
            field.listening=false
            field.chosen(made)
        }
        // Tab and Backtab would leave the field instead of being caught.
        Keys.onShortcutOverride:function(event){if(field.listening)event.accepted=true}
    }
    IconButton {symbol:"delete";text:"Clear";enabled:field.sequence.length>0;onClicked:field.chosen("")}
}
