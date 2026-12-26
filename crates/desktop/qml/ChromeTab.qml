import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Window
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Where a tab shows the installed Chrome or Firefox. On Windows Chrome is a window of its own above
// this, so only what stands around it, or under a hole in it, is drawn here.
Item {
    id:view
    property bool shown:false
    property string tabId:""
    property bool covered:false
    /// The page's picture behind a see-through menu or dialog over it, on Windows; 0 for none.
    property int glassPicture:0
    /// From chrome_bridge.rs: stage, message, title, control, and downloads still coming.
    property var told:({stage:"opening",message:"Opening Chrome…"})
    readonly property bool open:told.stage==="open"
    readonly property string browser:told.browser || "Chrome"
    readonly property bool control:told.control===true
    /// Whether a click or key reaches Chrome now.
    readonly property bool usable:open && (Qt.platform.os==="windows" || !!screen.item && screen.item.canInput && screen.item.imageReady)
    /// The part Chrome fills.
    readonly property Item area:space
    /// For the screen Chrome is drawn on, on Linux.
    property var manager
    property var copyText:null
    property var readClipboard:null
    function takeFocus(){if(screen.item)screen.item.takeFocus()}
    signal front()
    signal again()
    signal endControl()
    function arrow(pointed){
        if(!pointed)return
        if(Qt.platform.os!=="windows"){drawnArrow.show(space.x+pointed.x,space.y+pointed.y,pointed.clicked===true);return}
        const at=space.mapToGlobal(pointed.x,pointed.y)
        arrowWindow.placeX=at.x;arrowWindow.placeY=at.y
        nativeArrow.show(arrowWindow.middle,arrowWindow.middle,pointed.clicked===true)
    }
    onShownChanged:if(!shown){nativeArrow.hide();drawnArrow.hide()}
    Rectangle {anchors.fill:parent;color:AppStyle.Theme.color("#202020")}
    Rectangle {
        id:strip;objectName:"ChromeControl";visible:view.control;anchors.left:parent.left;anchors.right:parent.right;anchors.top:parent.top
        height:visible?row.implicitHeight+6:0;color:AppStyle.Theme.color("#4a3a16")
        RowLayout {
            id:row;anchors.left:parent.left;anchors.right:parent.right;anchors.verticalCenter:parent.verticalCenter;anchors.leftMargin:8;anchors.rightMargin:6;spacing:8
            UiLabel {
                Layout.fillWidth:true;textFormat:Text.PlainText;elide:Text.ElideRight;color:AppStyle.Theme.color("#ffe2a0")
                text:"An agent can use this Chrome. Sites are told it is automated, and some, such as Google, refuse signing in meanwhile."
            }
            IconButton {objectName:"ChromeEndControl";symbol:"stop";text:"End control";onClicked:view.endControl();ToolTip.visible:hovered;ToolTip.text:"Chrome starts again without control and opens your pages again. What is typed in a form and not sent is lost."}
        }
    }
    Item {
        id:space;objectName:"ChromeSpace";anchors.left:parent.left;anchors.right:parent.right;anchors.top:strip.bottom;anchors.bottom:parent.bottom
        Image {id:glass;objectName:"ChromeGlass";anchors.fill:parent;cache:false;visible:view.open && view.glassPicture>0;source:visible?"image://glass/"+view.tabId+"/"+view.glassPicture:""}
        Loader {
            id:screen;anchors.fill:parent;visible:view.open;active:!!view.told.screen
            sourceComponent:VncView {
                objectName:"ChromeScreen";bare:true;manager:view.manager;activeId:view.told.screen || "";active:view.shown && view.open
                overlayBlocked:function(){return view.covered};copyText:view.copyText;readClipboard:view.readClipboard
            }
        }
    }
    ColumnLayout {
        visible:!view.open;anchors.centerIn:parent;width:Math.min(parent.width-48,560);spacing:AppStyle.Density.gap
        IconLabel {symbol:"globe";text:view.told.stage==="ended"?view.browser+" is not open":view.browser;font.bold:true}
        UiLabel {objectName:"ChromeMessage";Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#cccccc");text:view.told.message || ""}
        IconButton {objectName:"ChromeAgain";visible:view.told.stage==="ended";symbol:"refresh";text:"Open again";onClicked:view.again()}
        IconButton {visible:view.told.stage==="behind";symbol:"globe";text:"Show it here";onClicked:view.front()}
    }
    AgentCursor {id:drawnArrow}
    Window {
        id:arrowWindow;objectName:"LinXTermChromeAgentCursor"
        readonly property int middle:32
        property real placeX:0;property real placeY:0
        Behavior on placeX {enabled:nativeArrow.shown;NumberAnimation {duration:160;easing.type:Easing.OutCubic}}
        Behavior on placeY {enabled:nativeArrow.shown;NumberAnimation {duration:160;easing.type:Easing.OutCubic}}
        x:Math.round(placeX)-middle;y:Math.round(placeY)-middle;width:96;height:80
        color:"transparent";transientParent:view.Window.window
        flags:Qt.Tool | Qt.FramelessWindowHint | Qt.WindowTransparentForInput | Qt.WindowDoesNotAcceptFocus | Qt.NoDropShadowWindowHint
        visible:Qt.platform.os==="windows" && nativeArrow.opacity>0 && view.shown && view.open && !view.covered
        AgentCursor {id:nativeArrow}
    }
}
