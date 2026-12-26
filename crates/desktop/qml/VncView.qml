import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Window
import app.linxterm
import LinXTerm.Pointer 1.0
import LinXTerm.Style 1.0 as AppStyle

// The picture and input for one VNC tab at a time. The connection itself belongs to its tab.
Item {
    id:view
    property var manager
    property string activeId:""
    property bool active:false
    property bool blocked:false
    /// Only the picture, for a screen that is part of something else: no bar, and the screen's own pointer.
    property bool bare:false
    property var overlayBlocked:function(){return false}
    property var snapshot:({})
    property string source:""
    // What is held down on the desktop, whose desktop it is, and where the pointer was last.
    property var pressedKeys:({})
    property int buttons:0
    property string heldOn:""
    property var lastPoint:({x:0,y:0})
    readonly property bool connected:snapshot.phase==="connected"
    // A binding is worked out again only when a property it reads changes, never when what a function
    // returns does. Without the tick, a dialog closing as the connection opened left input off.
    property int inputTick:0
    // How this computer's pointer looks over the desktop: the session's own choice, or Preferences'.
    property string preferredPointer:"dot"
    readonly property string pointerLook:snapshot.pointer || preferredPointer
    readonly property bool canInput:inputTick>=0 && connected && !blocked && !overlayBlocked() && !snapshot.view_only
    readonly property bool imageReady:picture.status===Image.Ready && source.length>0
    readonly property bool actualSize:snapshot.actual_size===true
    readonly property real deviceScale:Screen.devicePixelRatio
    function call(command,payload,secret){
        payload.id=activeId
        return JSON.parse(manager.vnc_action(command,JSON.stringify(payload),secret||""))
    }
    readonly property alias agentCursor:agentArrow
    property var copyText:null
    property var readClipboard:null
    function sendClipboard(){const r=call("send_clipboard",{text:readClipboard?readClipboard():""});takeFocus();return r}
    function poll(){
        if(!activeId.length){snapshot=({});source="";return}
        const value=call("status",{})
        if(!value.ok){snapshot=({phase:"closed",message:value.error});return}
        snapshot=value
        if(value.clipboard_text!==undefined && copyText)copyText(value.clipboard_text)
        if(value.frame_serial>0 && value.phase==="connected")source="image://vnc/"+activeId+"/"+value.frame_serial
        if(value.challenge && !password.visible)password.open()
        if(!value.challenge && password.visible)password.close()
        const at=value.agent_pointer,w=picture.paintedWidth,h=picture.paintedHeight
        agentArrow.follow(at && value.phase==="connected" && value.width>0?at:null,
            at?picture.x+(picture.width-w)/2+at.x*w/value.width:0,at?picture.y+(picture.height-h)/2+at.y*h/value.height:0)
    }
    function pointFrom(event){
        const w=picture.paintedWidth,h=picture.paintedHeight
        if(w<=0||h<=0||!snapshot.width)return null
        const left=(picture.width-w)/2,top=(picture.height-h)/2
        return {x:Math.max(0,Math.min(snapshot.width-1,Math.floor((event.x-left)*snapshot.width/w))),y:Math.max(0,Math.min(snapshot.height-1,Math.floor((event.y-top)*snapshot.height/h)))}
    }
    function pointer(event,mask){
        if(!canInput)return
        const p=pointFrom(event)
        if(p){lastPoint=p;heldOn=activeId;call("pointer",{x:p.x,y:p.y,buttons:mask})}
    }
    function buttonBit(button){return button===Qt.LeftButton?1:button===Qt.MiddleButton?2:button===Qt.RightButton?4:0}
    // Lets go of everything on the desktop it is held down on, which need not be the one in front any more:
    // the keys that changed the tab would otherwise stay down there. A button is let go where the pointer is.
    function releaseAll(){
        const say=function(command,payload){payload.id=heldOn;manager.vnc_action(command,JSON.stringify(payload),"")}
        if(heldOn.length){
            for(const key in pressedKeys)say("key",{keysym:pressedKeys[key],down:false})
            if(buttons)say("pointer",{x:lastPoint.x,y:lastPoint.y,buttons:0})
        }
        pressedKeys=({});buttons=0;heldOn=""
    }
    function takeFocus(){surface.forceActiveFocus()}
    onActiveIdChanged:{releaseAll();source="";snapshot=({});if(viewport){viewport.contentX=0;viewport.contentY=0}poll();if(active)takeFocus()}
    onActualSizeChanged:if(!actualSize){viewport.contentX=0;viewport.contentY=0}
    onActiveChanged:{if(active){poll();takeFocus()}else releaseAll()}
    Timer {interval:50;repeat:true;running:view.active && view.visible;onTriggered:{view.poll();view.inputTick++}}
    // The desktop's surround stays dark in either look, as a picture viewer's does.
    Rectangle {anchors.fill:parent;color:"#101010"}
    // Left cached: uncached, with few new frames, it captured as fully transparent with Qt 6.10.
    // RDP stays uncached and shows there, with frames arriving constantly. Each picture has its own
    // address here, and Qt bounds how much of what is unused it keeps.
    Flickable {
        id:viewport;objectName:"VncViewport"
        anchors.top:parent.top;anchors.left:parent.left;anchors.right:parent.right;anchors.bottom:statusBar.top
        clip:true;interactive:false
        contentWidth:Math.max(width,picture.width)
        contentHeight:Math.max(height,picture.height)
        Controls.ScrollBar.horizontal: Controls.ScrollBar {
            objectName:"VncScrollHorizontal"
            policy:viewport.contentWidth>viewport.width ? Controls.ScrollBar.AlwaysOn : Controls.ScrollBar.AlwaysOff
        }
        Controls.ScrollBar.vertical: Controls.ScrollBar {
            objectName:"VncScrollVertical"
            policy:viewport.contentHeight>viewport.height ? Controls.ScrollBar.AlwaysOn : Controls.ScrollBar.AlwaysOff
        }
        Image {
            id:picture;objectName:"VncPicture";source:view.source;asynchronous:false
            // Qt geometry is in device-independent pixels. Use one physical pixel per remote pixel.
            width:view.actualSize ? (view.snapshot.width || 0)/view.deviceScale : viewport.width
            height:view.actualSize ? (view.snapshot.height || 0)/view.deviceScale : viewport.height
            x:Math.round((parent.width-width)*view.deviceScale/2)/view.deviceScale
            y:Math.round((parent.height-height)*view.deviceScale/2)/view.deviceScale
            fillMode:Image.PreserveAspectFit;smooth:!view.actualSize;visible:view.source.length>0
        }
        AgentCursor {id:agentArrow}
        MouseArea {
            id:surface;objectName:"VncSurface";anchors.fill:picture;hoverEnabled:true;acceptedButtons:Qt.LeftButton|Qt.MiddleButton|Qt.RightButton
            cursorShape:!view.canInput?Qt.ArrowCursor:view.bare || view.pointerLook==="none"?Qt.BlankCursor:view.pointerLook==="arrow"?Qt.ArrowCursor:Qt.CrossCursor
            PointerDot {objectName:"VncPointerDot";anchors.fill:parent;shown:view.canInput && !view.bare && view.pointerLook==="dot"}
            onPositionChanged:function(mouse){view.pointer(mouse,view.buttons)}
            onPressed:function(mouse){surface.forceActiveFocus();view.buttons=view.buttons|view.buttonBit(mouse.button);view.pointer(mouse,view.buttons)}
            onReleased:function(mouse){view.buttons=view.buttons&~view.buttonBit(mouse.button);view.pointer(mouse,view.buttons)}
            onWheel:function(wheel){
                const bit=wheel.angleDelta.y>0?8:wheel.angleDelta.y<0?16:0
                if(bit){view.pointer(wheel,view.buttons|bit);view.pointer(wheel,view.buttons)}
                wheel.accepted=true
            }
            Keys.onPressed:function(event){
                if(!view.canInput)return
                const result=view.call("key",{key:AppStyle.MacKeys.key(event.key),text:event.text,down:true,shift:(event.modifiers&Qt.ShiftModifier)!==0,control:(event.modifiers&AppStyle.MacKeys.control)!==0,alt:(event.modifiers&Qt.AltModifier)!==0})
                if(result.ok){view.heldOn=view.activeId;view.pressedKeys[event.key]=result.keysym;event.accepted=true}
            }
            Keys.onReleased:function(event){
                if(!view.canInput || view.pressedKeys[event.key]===undefined)return
                view.call("key",{keysym:view.pressedKeys[event.key],down:false})
                delete view.pressedKeys[event.key]
                event.accepted=true
            }
            onActiveFocusChanged:{
                if(!view.connected)return
                if(!activeFocus)view.releaseAll()
                // What was copied on this computer goes along, as into any window.
                else if(view.bare)view.call("send_clipboard",{text:view.readClipboard?view.readClipboard():""})
            }
        }
    }
    Rectangle {
        id:statusBar
        anchors.left:parent.left;anchors.right:parent.right;anchors.bottom:parent.bottom;visible:!view.bare;height:view.bare?0:statusRow.implicitHeight+6;color:AppStyle.Theme.color("#202020")
        RowLayout {
            id:statusRow;anchors.left:parent.left;anchors.right:parent.right;anchors.verticalCenter:parent.verticalCenter;anchors.margins:6
            UiLabel {objectName:"VncStatus";Layout.fillWidth:true;textFormat:Text.PlainText;elide:Text.ElideRight
                text:view.connected?(view.snapshot.encrypted?"Encrypted. ":"VNC is not encrypted. ")+(view.snapshot.desktop_name||"")+" "+view.snapshot.width+" × "+view.snapshot.height+(view.snapshot.view_only?" · View only":""):(view.snapshot.message||"")}
            IconButton {objectName:"VncSendClipboard";visible:view.snapshot.clipboard===true && view.snapshot.view_only!==true;enabled:view.connected;symbol:"copy";text:"Send clipboard";onClicked:view.sendClipboard()}
            IconButton {
                objectName:"VncSizeToggle";symbol:"view";enabled:view.connected
                text:view.actualSize ? "Fit to tab" : "Actual size"
                onClicked:{
                    const result=view.call("actual_size",{enabled:!view.actualSize})
                    if(result.ok){view.poll();view.takeFocus()}
                }
            }
        }
    }
    UiDialog {
        id:password;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(430,parent.width-40);title:"VNC sign-in";standardButtons:Dialog.NoButton;closePolicy:Popup.NoAutoClose
        enterAccepts:request.kind!=="certificate"
        readonly property var request:view.snapshot.challenge||({})
        onOpened:if(enterAccepts)passwordField.forceActiveFocus()
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            UiLabel {text:password.request.prompt||"";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true}
            UiTextField {id:passwordField;objectName:"VncPassword";visible:password.request.kind!=="certificate";Layout.fillWidth:true;echoMode:password.request.kind==="username"?TextInput.Normal:TextInput.Password;selectByMouse:true;onAccepted:passwordOk.clicked()}
            UiLabel {visible:password.request.kind==="password";text:"Used for this connection only; never saved. Unless the status bar says Encrypted, VNC is not encrypted and checks only the first 8 characters.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#aaaaaa")}
            RowLayout {Layout.alignment:Qt.AlignHCenter
                IconButton {id:passwordOk;symbol:"accept";text:password.request.kind==="certificate"?"Accept once":"Continue";onClicked:{view.call("respond",{request_id:password.request.id},password.request.kind==="certificate"?"accept_once":passwordField.text);passwordField.clear();password.close()}}
                IconButton {objectName:"VncRememberCertificate";visible:password.request.kind==="certificate";symbol:"key";text:"Remember it";onClicked:{view.call("respond",{request_id:password.request.id},"accept_always");password.close()}}
                IconButton {visible:password.request.kind==="certificate";symbol:"cancel";text:"Cancel";onClicked:{view.call("respond",{request_id:password.request.id},"reject");password.close()}}
            }
        }
    }
    function answerPassword(text){const r=call("respond",{request_id:snapshot.challenge.id},text);password.close();return r}
}
