import QtQuick
import QtQml
import QtQuick.Window
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

Item {
    id: view
    property var manager
    property var controller
    property var tabs: []
    property string activeId: ""
    property bool blocked: false
    property var overlayBlocked: function() { return false }
    property var overlayRects: function() { return [] }
    // The desktop's picture behind a see-through menu or dialog over it, on Windows; 0 for none (native_glass.h).
    property int glassPicture:0
    // Asked for again once that picture has come, or was drawn: the hole for the menu waits for it.
    Timer {id:glassDrawn;onTriggered:view.sync()}
    property var lastSnapshot: ({})
    property string status: ""
    property string state: "ready"
    readonly property string resolutionText: lastSnapshot.frame_width>0 ? lastSnapshot.frame_width+" × "+lastSnapshot.frame_height : ""
    readonly property string resizeText: !lastSnapshot.dynamic_resolution ? "Fixed resolution" : lastSnapshot.resize_error || (lastSnapshot.resize_state === "matched" ? "Matches tab" : lastSnapshot.resize_state === "waiting_for_server" ? "Waiting for display control" : lastSnapshot.resize_state === "server_kept_resolution" ? "Server kept its resolution; Fit scales the image" : "Updating resolution…")
    property bool fit: true
    // Connected, or on its way.
    readonly property bool live: !["ready","disconnected","error"].includes(state)
    readonly property bool windowVisible:Window.window && Window.window.visible && Window.window.visibility!==Window.Minimized
    readonly property bool fullscreen: Window.window && Window.window.visibility === Window.FullScreen
    function toggleFullscreen(){if(controller)controller.toggleFullscreen();else if(Window.window){if(fullscreen)Window.window.showNormal();else Window.window.showFullScreen()}}
    readonly property bool framebuffer: Qt.platform.os !== "windows"
    // Every screen of this computer, each one a screen of the remote computer's: Windows' RDP control
    // does it in a window of its own, with its own bar at the top to minimize it or come back.
    // On Linux and a Mac, where FreeRDP's picture is drawn here, a window on each screen shows its part of it.
    readonly property bool allScreens: lastSnapshot.all_screens === true
    readonly property bool canAllScreens: lastSnapshot.multi_screen === true && (framebuffer ? Qt.application.screens.length > 1 : lastSnapshot.screens > 1)
    // Minimized with LinXTerm, the windows on the screens go too, and come back with it.
    property bool screensHidden: false
    readonly property bool screensShown: framebuffer && allScreens && !screensHidden
    function screenLayout() {
        const all=Qt.application.screens, list=[]
        for (let i=0;i<all.length;i++) {
            const s=all[i], ratio=s.devicePixelRatio || 1
            list.push({screen:i,x:Math.round(s.virtualX*ratio),y:Math.round(s.virtualY*ratio),width:Math.round(s.width*ratio),height:Math.round(s.height*ratio)})
        }
        return list
    }
    function setAllScreens(on) {
        if (on && lastSnapshot.keeps_size === true) { say(oneScreenOnly); return {ok:false,error:oneScreenOnly} }
        const value=call("screens",framebuffer ? {id:activeId,all:on,screens:on ? screenLayout() : []} : {id:activeId,all:on})
        say(value.ok ? (on ? onEveryScreen : "Back on one screen.") : value.error)
        if (value.ok) { screensHidden=false; lastSnapshot=Object.assign({},lastSnapshot,{all_screens:on}) }
        return value
    }
    readonly property string onEveryScreen: "On every screen. The bar at the top of the screen returns to one."
    // Something to tell the person, shown in the tab's bar for a while in place of the connection's state.
    property string note: ""
    function say(text) { note=text; noteEnds.restart() }
    Timer { id:noteEnds; interval:15000; onTriggered:view.note="" }
    // A remote computer with a screen of its own, such as KDE's, takes no notice of the screens here.
    // On every screen its desktop covered one of them, with an empty tab left on the other.
    readonly property string oneScreenOnly: "The remote computer sends one screen of its own size, so its desktop stays in this tab."
    property double screensSince: 0
    property string screensFrom: ""
    function checkScreens() {
        if (!allScreens || !screensSince || Date.now()-screensSince<8000) return
        screensSince=0
        const s=lastSnapshot, whole=s.frame_width>=s.whole_width && s.frame_height>=s.whole_height
        if (s.whole_width>0 && !whole && s.frame_width+"x"+s.frame_height === screensFrom && setAllScreens(false).ok) say(oneScreenOnly)
    }
    // A session set to open on every screen goes there once connected, once for each connection.
    property string screensStartedFor: ""
    function startOnScreens() {
        const tab=tabs.find(t=>t.id===activeId)
        if (!tab || !tab.all_screens || allScreens || !canAllScreens) return
        const ready=framebuffer ? state === "connected" && lastSnapshot.frame_serial>0 : state === "logged_on"
        const key=activeId+":"+(lastSnapshot.generation || 0)
        if (!ready || screensStartedFor === key) return
        // Once it has taken a size from here, or has a size the session set: one that never does stays in its tab.
        // Windows was told of every screen while connecting, and may be as large as them all already.
        const s=lastSnapshot, whole=s.whole_width>0 && s.frame_width>=s.whole_width && s.frame_height>=s.whole_height
        if (!whole && !["matched","fixed"].includes(s.resize_state) && s.keeps_size !== true) return
        screensStartedFor=key; setAllScreens(true)
    }
    function minimizeScreens() { screensHidden=true; if (Window.window) Window.window.showMinimized() }
    // Worked out again on each sync: a binding does not notice what a function returns changing.
    property int inputTick: 0
    readonly property bool canInput: inputTick >= 0 && framebuffer && state === "connected" && !blocked && !overlayBlocked()
    property string frameSource: ""
    property string certificateTarget: ""
    property var certificateDetails: ({})
    property bool certificateAnswered: false
    property string certificateHandledKey: ""
    function answerCertificate(accept,remember) {
        certificateAnswered=true
        certificateHandledKey=certificateTarget+":"+certificateDetails.request_id
        call("trust",{id:certificateTarget,request_id:certificateDetails.request_id,accept:accept,remember:accept && remember===true})
        certificateDialog.close()
    }
    readonly property bool imageReady: desktopImage.status === Image.Ready
    function input(event) {
        event.id=activeId
        const result=call("input",event)
        if(!result.ok) status=result.error
    }
    function releaseInput() { if(framebuffer && activeId.length) call("input",{id:activeId,op:"release_all"}) }
    property string credentialTarget: ""
    property string credentialUsername: ""
    property string credentialError: ""
    property var credentialMeta:({})
    property bool automaticSaved:false
    property bool credentialSubmitted:false
    readonly property string credentialNotice:lastSnapshot.credential_notice || ""
    function preparePassword(user){credentialMeta=call("credential_prepare",{id:credentialTarget,username:user})}
    function submitPassword(saved){
        if(!credentialUser.text.trim().length){credentialError="Enter a username.";return}
        const value=call("connect",{id:credentialTarget,username:credentialUser.text.trim(),use_saved:saved,remember:rememberRdp.checked},saved ? "" : credentialPassword.text)
        // Through an SSH gateway that is not ready yet: the password waits in its field and Connect is
        // tried again each second, for two minutes; a question from the gateway opens Tunnels once.
        if(value.gateway_waiting){
            credentialError=value.error
            if(value.open_tunnels && !gatewayRetry.asked && controller && controller.showTunnels){gatewayRetry.asked=true;controller.showTunnels()}
            if(gatewayRetry.tries<120){gatewayRetry.tries++;gatewayRetry.saved=saved;gatewayRetry.restart()}
            return
        }
        gatewayRetry.tries=0;gatewayRetry.asked=false
        credentialPassword.clear();automaticSaved=false
        if(value.ok){credentialSubmitted=true;credentialUsername=credentialUser.text.trim();credentials.close();sync()}else credentialError=value.error
    }
    Timer { id:gatewayRetry; property bool saved:false; property bool asked:false; property int tries:0; interval:1000; onTriggered:if(credentials.opened)view.submitPassword(saved) }
    function call(command,payload,password) {
        return JSON.parse(manager.rdp_action(command,JSON.stringify(payload),password || ""))
    }
    // On Linux the clipboard follows only while the remote picture has the keyboard.
    function focusRemote() { if(framebuffer) remoteArea.forceActiveFocus() }
    function sendKeys(chord) { const value=call("send_keys",{id:activeId,chord:chord}); status=value.ok ? value.message : value.error; return value }
    function signIn(username) {
        gatewayRetry.tries=0;gatewayRetry.asked=false
        credentialTarget = activeId; credentialUsername = username || ""
        credentialUser.text = credentialUsername; credentialPassword.clear(); credentialError = "";rememberRdp.checked=false;automaticSaved=true;credentialSubmitted=false;preparePassword(credentialUsername)
        credentials.open(); credentialPassword.forceActiveFocus()
    }
    Timer {interval:100;repeat:true;running:credentials.visible
        onTriggered:{view.credentialMeta=view.call("credentials",{id:view.credentialTarget});if(view.automaticSaved && view.credentialMeta.available && credentialPassword.text.length===0){view.automaticSaved=false;view.submitPassword(true)}}
    }
    // Where an agent points, as a share of the desktop. On Windows the desktop is a window of its own
    // above everything drawn here, so there the arrow is in a small window above that one.
    // Where the desktop is in its place here, as shares of it: a desktop with a size of its own keeps its shape.
    readonly property var place: !framebuffer && lastSnapshot.place || [0,0,1,1]
    function followAgent(pointer) {
        const at=pointer || {x:0,y:0}
        if (framebuffer) { agentArrow.follow(pointer,at.x*remoteArea.width,at.y*remoteArea.height); return }
        const spot=viewport.mapToGlobal((place[0]+at.x*place[2])*viewport.width,(place[1]+at.y*place[3])*viewport.height)
        arrowWindow.placeX=spot.x; arrowWindow.placeY=spot.y
        nativeArrow.follow(pointer,arrowWindow.middle,arrowWindow.middle)
    }
    Window {
        id:arrowWindow; objectName:"LinXTermAgentCursor"
        readonly property int middle:32
        property real placeX:0; property real placeY:0
        Behavior on placeX {enabled:nativeArrow.shown;NumberAnimation {duration:160;easing.type:Easing.OutCubic}}
        Behavior on placeY {enabled:nativeArrow.shown;NumberAnimation {duration:160;easing.type:Easing.OutCubic}}
        x:Math.round(placeX)-middle; y:Math.round(placeY)-middle; width:96; height:80
        color:"transparent"; transientParent:view.Window.window
        flags:Qt.Tool | Qt.FramelessWindowHint | Qt.WindowTransparentForInput | Qt.WindowDoesNotAcceptFocus | Qt.NoDropShadowWindowHint
        visible:!view.framebuffer && nativeArrow.opacity>0 && view.windowVisible && view.visible && !view.allScreens && !view.blocked && !view.overlayBlocked()
        AgentCursor {id:nativeArrow}
    }
    function sync(places) {
        const point = viewport.mapToItem(null,0,0)
        // On Windows the desktop is a window of its own on top of everything drawn here. It stays up with
        // holes for what is open over it. On Linux it is drawn here, so nothing needs a hole.
        const covered=overlayBlocked()
        const overNative=!framebuffer && covered
        // Tooltips get holes too, without blocking the desktop.
        const holes=!framebuffer ? places || overlayRects() : []
        for (let i=0;i<tabs.length;i++) {
            const tab=tabs[i]; if (tab.protocol !== "rdp-embedded") continue
            const active=tab.id === activeId
            const onScreens=framebuffer && active && screensShown
            const value=call("viewport",{id:tab.id,window:Window.window ? Window.window.objectName : "LinXTermMainWindow",x:point.x,y:point.y,width:viewport.width,height:viewport.height,scale:Screen.devicePixelRatio,hold_size:manager.playing_target===tab.id,visible:onScreens || (active && windowVisible && view.visible && !blocked && (!framebuffer || !covered) && !credentials.visible),overlaid:overNative && active,holes:active ? holes : [],glass:AppStyle.Theme.glass,clipboard_active:(remoteArea.activeFocus && windowVisible || onScreens && view.screenFocus) && Qt.application.state === Qt.ApplicationActive})
            // The minimize button of the control's own bar, with the desktop on every screen.
            if (value.minimize_asked && Window.window) Window.window.showMinimized()
            if (active) {
                glassPicture=value.picture || 0;if(value.picture_again>0){glassDrawn.interval=value.picture_again;glassDrawn.restart()}
                lastSnapshot=value; fit=value.fit !== false; status=value.ok ? value.message : value.error; state=value.state || "error"
                frameSource=value.frame_serial>0 ? "image://rdp/"+activeId+"/"+value.generation+"/"+value.frame_serial : ""
                followAgent(value.ok && !allScreens ? value.agent_pointer : null)
                startOnScreens();checkScreens()
                if(framebuffer && value.certificate && value.certificate.request_id && activeId+":"+value.certificate.request_id !== certificateHandledKey && !certificateDialog.visible && !blocked && !overlayBlocked()) {
                    certificateTarget=activeId;certificateDetails=value.certificate;certificateAnswered=false;certificateDialog.open()
                }
            }
        }
    }
    // Another tab chosen takes the desktop off the screens first.
    property string screensTab: ""
    onAllScreensChanged: { screensTab=allScreens ? activeId : ""; screensSince=allScreens ? Date.now() : 0; screensFrom=lastSnapshot.frame_width+"x"+lastSnapshot.frame_height; if (!allScreens && note === onEveryScreen) say("Back on one screen.") }
    onActiveIdChanged: { if (screensTab.length && screensTab !== activeId) { call("screens",{id:screensTab,all:false}); screensTab=""; screensHidden=false } status=""; note=""; frameSource=""; fit=true; credentialUsername=(tabs.find(t=>t.id===activeId) || {}).username || ""; sync() }
    onVisibleChanged: sync()
    onBlockedChanged: sync()
    // Back from minimized, the desktop returns to the screens.
    onWindowVisibleChanged:{if(!windowVisible)releaseInput();else{screensHidden=false;refreshPicture()}sync()}
    // The picture asked for again from the remote computer, on Linux, where LinXTerm draws it.
    function refreshPicture(){if(framebuffer && activeId.length && (state==="connected" || state==="logged_on"))call("refresh",{id:activeId})}
    Connections { target:view.Window.window; function onActiveChanged(){if(view.Window.window && view.Window.window.active)view.refreshPicture()} }
    ColumnLayout {
        anchors.fill:parent; spacing:0
        Rectangle {
            visible:!view.fullscreen; Layout.fillWidth:true; Layout.preferredHeight:AppStyle.Density.height+6; color:AppStyle.Theme.color("#293b48"); border.color:AppStyle.Theme.color("#596b77")
            RowLayout { anchors.fill:parent; anchors.leftMargin:5; anchors.rightMargin:5; spacing:5
                IconButton {id:fitButton; symbol:"view"; text:view.fit ? "Fit: on" : "Fit: off"; implicitHeight:AppStyle.Density.height; onClicked: { const value=view.call("fit",{id:view.activeId,fit:!view.fit}); if(value.ok) view.fit=!view.fit; else view.status=value.error } }
                IconButton { symbol:"fullscreen"; text:view.fullscreen ? "Restore" : "Fullscreen"; implicitHeight:AppStyle.Density.height; onClicked:view.toggleFullscreen() }
                IconButton { objectName:"rdpAllScreens"; symbol:"screens"; text:"All screens"; visible:view.canAllScreens; enabled:view.state === "logged_on" || view.framebuffer && view.state === "connected"; implicitHeight:AppStyle.Density.height; onClicked:view.setAllScreens(true)
                    ToolTip.visible:hovered; ToolTip.delay:1000; ToolTip.text:"Show the remote desktop on every screen of this computer" }
                // Keys this computer would keep for itself, sent to the remote desktop instead.
                IconButton { objectName:"rdpKeys"; symbol:"keyboard"; text:"Keys"; enabled:view.state === "connected" || view.state === "logged_on"; implicitHeight:AppStyle.Density.height; onClicked:keysMenu.popup() }
                IconMenu { id:keysMenu
                    MenuItem { text:"Ctrl+Alt+Del"; onTriggered:view.sendKeys("Ctrl+Alt+Delete") }
                    MenuItem { text:"Ctrl+Shift+Esc (Task Manager)"; onTriggered:view.sendKeys("Ctrl+Shift+Escape") }
                    MenuItem { text:"Windows key"; onTriggered:view.sendKeys("Win") }
                    MenuItem { text:"Alt+Tab"; onTriggered:view.sendKeys("Alt+Tab") }
                    MenuSeparator { visible:view.framebuffer; height:visible?implicitHeight:0 }
                    MenuItem { objectName:"rdpRefresh"; text:"Refresh the picture"; visible:view.framebuffer; height:visible?implicitHeight:0; onTriggered:view.refreshPicture() }
                }
                // One of the two at a time: what can be done now.
                IconButton { objectName:"rdpReconnect"; symbol:"reconnect"; text:view.state === "ready" ? "Connect…" : "Reconnect…"; visible:!view.live; implicitHeight:AppStyle.Density.height; onClicked:view.signIn(view.credentialUsername) }
                UiLabel { objectName:"rdpStatus"; text:view.note || view.status; textFormat:Text.PlainText; Layout.fillWidth:true; elide:Text.ElideRight; font.pixelSize:AppStyle.Typography.px(11); color:AppStyle.Theme.color("#e2e6e9") }
                UiLabel { text:view.resolutionText; visible:text.length>0; font.pixelSize:AppStyle.Typography.px(11); color:AppStyle.Theme.color("#d1dbe2"); ToolTip.visible:resolutionHover.containsMouse; ToolTip.delay:1000; ToolTip.text:view.resizeText; MouseArea { id:resolutionHover; anchors.fill:parent;hoverEnabled:true;acceptedButtons:Qt.NoButton } }
                IconButton { objectName:"rdpDisconnect"; symbol:"close"; text:"Disconnect"; visible:view.live; implicitHeight:AppStyle.Density.height; onClicked: { const value=view.call("disconnect",{id:view.activeId}); view.status=value.ok ? value.message : value.error } }
            }
        }
        Item { id:viewport; Layout.fillWidth:true; Layout.fillHeight:true; clip:true
            Image {objectName:"RdpGlass";x:view.place[0]*parent.width;y:view.place[1]*parent.height;width:view.place[2]*parent.width;height:view.place[3]*parent.height;cache:false;visible:view.glassPicture>0;source:visible?"image://glass/"+view.activeId+"/"+view.glassPicture:""}
            UiLabel { visible:!view.framebuffer || !view.frameSource.length; anchors.centerIn:parent; width:parent.width-50; horizontalAlignment:Text.AlignHCenter; wrapMode:Text.WordWrap; textFormat:Text.PlainText; text:view.status || "Embedded remote desktop"; color:AppStyle.Theme.color("#bbbbbb") }
            ScrollView {
                anchors.fill:parent; visible:view.framebuffer && view.frameSource.length>0; clip:true
                contentWidth:view.fit ? availableWidth : desktopImage.width
                contentHeight:view.fit ? availableHeight : desktopImage.height
                Item {
                    width:view.fit ? parent.width : desktopImage.width; height:view.fit ? parent.height : desktopImage.height
                    Image {
                        id:desktopImage; objectName:"RdpFramebuffer"
                        width:view.fit ? viewport.width : view.lastSnapshot.frame_width || 1
                        height:view.fit ? viewport.height : view.lastSnapshot.frame_height || 1
                        source:view.frameSource; fillMode:view.fit ? Image.PreserveAspectFit : Image.Pad
                        cache:false; asynchronous:false; smooth:view.fit
                        opacity:view.state === "connected" ? 1 : 0.45
                        AgentCursor {id:agentArrow;parent:remoteArea}
                        MouseArea {
                            id:remoteArea; anchors.centerIn:parent; width:parent.paintedWidth; height:parent.paintedHeight
                            enabled:view.canInput; acceptedButtons:Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
                            hoverEnabled:true; focus:false
                            function point(event) { return {x:Math.floor(event.x*view.lastSnapshot.frame_width/width),y:Math.floor(event.y*view.lastSnapshot.frame_height/height)} }
                            function sendPointer(op,event,down) { const p=point(event);view.input({op:op,x:p.x,y:p.y,button:event.button || 0,down:down}) }
                            onPressed: function(mouse) { forceActiveFocus();sendPointer("button",mouse,true) }
                            onReleased: function(mouse) { sendPointer("button",mouse,false) }
                            onPositionChanged: function(mouse) { sendPointer("move",mouse,false) }
                            onWheel: function(wheel) { const p=point(wheel);view.input({op:"wheel",x:p.x,y:p.y,delta:Math.max(-255,Math.min(255,wheel.angleDelta.y))});wheel.accepted=true }
                            onCanceled:view.releaseInput()
                            onActiveFocusChanged:if(!activeFocus) view.releaseInput()
                            onEnabledChanged:if(!enabled) view.releaseInput()
                            Keys.onPressed: function(event) {
                                if(event.isAutoRepeat && event.key === Qt.Key_Shift) {event.accepted=true;return}
                                const printable=event.text.length>0 && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) && event.key<Qt.Key_Escape
                                if(printable) view.input({op:"text",text:event.text})
                                else view.input({op:"key",key:AppStyle.MacKeys.key(event.key),down:true})
                                event.accepted=true
                            }
                            Keys.onReleased: function(event) {view.input({op:"key",key:AppStyle.MacKeys.key(event.key),down:false});event.accepted=true}
                        }
                    }
                }
            }
        }
    }
    Timer { interval:100; repeat:true; running:view.tabs.some(t=>t.protocol === "rdp-embedded"); onTriggered:{view.sync();view.inputTick++} }
    // Whether a window on the screens has the keyboard, for the clipboard.
    property bool screenFocus: false
    // The desktop on every screen of this computer, on Linux: a frameless window on each, showing
    // its part of the one picture, with the pointer placed on the whole desktop.
    Instantiator {
        model: view.screensShown ? (view.lastSnapshot.monitors || []) : []
        delegate: Window {
            id: screenWindow
            required property var modelData
            required property int index
            objectName: "LinXTermRdpScreen-"+index
            title: "LinXTerm remote desktop"
            screen: Qt.application.screens[modelData.screen] || Qt.application.screens[0]
            x: screen.virtualX; y: screen.virtualY; width: screen.width; height: screen.height
            flags: Qt.Window | Qt.FramelessWindowHint
            color: "black"
            visibility: Window.FullScreen
            onActiveChanged: view.screenFocus=active
            Image {
                anchors.fill: parent; objectName: "RdpScreenPicture"
                source: view.frameSource; cache: false; asynchronous: false; smooth: true
                sourceClipRect: Qt.rect(screenWindow.modelData.left,screenWindow.modelData.top,screenWindow.modelData.width,screenWindow.modelData.height)
                fillMode: Image.Stretch
            }
            MouseArea {
                id: screenArea; anchors.fill: parent; enabled: view.state === "connected"
                acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton; hoverEnabled: true
                function point(event) { return {x:screenWindow.modelData.left+Math.floor(event.x*screenWindow.modelData.width/width),y:screenWindow.modelData.top+Math.floor(event.y*screenWindow.modelData.height/height)} }
                function sendPointer(op,event,down) { const p=point(event);view.input({op:op,x:p.x,y:p.y,button:event.button || 0,down:down}) }
                onPressed: function(mouse) { forceActiveFocus();sendPointer("button",mouse,true) }
                onReleased: function(mouse) { sendPointer("button",mouse,false) }
                onPositionChanged: function(mouse) { sendPointer("move",mouse,false); bar.wanted=mouse.y<4 || (bar.shown && mouse.y<bar.height) }
                onWheel: function(wheel) { const p=point(wheel);view.input({op:"wheel",x:p.x,y:p.y,delta:Math.max(-255,Math.min(255,wheel.angleDelta.y))});wheel.accepted=true }
                onCanceled: view.releaseInput()
                onActiveFocusChanged: if(!activeFocus) view.releaseInput()
                Keys.onPressed: function(event) {
                    if(event.isAutoRepeat && event.key === Qt.Key_Shift) {event.accepted=true;return}
                    const printable=event.text.length>0 && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) && event.key<Qt.Key_Escape
                    if(printable) view.input({op:"text",text:event.text})
                    else view.input({op:"key",key:AppStyle.MacKeys.key(event.key),down:true})
                    event.accepted=true
                }
                Keys.onReleased: function(event) {view.input({op:"key",key:AppStyle.MacKeys.key(event.key),down:false});event.accepted=true}
            }
            Component.onCompleted: if (index === 0) { requestActivate(); screenArea.forceActiveFocus() }
            // The bar at the top of the main screen, shown with the pointer at its top edge.
            Rectangle {
                id: bar; objectName: "RdpScreensBar"
                property bool wanted: false
                readonly property bool shown: screenWindow.index === 0 && wanted
                visible: shown; anchors.horizontalCenter: parent.horizontalCenter; y: 0
                width: barRow.implicitWidth+16; height: AppStyle.Density.height+10; radius: 4
                color: AppStyle.Theme.color("#293b48"); border.color: AppStyle.Theme.color("#596b77")
                HoverHandler { onHoveredChanged: if(!hovered) bar.wanted=false }
                RowLayout { id: barRow; anchors.centerIn: parent; spacing: 6
                    UiLabel { text: view.tabs.find(t=>t.id===view.activeId) ? view.tabs.find(t=>t.id===view.activeId).title || "" : ""; textFormat: Text.PlainText; color: AppStyle.Theme.color("#e2e6e9") }
                    IconButton { objectName: "RdpScreensOne"; symbol: "screens"; text: "One screen"; implicitHeight: AppStyle.Density.height; onClicked: view.setAllScreens(false) }
                    IconButton { objectName: "RdpScreensMinimize"; symbol: "minimize"; text: "Minimize"; implicitHeight: AppStyle.Density.height; onClicked: view.minimizeScreens() }
                }
            }
        }
    }
    UiDialog {
        id:certificateDialog; parent:Controls.Overlay.overlay; anchors.centerIn:parent; modal:true
        width:Math.min(620,parent.width-40); title:"Verify remote desktop certificate"; standardButtons:Dialog.NoButton
        enterAccepts:false
        closePolicy:Popup.NoAutoClose
        onClosed:{view.certificateHandledKey=view.certificateTarget+":"+view.certificateDetails.request_id;if(!view.certificateAnswered) view.call("trust",{id:view.certificateTarget,request_id:view.certificateDetails.request_id,accept:false})}
        contentItem:ColumnLayout { spacing:AppStyle.Density.gap
            UiLabel { text:view.certificateDetails.changed ? "Warning: this is not the certificate remembered for this computer. Someone may be intercepting the connection. Connect only if its administrator confirms the new fingerprint." : "This certificate could not be verified automatically. Verify the fingerprint with the remote computer's administrator."; textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:view.certificateDetails.changed ? AppStyle.Theme.color("#ff7b72") : AppStyle.Theme.color("#e0b26d")}
            UiLabel { text:(view.certificateDetails.host || "")+":"+(view.certificateDetails.port || ""); textFormat:Text.PlainText; font.bold:true }
            UiLabel { text:"Subject: "+(view.certificateDetails.subject || "")+"\nIssuer: "+(view.certificateDetails.issuer || "");textFormat:Text.PlainText;wrapMode:Text.WrapAnywhere;Layout.fillWidth:true }
            UiLabel { text:"Fingerprint" }
            TextArea { text:view.certificateDetails.fingerprint || "";textFormat:TextEdit.PlainText;readOnly:true;selectByMouse:true;wrapMode:TextEdit.WrapAnywhere;Layout.fillWidth:true }
            RowLayout { Layout.alignment:Qt.AlignHCenter
                IconButton { symbol:"connect";text:"Accept once";onClicked:view.answerCertificate(true) }
                IconButton { objectName:"RdpRememberCertificate";symbol:"key";text:view.certificateDetails.changed?"Remember the new one":"Remember this certificate";onClicked:view.answerCertificate(true,true) }
                IconButton { symbol:"cancel";text:"Reject";onClicked:certificateDialog.close() }
            }
        }
    }
    UiDialog {
        id:credentials; parent:Controls.Overlay.overlay; anchors.centerIn:parent; modal:true; width:430
        title:"Remote desktop sign-in"; standardButtons:Dialog.NoButton
        onClosed:{credentialPassword.clear();automaticSaved=false;if(!credentialSubmitted)manager.reconnect_action("stop",JSON.stringify({id:view.credentialTarget}))}
        contentItem:ColumnLayout { spacing:AppStyle.Density.gap
            UiLabel { text:"Enter the remote account for this connection."; textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true }
            UiLabel { text:"Username (or DOMAIN\\username)"; textFormat:Text.PlainText }
            UiTextField { id:credentialUser; Layout.fillWidth:true; selectByMouse:true; maximumLength:256;onTextEdited:view.automaticSaved=false;onEditingFinished:view.preparePassword(text.trim()) }
            UiLabel { text:"Password" }
            UiTextField { id:credentialPassword; Layout.fillWidth:true; echoMode:TextInput.Password; maximumLength:1024; onAccepted:connectButton.clicked() }
            UiCheckBox {id:rememberRdp;text:"Remember password in the system vault";visible:view.credentialMeta.policy==="ask"}
            UiLabel {text:view.credentialMeta.phase==="checking" ? "Checking the system vault…" : view.credentialMeta.message || (view.credentialMeta.policy==="always" ? "This connection saves its password in the system vault after successful sign-in." : view.credentialMeta.policy==="never" ? "Password saving and saved-password reuse are disabled for this connection." : "Remembering a password uses the system vault after successful sign-in.");textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#aaaaaa")}
            UiLabel { text:"Passwords never appear in LinXTerm session/configuration files or MCP responses."; textFormat:Text.PlainText; wrapMode:Text.WordWrap; Layout.fillWidth:true; color:AppStyle.Theme.color("#aaaaaa"); font.pixelSize:AppStyle.Typography.px(11) }
            UiLabel { visible:view.credentialError.length>0; text:view.credentialError; textFormat:Text.PlainText; color:AppStyle.Theme.color("#e0b26d"); wrapMode:Text.WordWrap; Layout.fillWidth:true }
            RowLayout { Layout.alignment:Qt.AlignHCenter
                IconButton {id:connectButton;symbol:"connect";text:"Connect";onClicked:view.submitPassword(credentialPassword.text.length===0 && view.credentialMeta.available===true)}
                IconButton {symbol:"delete";text:"Forget saved password";visible:view.credentialMeta.available===true || view.credentialMeta.phase==="rejected";onClicked:{view.automaticSaved=false;view.credentialMeta=view.call("credential_forget",{id:view.credentialTarget,username:credentialUser.text.trim()})}}
                IconButton { symbol:"cancel"; text:"Cancel"; onClicked:credentials.close() }
            }
        }
    }
}
