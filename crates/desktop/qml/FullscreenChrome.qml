import QtQuick
import QtQuick.Window
import QtQuick.Layouts
import QtQuick.Controls.Basic as Basic
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

Item {
    id: chrome
    required property var controller
    readonly property bool pinned: controller.preferences.fullscreen_bar_pinned === true
    readonly property int barHeight: AppStyle.Density.height+8
    // An RDP desktop on every screen is in a window of the RDP control's own, over LinXTerm's: the bar
    // then shows at the top of the screen LinXTerm's window is on, whether or not that is fullscreen.
    readonly property bool screensMode: controller.rdpOnAllScreens === true
    readonly property bool active: controller.fullscreen || screensMode
    property real areaX: controller.x
    property real areaY: controller.y
    property real areaWidth: controller.width
    readonly property int barWidth: Math.min(areaWidth,controller.rdpCanAllScreens || screensMode ? 980 : 860)
    property bool shown: pinned
    property double edgeSince: 0
    property double leaveSince: 0
    property bool testPointer: false
    property bool nativeActive:false
    property real testX: 0
    property real testY: 0
    function updatePointer(x,y,now) {
        if(pinned){shown=true;edgeSince=0;leaveSince=0;return}
        const edge=x>=0 && x<areaWidth && y>=0 && y<=2
        if(edge) {if(!edgeSince)edgeSince=now;if(now-edgeSince>=500)shown=true;leaveSince=0;return}
        edgeSince=0
        const inside=x>=(areaWidth-barWidth)/2 && x<(areaWidth+barWidth)/2 && y>=0 && y<barHeight+3
        if(shown && !inside){if(!leaveSince)leaveSince=now;if(now-leaveSince>=300)shown=false}else leaveSince=0
    }
    function reset(){shown=pinned;edgeSince=0;leaveSince=0}
    // The window comes back fullscreen from the taskbar.
    function minimize(){controller.minimizeWindow()}
    onPinnedChanged: reset()
    Connections {target:chrome.controller;function onVisibilityChanged(){chrome.reset()}}
    onScreensModeChanged: reset()
    Timer {interval:50;repeat:true;running:chrome.active
        onTriggered:{
            const p=chrome.testPointer ? {ok:true,native_active:true,mouse_x:chrome.testX,mouse_y:chrome.testY,x:chrome.controller.x,y:chrome.controller.y,width:chrome.controller.width} : JSON.parse(chrome.controller.manager.window_info(chrome.controller.objectName))
            chrome.nativeActive=p.native_active===true
            if(!p.ok)return
            // The pointer is measured from the window, or from its screen with a desktop on every screen.
            const whole=chrome.screensMode && p.screen_width>0
            chrome.areaX=whole ? p.screen_x : p.x;chrome.areaY=whole ? p.screen_y : p.y;chrome.areaWidth=whole ? p.screen_width : p.width
            chrome.updatePointer(p.x+p.mouse_x-chrome.areaX,p.y+p.mouse_y-chrome.areaY,Date.now())
        }
    }
    Component {id:bar
        Basic.Pane {
            padding:0
            palette.button:AppStyle.Theme.color("#39454f");palette.buttonText:AppStyle.Theme.color("#e1e9ef");palette.text:AppStyle.Theme.color("#e1e9ef");palette.highlight:AppStyle.Theme.color("#55758a");palette.base:AppStyle.Theme.color("#222a31");palette.mid:AppStyle.Theme.color("#71828f")
            background:Rectangle {color:AppStyle.Theme.color("#29333c");border.color:AppStyle.Theme.color("#7a8b99");radius:3}
            RowLayout {anchors.fill:parent;anchors.margins:4;spacing:5
                IconLabel {symbol:chrome.controller.embeddedRdp ? "rdp" : chrome.controller.vncTab ? "vnc" : "terminal";text:chrome.controller.activeName || "LinXTerm";Layout.fillWidth:true;elide:Text.ElideRight}
                IconButton {symbol:"view";text:"Next tab";visible:chrome.controller.terminals.length>1;onClicked:{const w=chrome.controller;const i=w.terminals.findIndex(t=>t.id===w.activeTab);w.activateTab(w.terminals[(i+1)%w.terminals.length].id)}}
                IconButton {symbol:"stop";text:"Stop retries";visible:["waiting","attempting"].includes(chrome.controller.retry.phase);onClicked:chrome.controller.reconnectCall("stop")}
                IconButton {symbol:"home";text:"Attach";visible:!chrome.controller.isPrimary && !!chrome.controller.activeTab;onClicked:chrome.controller.workspace.attach(chrome.controller.activeTab)}
                IconButton {symbol:"view";text:chrome.pinned ? "Pinned" : "Auto hide";checkable:true;checked:chrome.pinned;onClicked:chrome.controller.setBarPinned(!chrome.pinned)}
                IconButton {objectName:"FullscreenAllScreens";symbol:"screens";text:"All screens";visible:chrome.controller.rdpCanAllScreens && !chrome.screensMode;onClicked:chrome.controller.rdpAllScreens(true)}
                IconButton {objectName:"FullscreenOneScreen";symbol:"screens";text:"One screen";visible:chrome.screensMode;onClicked:chrome.controller.rdpAllScreens(false)}
                IconButton {objectName:"FullscreenMinimize";symbol:"minimize";text:"Minimize";onClicked:chrome.minimize()}
                IconButton {symbol:"fullscreen";text:"Windowed";visible:!chrome.screensMode;onClicked:chrome.controller.toggleFullscreen()}
            }
        }
    }
    Loader {anchors.top:parent.top;anchors.horizontalCenter:parent.horizontalCenter;width:chrome.barWidth;height:chrome.barHeight;visible:Qt.platform.os!=="windows" && chrome.controller.fullscreen && chrome.shown;sourceComponent:bar}
    // A separate, non-focusing surface stays above the Windows native RDP child.
    Window {
        id:nativeBar;transientParent:chrome.controller
        objectName:"LinXTermFullscreenBar-"+chrome.controller.windowKey
        flags:Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.WindowDoesNotAcceptFocus
        // The whole palette, from LinXTerm's theme, so that no colour comes from the system theme.
        palette.window:AppStyle.Theme.window;palette.windowText:AppStyle.Theme.windowText;palette.base:AppStyle.Theme.base;palette.alternateBase:AppStyle.Theme.alternateBase;palette.text:AppStyle.Theme.windowText;palette.button:AppStyle.Theme.button;palette.buttonText:AppStyle.Theme.windowText;palette.brightText:AppStyle.Theme.brightText;palette.highlight:AppStyle.Theme.highlight;palette.highlightedText:AppStyle.Theme.highlightedText;palette.light:AppStyle.Theme.rowHighlight;palette.midlight:AppStyle.Theme.rowPressed;palette.mid:AppStyle.Theme.mid;palette.dark:AppStyle.Theme.edge;palette.shadow:AppStyle.Theme.shadow;palette.placeholderText:AppStyle.Theme.placeholderText;palette.toolTipBase:AppStyle.Theme.toolTipBase;palette.toolTipText:AppStyle.Theme.windowText;palette.link:AppStyle.Theme.link;palette.linkVisited:AppStyle.Theme.linkVisited
        palette.disabled.text:AppStyle.Theme.disabledText;palette.disabled.windowText:AppStyle.Theme.disabledText;palette.disabled.buttonText:AppStyle.Theme.disabledText;palette.disabled.placeholderText:AppStyle.Theme.disabledText
        visible:Qt.platform.os==="windows" && chrome.controller.visible && chrome.controller.visibility!==Window.Minimized && chrome.active && chrome.shown && chrome.nativeActive
        x:chrome.areaX+(chrome.areaWidth-width)/2;y:chrome.areaY
        width:chrome.barWidth;height:chrome.barHeight;color:"transparent"
        Loader {anchors.fill:parent;sourceComponent:bar}
    }
}
