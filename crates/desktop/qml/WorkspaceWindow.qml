import QtQuick
import QtQuick.Window
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Templates as T
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import QtQml
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

ApplicationWindow {
    component PlainLabel: UiLabel { textFormat: Text.PlainText }
    id: root
    required property var workspace
    required property var manager
    property string windowKey:"main"
    property bool isPrimary:false
    transientParent:null
    objectName: isPrimary ? "LinXTermMainWindow" : "LinXTermDetached-"+windowKey
    visible: false
    width: 1360; height: 850
    minimumWidth: 880; minimumHeight: 560
    // A program's own title for its window, when it gives one, after the tab's name.
    property var programTitles: ({})
    readonly property var rdpScales: [0, 100, 125, 150, 175, 200, 250, 300]
    readonly property var rdpLayouts: [{id:"",name:"As this computer"},{id:"00000409",name:"English (United States)"},{id:"00000809",name:"English (United Kingdom)"},{id:"00001009",name:"English (Canada)"},{id:"00000C09",name:"English (Australia)"},{id:"00000436",name:"Afrikaans"},{id:"00000407",name:"German"},{id:"0000040C",name:"French"},{id:"0000080C",name:"French (Belgium)"},{id:"0000100C",name:"French (Switzerland)"},{id:"00000807",name:"German (Switzerland)"},{id:"0000040A",name:"Spanish"},{id:"00000410",name:"Italian"},{id:"00000413",name:"Dutch"},{id:"00000813",name:"Dutch (Belgium)"},{id:"00000816",name:"Portuguese (Portugal)"},{id:"00000416",name:"Portuguese (Brazil)"},{id:"0000041D",name:"Swedish"},{id:"00000414",name:"Norwegian"},{id:"00000406",name:"Danish"},{id:"0000040B",name:"Finnish"},{id:"00000415",name:"Polish (Programmers)"},{id:"00000405",name:"Czech"},{id:"0000040E",name:"Hungarian"},{id:"00000419",name:"Russian"},{id:"00000422",name:"Ukrainian"},{id:"00000408",name:"Greek"},{id:"0000041F",name:"Turkish Q"},{id:"0000040D",name:"Hebrew"},{id:"00000401",name:"Arabic (101)"},{id:"00000411",name:"Japanese"},{id:"00000412",name:"Korean"},{id:"00000804",name:"Chinese (Simplified)"},{id:"00000404",name:"Chinese (Traditional)"}]
    readonly property var sessionSchemes: [{id: "", name: "As in Settings"}].concat(root.action("color_schemes", {}).value || [])
    // The highlighting sets Settings has, for a session to choose its own from; the starter sets
    // while Settings keeps LinXTerm's own.
    readonly property var highlightSets: (root.preferences.highlighting || root.action("highlight_defaults", {}).value || {sets: []}).sets
    // The sets a session being edited has on, by id, when it chooses its own.
    property var sessionHighlightChosen: []
    readonly property var sessionSources: root.action("folder_terminal_sources", {folder: sessionFolder.text}).value || ({})
    function chooseSessionHighlight(id, on) { sessionHighlightChosen = on ? sessionHighlightChosen.filter(x => x !== id).concat([id]) : sessionHighlightChosen.filter(x => x !== id) }
    readonly property string programTitle: activeTab ? (programTitles[activeTab] || "") : ""
    title: (activeTab ? activeName + (programTitle ? " (" + programTitle + ")" : "") + " - " : "") + "LinXTerm" + (workspaceInfo.shown ? " — " + workspaceInfo.name : "")
    // Which workspace this LinXTerm is: named in the title once there is more than one.
    property var workspaceInfo:({id:"default",name:"Default",colour:"#4f8fd6",shown:false})
    // The lock and workspace shortcuts, the same in every workspace.
    property var shortcuts:({lock:"Ctrl+Shift+L",next_workspace:"Ctrl+Alt+PgDown",previous_workspace:"Ctrl+Alt+PgUp"})
    onActiveChanged:if(active)refreshWorkspaces()
    // The next or previous workspace that can be switched to here, in the list's order: closed,
    // or hidden in this window. One in a window of its own stays there.
    function cycleWorkspace(step){refreshWorkspaces();const list=workspaceList.filter(w=>w.current || !w.open || w.hidden);if(list.length<2){manager.notice="No other workspace can be switched to here.";return null}const here=Math.max(0,list.findIndex(w=>w.current));return switchWorkspace(list[(here+step+list.length)%list.length].id,step>0?1:-1)}
    function workspaceLabel(w){return w.name+(w.current?"  (this one)":w.open && !w.hidden?"  (in its own window)":w.open?"  (open)":"")}
    // Switching in this window: a picture of this window goes to the workspace
    // switched to, which opens in its place and slides in over it; this one then hides, keeping its
    // tabs, until it is switched to again. One in a window of its own comes to the front instead.
    function switchWorkspace(id,direction){
        if(workspace.pendingSwitch){manager.notice="Switching to "+workspace.pendingSwitch.name+" is under way.";return null}
        const r=root.action("workspaces_switch_prepare",{id:id})
        if(!r.ok){manager.notice=r.error;return r}
        if(!r.value.nonce){manager.notice=r.value.message;return r}
        refreshWorkspaces()
        const order=workspaceList.map(w=>w.id),dir=direction||(order.indexOf(id)>order.indexOf(workspaceInfo.id)?1:-1)
        const target=workspaceList.find(w=>w.id===id)
        workspace.pendingSwitch={id:id,name:target?target.name:id,nonce:r.value.nonce,started:Date.now(),pid:0}
        const send=function(saved){
            const s=root.action("workspaces_switch",{id:id,nonce:r.value.nonce,direction:dir,x:root.x,y:root.y,width:root.width,height:root.height,
                    mode:root.fullscreen?"fullscreen":root.visibility===Window.Maximized?"maximized":"windowed",picture:!!saved})
            if(s.ok){workspace.pendingSwitch=Object.assign({},workspace.pendingSwitch,{pid:s.value.pid});manager.notice=s.value.message}
            else{workspace.pendingSwitch=null;manager.notice=s.error}
        }
        if(!topItem().grabToImage(function(result){send(result.saveToFile(r.value.picture))}))send(false)
        return r
    }
    function topItem(){let t=root.contentItem;while(t.parent)t=t.parent;return t}
    function fileUrl(path){return Qt.platform.os==="windows"?"file:///"+path.replace(/\\/g,"/"):"file://"+path}
    // The picture of the workspace left, sliding out while this one slides in; off in
    // Configuration, or when Windows is set to show no animations.
    property var slidePicture:null
    property string slideNonce:""
    property string switchedInFrom:""
    property real slideProgress:0
    property int slideDirection:1
    Component { id:slidePictureComponent; Image { asynchronous:false; cache:false; smooth:true; fillMode:Image.Stretch; z:1000000 } }
    NumberAnimation { id:slideAnimation; target:root; property:"slideProgress"; from:1; to:0; duration:220; easing.type:Easing.OutCubic; onFinished:root.finishSlide() }
    Timer { id:slideStart; interval:40; onTriggered:if(root.slidePicture)slideAnimation.start();else root.finishSlide() }
    function prepareSlide(sw){
        slideNonce=sw.nonce;switchedInFrom=sw.from;slideDirection=sw.direction
        if(!sw.picture || root.preferences.slide_workspaces===false || !workspace.systemAnimations)return
        const top=topItem()
        slidePicture=slidePictureComponent.createObject(top,{source:fileUrl(sw.picture)})
        if(!slidePicture)return
        slidePicture.x=Qt.binding(()=>-root.width*root.slideDirection);slidePicture.width=Qt.binding(()=>root.width);slidePicture.height=Qt.binding(()=>root.height)
        slideProgress=1;top.x=Qt.binding(()=>root.width*root.slideDirection*root.slideProgress)
    }
    function startSlide(sw){
        // Shown now: the workspace left can hide.
        root.action("workspaces_answer",{from:sw.from,nonce:sw.nonce})
        root.raise();root.requestActivate()
        slideStart.restart()
    }
    function finishSlide(){
        const top=topItem();top.x=0;slideProgress=0
        if(slidePicture){slidePicture.destroy();slidePicture=null}
        if(slideNonce)root.action("workspaces_picture_done",{nonce:slideNonce})
        slideNonce=""
    }
    function switchedIn(sw){prepareSlide(sw);windowPlacement.adopt(sw,true);startSlide(sw)}
    // Switched back to while locked: the workspace left can hide, and only the sign-in shows.
    function switchedInLocked(sw){
        switchedInFrom=sw.from;windowPlacement.adopt(sw,false)
        root.action("workspaces_answer",{from:sw.from,nonce:sw.nonce});root.action("workspaces_picture_done",{nonce:sw.nonce})
    }
    function refreshWorkspaces(){const r=root.action("workspaces_list",{});if(r.ok){if(r.value.shortcuts)shortcuts=r.value.shortcuts;const c=r.value.current;workspaceInfo={id:c.id,name:c.name,colour:c.colour,shown:r.value.workspaces.length>1};workspaceList=r.value.workspaces}return r}
    property var workspaceList:[]
    color: AppStyle.Theme.color("#202020")
    font.family:AppStyle.Typography.family
    font.pixelSize:AppStyle.Typography.size
    font.weight:AppStyle.Typography.weight
    font.italic:AppStyle.Typography.italic
    font.hintingPreference:AppStyle.Typography.hinting
    DropArea {id:tabDropArea;anchors.fill:parent;z:9999
        onEntered:function(event){event.accepted=event.formats.includes("application/x-linxterm-tab")}
        onPositionChanged:function(event){const target=root.tabDropTarget(event.x,event.y);root.tabInsertAt=target?target.x:-1}
        onExited:root.tabInsertAt=-1
        onDropped:function(event){root.tabInsertAt=-1;root.workspace.acceptDrop(event,root.windowKey,root.tabDropTarget(event.x,event.y))}
        Rectangle {anchors.fill:parent;color:"transparent";border.color:AppStyle.Theme.color("#91b8c9");border.width:3;visible:parent.containsDrag}
    }
    ApprovalRules {id:approvalRules;manager:root.sessionManager}
    HighlightDialog {id:highlightDialog;objectName:"HighlightDialog";host:root}
    readonly property var highlighter:highlightDialog
    function showApprovalRules(){agentAccess.close();approvalRules.open()}
    AgentSetup {id:agentSetup;manager:root.sessionManager;onCopyRequested:function(text){root.copyText(text)}}
    function showAgentSetup(){agentAccess.close();agentSetup.open()}
    // The agent guide, from Agent access.
    function showAgentGuide(){agentAccess.close();return agentGuide.show()}
    // Risk meter presets and the person's own reviewer.
    function showRiskSettings(){agentAccess.close();return riskSettings.show()}
    RiskSettingsDialog {id:riskSettings;manager:root.sessionManager;onClosed:if(riskDialog.visible)riskDialog.show(riskDialog.tab,riskDialog.tabName)}
    AgentGuideDialog {id:agentGuide;manager:root.sessionManager}
    // Started with --agent-setup, as the installer's last step and the menu's action do.
    Timer {interval:400;running:root.isPrimary && Qt.application.arguments.includes("--agent-setup");onTriggered:root.showAgentSetup()}
    // A desktop shortcut for one session: clicking it is the request to connect.
    Timer {interval:300;running:root.isPrimary && Qt.application.arguments.some(a=>a.startsWith("--open-session="));onTriggered:{const id=root.action("startup_session",{}).value;if(id)root.connectSession(id)}}
    // Polling reports run in the window that owns the agents and approvals, a step a second.
    property var reportsState:({polling:0,running:0,scheduled:0,waiting_for_master:false,paused:false,unseen_alerts:0,raised:[]})
    // The X server: those this computer has, and the one running, if any.
    property var xServer:({found:[],running:null})
    property string xServerProblem:""
    function refreshXServer(){const r=root.action("x11_status",{});if(r.ok)xServer=r.value;return r}
    function startXServer(kind){const r=root.action("x11_start",{kind:kind||""});xServerProblem=r.ok?"":r.error;if(r.ok)xServer=r.value;else{refreshXServer();xServerDialog.open()}return r}
    function stopXServer(){const r=root.action("x11_stop",{});if(r.ok)xServer=r.value;return r}
    Timer {
        interval:1000;repeat:true;running:root.isPrimary
        onTriggered:{
            const r=JSON.parse(manager.action("reports_tick","{}"))
            if(!r.ok)return
            root.reportsState=r.value
            // A new alert reaches a person working elsewhere: the taskbar, and a desktop notification.
            if(r.value.raised.length && !root.inFront){root.alert(0);manager.action("reports_notify",JSON.stringify({alerts:r.value.raised}))}
        }
    }
    ReportsDialog {id:reportsDialog;host:root}
    ApprovalPrompt {id:approvalPrompt;visible:root.isPrimary;enabled:root.isPrimary;manager:root.sessionManager;onAttention:root.alert(0)}
    AgentAccess {id:agentAccess;manager:root.sessionManager;onRulesRequested:root.showApprovalRules();onSetupRequested:root.showAgentSetup();onGuideRequested:root.showAgentGuide();onRiskRequested:root.showRiskSettings();activeId:root.activeTab;activeName:root.activeName;onCopyRequested:function(text){root.copyText(text)}}
    property var sessions: JSON.parse(manager.sessions_json)
    property var featureList: JSON.parse(manager.features_json)
    property var terminals: workspace.tabsFor(windowKey)
    // Fun mode: its settings and catalogue, the notice, the Konami code and an effect
    // now and then. Hammer and the effects using a picture cover this window.
    property var funData:({settings:{enabled:false,disabled:[]},effects:[],jokes:[],calm:[]})
    property var funKeys:[]
    property double funLastKey:0
    property double funLast:Date.now()
    readonly property var konamiCode:[Qt.Key_Up,Qt.Key_Up,Qt.Key_Down,Qt.Key_Down,Qt.Key_Left,Qt.Key_Right,Qt.Key_Left,Qt.Key_Right,Qt.Key_B,Qt.Key_A]
    function funLoad(){const r=root.action("fun_get");if(r.ok)funData=r.value;return funData}
    function funSet(change){const r=root.action("fun_set",{change:change});funLoad();if(!funData.settings.enabled)funOverlay.stop();return r}
    // Read local time again on menu open and on every start, even after sleep.
    function funDate(){return new Date()}
    function funAvailable(effect,date){
        const d=effect.holiday
        return !d || (date.getMonth()+1===d[0] && date.getDate()===d[1])
    }
    function funPick(date){
        const allowed=funData.effects.filter(e=>funAvailable(e,date) && !(funData.settings.disabled || []).includes(e.id))
        return allowed.length ? allowed[Math.floor(Math.random()*allowed.length)].id : ""
    }
    // `chosen`: a person asked for it from the menu, so it shows even while a screen reader runs.
    function funStart(id,chosen,jokeWord){
        funLoad()
        if(!funData.settings.enabled)return {ok:false,error:"Fun mode is off."}
        if(approvalPrompt.waiting>0)return {ok:false,error:"An agent's request is waiting for an answer, so Fun mode waits too."}
        if(!chosen && funData.screen_reader && !funData.settings.with_screen_reader)return {ok:false,error:"A screen reader is running."}
        const date=funDate(),pick=id==="random"?funPick(date):id
        if(!pick || (funData.settings.disabled || []).includes(pick) || !funData.effects.some(e=>e.id===pick && funAvailable(e,date)))
            return {ok:false,error:"That effect is unavailable today."}
        if(!funOverlay.start(pick,funData,funData.reduced_motion===true,jokeWord,date.getFullYear()))
            return {ok:false,error:"LinXTerm could not take a picture of this window."}
        funLast=Date.now()
        return {ok:true,effect:pick}
    }
    // Every key a terminal sees passes here too, unchanged, for the Konami code.
    function funKey(key){
        funLastKey=Date.now()
        if(!funData.settings.enabled || funData.settings.konami===false)return false
        const keys=funKeys.concat([key]).slice(-konamiCode.length);funKeys=keys
        if(keys.length===konamiCode.length && keys.every((k,i)=>k===konamiCode[i])){funKeys=[];return funStart("random",false).ok}
        return false
    }
    function funTurnOn(){funLoad();if(funData.settings.notice_seen){funSet({enabled:true});return true}funNotice.open();return false}
    Timer {interval:0;running:true;onTriggered:root.funLoad()}
    // Effects that come by themselves: as many as asked for in each period, one at a
    // random moment in each equal part of it. One due while the person types, while the window is not
    // in front, or while an agent's request waits, waits a minute or two.
    property double funPeriodStart:0
    property int funSlot:0
    property double funNextAt:0
    readonly property string funRhythm:funData.settings.now_and_then===true ? (funData.settings.per_period || 1)+"/"+(funData.settings.period_hours || 1) : ""
    onFunRhythmChanged:funReschedule()
    function funMoment(slot){const r=root.action("fun_next",{start:funPeriodStart,slot:slot,random:Math.random()});return r.ok?r.value:Date.now()+3600000}
    function funReschedule(){funPeriodStart=Date.now();funSlot=0;funNextAt=funRhythm.length?funMoment(0):0}
    function funDue(now){
        if(!funNextAt || now<funNextAt)return false
        if(now-funLastKey<60000 || !root.inFront || funOverlay.running || approvalPrompt.waiting>0){funNextAt=now+60000+Math.random()*60000;return false}
        const started=funStart("random",false).ok
        const periodMs=(funData.settings.period_hours || 1)*3600000
        funSlot++
        if(funSlot>=(funData.settings.per_period || 1)){funPeriodStart+=periodMs;funSlot=0}
        // After a long sleep, a new period starts now rather than catching up.
        if(funPeriodStart+periodMs<=now){funPeriodStart=now;funSlot=0}
        funNextAt=Math.max(funMoment(funSlot),now+60000)
        return started
    }
    Timer {interval:15000;repeat:true;running:root.funNextAt>0 && root.funData.settings.enabled===true;onTriggered:root.funDue(Date.now())}
    Connections {target:approvalPrompt;function onWaitingChanged(){if(approvalPrompt.waiting>0)funOverlay.stop()}}
    onVisibleChanged: if (!visible && funOverlay.hasPicture) funOverlay.stop()
    FunNotice {id:funNotice;controller:root}
    FunSettings {id:funSettings;controller:root}
    // The hot rails follow the actual menu, toolbar, tabs, sidebar and status bar.
    function meltRails(){
        const rows=[0,root.height]
        for(const item of [applicationMenu,mainToolbar,tabSurface,statusStrip]){
            if(item.visible)rows.push(item.mapToItem(null,0,item===tabSurface || item===statusStrip ? 0 : item.height).y)
        }
        return {rows:rows,columns:[0,tabSurface.mapToItem(null,0,0).x,root.width]}
    }
    function bugBars(){
        return {toolbar:mainToolbar.visible ? mainToolbar.mapToItem(null,0,mainToolbar.height).y : 0,
                status:statusStrip.visible ? statusStrip.mapToItem(null,0,0).y : root.height}
    }
    // Only built-in captions are translated. Never send session names, text
    // entered in a field, or terminal output to the string converter.
    function leetLayout(){
        const boxes=[], words=[]
        function add(item,caption,width,x){
            if(!item || !item.visible || !caption || item.width<=0 || item.height<=0)return
            const p=item.mapToItem(null,x || 0,0)
            boxes.push(p.x,p.y,width || item.width,item.height)
            words.push(caption)
        }
        if(applicationMenu.visible){
            for(let i=0;i<applicationMenu.count;i++){
                const entry=applicationMenu.itemAt(i)
                if(entry)add(entry.contentItem,entry.text)
            }
        }
        if(mainToolbar.visible){
            // An index, not for...of: Qt 6.4 cannot iterate a children list.
            for(let i=0;i<toolbarRow.children.length;i++){
                const tool=toolbarRow.children[i]
                if(tool.toolbarLabel)add(tool.toolbarLabel,tool.text)
            }
        }
        for(const label of [userHeading,homeBrand,homeRecent,homeHint])
            add(label,label.text,label.implicitWidth)
        for(const button of [sideNewSession,sideNewFolder,homeLocal,homeRemote])
            add(button,button.text,button.width-6,3)
        for(const field of [quickConnect,search,homeSearch]){
            if(field.visible && !field.length)
                add(field,field.placeholderText,Math.min(field.width-12,field.placeholderText.length*field.font.pixelSize*.58),6)
        }
        const icons=toolbarIconBoxes()
        if(brandMark.visible){
            const p=brandMark.mapToItem(null,0,0)
            icons.push(p.x,p.y,brandMark.width,brandMark.height)
        }
        const result=root.action("fun_leet",{text:words.join("\n")})
        return {boxes:boxes,words:result.ok?result.value.split("\n"):[],icons:icons}
    }
    function toolbarIconBoxes(){
        const boxes=[]
        if(mainToolbar.visible){
            for(let i=0;i<toolbarRow.children.length;i++){
                const icon=toolbarRow.children[i].toolbarIcon
                if(!icon || !icon.visible)continue
                const p=icon.mapToItem(null,0,0)
                boxes.push(p.x,p.y,icon.width,icon.height)
            }
        }
        return boxes
    }
    function aquariumLayout(){
        return {status:statusStrip.visible ? statusStrip.mapToItem(null,0,0).y : root.height,icons:toolbarIconBoxes()}
    }
    function dnsLayout(){
        // Normalized window coordinates only. No session or network data.
        const area=tabSurface.mapToItem(null,0,0)
        const top=mainToolbar.visible ? mainToolbar.mapToItem(null,0,mainToolbar.height/2).y : area.y
        return {top:top/root.height,side:area.x/root.width,tabs:area.y/root.height,
                bottom:statusStrip.visible ? statusStrip.mapToItem(null,0,0).y/root.height : 1}
    }
    function fubarLayout(){
        const layout=dnsLayout()
        layout.menu=applicationMenu.visible ? applicationMenu.mapToItem(null,0,applicationMenu.height).y/root.height : 0
        layout.tools=mainToolbar.visible ? mainToolbar.mapToItem(null,0,mainToolbar.height).y/root.height : layout.menu
        return layout
    }
    function shippingLayout(joke){
        return {title:joke.word,punchline:joke.text,icons:toolbarIconBoxes(),
                top:mainToolbar.visible ? mainToolbar.mapToItem(null,0,0).y : 0,
                height:mainToolbar.visible ? mainToolbar.height : 0}
    }
    // Windows draws these two clients above the QML scene. Keep the effects in
    // our own window above them, without reading other windows or the desktop.
    readonly property bool nativeFun: Qt.platform.os==="windows" && funOverlay.wholeWindow
        && (embeddedRdp || (browserTab && !!browserPane.activeTab && !!browserPane.activeTab.chrome))
    Window {
        id: effectWindow
        transientParent: root
        flags: Qt.Tool | Qt.FramelessWindowHint | Qt.NoDropShadowWindowHint
        color: "transparent"
        x: root.x; y: root.y; width: root.width; height: root.height
        visible: root.nativeFun && root.visible && root.visibility!==Window.Minimized
        // Alt+F4 during an animation ends that, not LinXTerm. At any other time this window lets itself be closed: Qt asks
        // each one before LinXTerm ends, hidden ones too, and one refusal kept it running unseen.
        onClosing: function(event) { event.accepted=!(funOverlay.running && root.visible); funOverlay.stop() }
    }
    FunOverlay {
        id: funOverlay
        controller: root
        // Through this item, not the window: Qt 6.4 reaches no Overlay from a window.
        parent: !wholeWindow ? tabSurface : root.nativeFun ? effectWindow.contentItem : Controls.Overlay.overlay
        anchors.fill: parent
        onParentChanged: if (running) forceActiveFocus()
    }
    readonly property var frame: focusedPane.frame
    // Which tab each pane shows. activeTab stays the one truth about the current terminal: see placeActiveTab.
    readonly property var paneLayouts: ({single:1,side:2,stacked:2,grid:4})
    property string paneLayout: "single"
    readonly property int paneCount: paneLayouts[paneLayout]
    property var paneTabs: [""]
    property int focusedSlot: 0
    property real splitX: .5
    property real splitY: .5
    property var tabFontSizes: ({})
    readonly property var panes: [pane0,pane1,pane2,pane3]
    readonly property var focusedPane: panes[focusedSlot]
    readonly property var terminalText: focusedPane.textItem
    function isPaneTab(id){const tab=terminals.find(t=>t.id===id);return !!tab && !["rdp-embedded","vnc"].includes(tab.protocol)}
    // Activity in tabs out of view: new output, the bell, and a watch for silence. A tab is seen
    // while it shows, as the current tab or in one of the panes, in a window that is not minimized;
    // when the window is not in front, the bell and a watched silence ask for attention as well.
    property var activity:({})
    property var seenActivity:({})
    property var heardBells:({})
    // For each watched tab: how long a silence to wait for, in seconds, and the output count it
    // waits to see grow first, so that a tab that was quiet already is not marked at once.
    property var silenceWatch:({})
    property var silenceFired:({})
    function tabInView(id){
        if(!root.visible || root.visibility===Window.Minimized)return false
        return id===activeTab || (terminalArea.visible && paneTabs.slice(0,paneCount).includes(id))
    }
    // "bell", "output" or "" for a tab, and whether its watch saw it go quiet.
    function activityMark(id){
        const now=activity[id],seen=seenActivity[id]
        if(!now || !seen)return ""
        return now.bells>seen.bells?"bell":now.outputs>seen.outputs?"output":""
    }
    function wentQuiet(id){return !!silenceFired[id]}
    function activityText(id){
        const mark=activityMark(id),quiet=wentQuiet(id)
        return quiet?"Went quiet after output":mark==="bell"?"The bell rang":mark==="output"?"New output":""
    }
    function watchSilence(id,seconds){
        const watch=Object.assign({},silenceWatch),fired=Object.assign({},silenceFired)
        delete fired[id]
        if(seconds>0)watch[id]={seconds:seconds,from:(activity[id] || {}).outputs || 0};else delete watch[id]
        silenceWatch=watch;silenceFired=fired
    }
    function sessionActivity(sessionId){return terminals.some(t=>t.session_id===sessionId && (activityMark(t.id).length || wentQuiet(t.id)))}
    function readActivity(){
        const result=root.action("terminal_activity",{})
        if(!result.ok)return
        const all=result.value || {},seen=Object.assign({},seenActivity),bells=Object.assign({},heardBells)
        const watch=Object.assign({},silenceWatch),fired=Object.assign({},silenceFired)
        let alert=false
        for(const tab of terminals){
            const id=tab.id,now=all[id]
            if(!now)continue
            const shown=tabInView(id)
            if(!seen[id] || shown){seen[id]={outputs:now.outputs,bells:now.bells};delete fired[id]}
            if(bells[id]!==undefined && now.bells>bells[id])alert=true
            bells[id]=now.bells
            const w=watch[id]
            if(w && now.outputs>w.from && now.quiet_ms!==null && now.quiet_ms>=w.seconds*1000){
                watch[id]={seconds:w.seconds,from:now.outputs}
                if(!shown)fired[id]=true
                if(!root.inFront)alert=true
            }
        }
        for(const id of Object.keys(watch))if(!all[id])delete watch[id]
        seenActivity=seen;heardBells=bells;silenceWatch=watch;silenceFired=fired;activity=all
        // The taskbar asks for attention, as the system shows it, when this window is not in front.
        if(alert && !root.inFront)root.alert(0)
    }
    /// Whether the person is in this window, also when it is a Chrome in one of its tabs that has the keyboard.
    readonly property bool inFront:active || browserPane.chromeKeys
    Timer {interval:500;repeat:true;running:root.visible && root.terminals.length>0;onTriggered:root.readActivity()}
    function undisplayedTabs(slots){return terminals.filter(t=>!["rdp-embedded","vnc"].includes(t.protocol) && !slots.includes(t.id)).map(t=>t.id)}
    // A new or chosen tab takes an empty pane if there is one, otherwise it replaces the focused pane's tab.
    // Replaced tabs stay open. RDP tabs and Home fill the window, and the panes return afterwards.
    function placeActiveTab() {
        if(!isPaneTab(activeTab))return
        let slot=paneTabs.indexOf(activeTab)
        if(slot<0) {
            const empty=paneTabs.indexOf("");slot=empty>=0?empty:focusedSlot
            const slots=paneTabs.slice();slots[slot]=activeTab;paneTabs=slots
        }
        focusedSlot=slot
    }
    function setPaneLayout(name) {
        if(paneLayouts[name]===undefined)return
        const count=paneLayouts[name],slots=new Array(count).fill("")
        for(let i=0;i<count && i<paneTabs.length;i++)slots[i]=paneTabs[i]
        const keep=isPaneTab(activeTab)?activeTab:paneTabs[focusedSlot]
        if(keep && !slots.includes(keep))slots[Math.min(focusedSlot,count-1)]=keep
        if(count>1) {
            const waiting=undisplayedTabs(slots)
            for(let i=0;i<count && waiting.length;i++)if(!slots[i])slots[i]=waiting.shift()
        }
        const slot=slots.indexOf(keep)
        focusedSlot=slot>=0?slot:0;paneTabs=slots;paneLayout=name
        if(terminalArea.visible)terminalText.forceActiveFocus()
    }
    function focusAdjacentPane(step) {
        const filled=paneTabs.filter(id=>id.length)
        const at=filled.indexOf(activeTab)
        if(filled.length>1 && at>=0)activateTab(filled[(at+step+filled.length)%filled.length])
    }
    function dropClosedPaneTabs() {
        const slots=paneTabs.map(id=>isPaneTab(id)?id:"")
        if(paneCount>1) {
            const waiting=undisplayedTabs(slots).reverse()
            for(let i=0;i<slots.length && waiting.length;i++)if(!slots[i])slots[i]=waiting.shift()
        }
        if(slots.join()!==paneTabs.join())paneTabs=slots
    }
    function nextActiveTab() {
        return paneTabs[focusedSlot] || paneTabs.find(id=>id.length) || (terminals.length?terminals[terminals.length-1].id:"")
    }
    function showTerminalMenu(){terminalMenu.popup()}
    function layoutState() {
        const tabs=[],index={}
        terminals.forEach(t=>{if(t.reopenable){index[t.id]=tabs.length;tabs.push({session_id:t.session_id,title:t.name})}})
        const at=id=>index[id]===undefined?-1:index[id]
        const groups=tabGroups.map(g=>({name:g.name,members:g.members.map(at).filter(i=>i>=0),shown:at(g.shown)})).filter(g=>g.members.length>=2).map(g=>Object.assign(g,{shown:g.members.indexOf(g.shown)>=0?g.shown:g.members[0]}))
        return {layout:paneLayout,split_x:splitX,split_y:splitY,geometry:isPrimary?null:{x:x,y:y,width:width,height:height},tabs:tabs,panes:paneTabs.map(at),focused:focusedSlot,active:at(activeTab),groups:groups}
    }
    function applyPaneSettings(state){splitX=state.split_x;splitY=state.split_y;focusedSlot=0;paneTabs=new Array(paneLayouts[state.layout]).fill("");paneLayout=state.layout}
    function restoreLayoutState(state,ids) {
        applyPaneSettings(state)
        paneTabs=state.panes.map(index=>index>=0?ids[index]:"")
        focusedSlot=state.focused
        // The window's tab groups, of the tabs that opened again.
        for(const saved of (state.groups || [])){
            const made=groupTabs(saved.members.map(i=>ids[i]).filter(id=>!!id),saved.name)
            if(made && ids[saved.shown] && made.members.indexOf(ids[saved.shown])>=0)tabGroups=tabGroups.map(g=>g.id===made.id?Object.assign({},g,{shown:ids[saved.shown]}):g)
        }
        activateTab((state.active>=0 && ids[state.active]) || nextActiveTab())
        if(!isPrimary)reveal()
    }
    // Dropping a tab on the tab row places it at the nearest gap, anywhere else in the window keeps its place.
    property int tabInsertAt: -1
    function tabDropTarget(x,y) {
        const point=tabDropArea.mapToItem(tabsRow,x,y)
        if(!tabRepeater.count || point.y<0 || point.y>tabsRow.height)return null
        for(let i=0;i<tabRepeater.count;i++) {
            const item=tabRepeater.itemAt(i)
            if(point.x<item.x+item.width/2)return {id:item.sessionId,after:false,x:item.x-1}
        }
        const last=tabRepeater.itemAt(tabRepeater.count-1)
        return {id:last.sessionId,after:true,x:last.x+last.width+1}
    }
    readonly property int activeTabIndex: terminals.findIndex(t=>t.id===activeTab)
    onActiveTabChanged: { placeActiveTab(); followGroup(); transfersSource=null; refreshRisk() }
    property var workspaceData: JSON.parse(manager.workspace_json)
    readonly property var preferences: workspaceData.preferences
    property bool ready: false
    property string initialUiRendering:""
    readonly property bool uiFontRestartPending:initialUiRendering.length>0 && preferences.ui_text_rendering!==initialUiRendering
    property string appliedPreferences: ""
    property string sidebarPage: "sessions"
    property string selectedMacro: ""
    property string selectedFolder:""
    property string folderBefore:""
    property string folderIcon:"folder"
    property string folderColor:AppStyle.Theme.color("#D4AF57")
    function folderNames(){sessions;workspaceData;return JSON.parse(manager.session_folders())}
    property string folderParent:""
    readonly property string folderSeparator:" / "
    function folderLeaf(path){const at=path.lastIndexOf(folderSeparator);return at<0?path:path.substring(at+folderSeparator.length)}
    function folderParentOf(path){const at=path.lastIndexOf(folderSeparator);return at<0?"":path.substring(0,at)}
    function folderPath(parent,name){return parent.length?parent+folderSeparator+name:name}
    function folderStyle(name){return (workspaceData.folders || []).find(f=>f.name===name) || {name:name,icon:"folder",color:AppStyle.Theme.color("#D4AF57")}}
    function editFolder(name,parent){const f=folderStyle(name);folderBefore=name;folderParent=name.length?folderParentOf(name):(parent||"");folderName.text=folderLeaf(name);folderIcon=f.icon;folderColor=f.color;folderError.text="";folderDialog.open();folderName.forceActiveFocus();folderName.selectAll()}

    property var sshPrompt:({})
    property string sshPromptTarget:""
    property string sshHandled:""
    property bool sshAnswered:false
    property string credentialStatus:""
    function sshCall(command,payload,secret){return JSON.parse(manager.ssh_action(command,JSON.stringify(payload || {}),secret || ""))}
    function answerSsh(value){const result=sshCall("respond",{id:sshPromptTarget,request_id:sshPrompt.id,remember:rememberPassword.checked},value);sshResponse.clear();if(result.ok){sshAnswered=true;sshSignIn.close()}}
    property int findOffset: 0
    property bool findVisible: false
    property string actionError: ""
    property string selectedId: ""
    property string editingId: ""
    property string activeTab: ""
    property string activeName: ""
    readonly property var sessionManager: manager
    readonly property var rdpSurface:rdpView
    readonly property bool fullscreen:visibility===Window.FullScreen
    readonly property var retry:workspace.reconnects[activeTab] || ({})
    function toggleFullscreen(){windowPlacement.toggle()}
    function minimizeWindow(){windowPlacement.minimize()}
    // An RDP tab on every screen of this computer; see RdpView.
    readonly property bool rdpCanAllScreens:embeddedRdp && rdpView.canAllScreens && (rdpView.state==="logged_on" || rdpView.framebuffer && rdpView.state==="connected")
    readonly property bool rdpOnAllScreens:embeddedRdp && rdpView.allScreens
    function rdpAllScreens(on){return rdpView.setAllScreens(on)}
    function reveal(){windowPlacement.reveal()}
    function setBarPinned(value){root.action("preferences",Object.assign({},root.preferences,{fullscreen_bar_pinned:value}))}
    function reconnectCall(command){return JSON.parse(manager.reconnect_action(command,JSON.stringify({id:activeTab})))}
    FullscreenChrome {id:fullscreenChrome;anchors.fill:parent;z:10000;controller:root}
    WindowPlacement {id:windowPlacement;controller:root}
    function clipboardText(){pasteBuffer.clear();pasteBuffer.paste();const value=pasteBuffer.text;pasteBuffer.clear();return value}
    // What is typed in Quick connect filters the saved sessions too, as the sidebar's own filter does,
    // with the sessions showing. Emptying it clears the filter it set, not one typed in the sidebar.
    property string quickFiltered:""
    function quickFilter(text){
        const words=text.trim()
        if(words.length){if(search.text===quickFiltered || !search.text.length)search.text=words;quickFiltered=words;if(!root.sidebarVisible || root.sidebarPage!=="sessions")root.showPane("sessions")}
        else{if(search.text===quickFiltered)search.text="";quickFiltered=""}
    }
    readonly property bool embeddedRdp: (terminals.find(t=>t.id === activeTab) || {}).protocol === "rdp-embedded"
    function overlayOpen() {return JSON.parse(manager.window_info(root.objectName)).blocking_popup===true}
    function overlayPlaces() {
        const places=JSON.parse(manager.window_info(root.objectName)).popup_rects || []
        // The tooltip ToolTip.text shows is shared and belongs to the QML engine, not to this window, so
        // the window's own list leaves it out; a desktop window over it would cut it off.
        const tip=ToolTip.toolTip,item=tip && tip.visible && tip.contentItem ? tip.contentItem.parent : null
        if(item && item.Window.window===root) {
            const at=item.mapToItem(null,0,0),place={x:at.x,y:at.y,width:item.width,height:item.height}
            if(!places.some(p=>Math.abs(p.x-place.x)<1 && Math.abs(p.y-place.y)<1 && Math.abs(p.width-place.width)<1))places.push(place)
        }
        return places
    }
    // What is open over a desktop or Chrome window, which lies on top of LinXTerm on Windows, needs holes in it. They are cut
    // as the picture that shows it there comes on the screen: earlier or later, a dialog that is moved drags a gap along
    //. So each picture on its way keeps what was open in it. Windows shows one a refresh of the
    // screen after it was handed over, so the next one tells, or a moment when nothing more is drawn.
    property var overlayFrames:[]
    property string overlayCut:"[]"
    readonly property bool overlayFollowed:Qt.platform.os==="windows" && (browserTab || embeddedRdp)
    onOverlayFollowedChanged:{overlayFrames=[];overlayCut="[]"}
    // Asked by those windows each tenth of a second too, which are not to run ahead of a picture on its way.
    function overlayShown() {return overlayFrames.length?JSON.parse(overlayCut):overlayPlaces()}
    function overlayArrived() {
        let now=null;while(overlayFrames.length && overlayFrames[0].handed)now=overlayFrames.shift()
        if(!now || now.places===overlayCut)return
        overlayCut=now.places;const places=JSON.parse(now.places)
        if(browserTab)browserPane.chromePlace(places);if(embeddedRdp)rdpView.sync(places)
    }
    Timer {id:overlayLast;interval:17;onTriggered:root.overlayArrived()}
    Connections {
        target:root;enabled:root.overlayFollowed
        function onAfterAnimating(){
            const frames=root.overlayFrames,places=JSON.stringify(root.overlayPlaces())
            if(places!==(frames.length?frames[frames.length-1].places:root.overlayCut))frames.push({places:places,drawn:false,handed:false})
        }
        function onBeforeSynchronizing(){root.overlayFrames.forEach(f=>f.drawn=true)}
        function onFrameSwapped(){
            root.overlayArrived()
            root.overlayFrames.forEach(f=>{if(f.drawn)f.handed=true})
            if(root.overlayFrames.length)overlayLast.restart()
        }
    }
    readonly property real fullscreenEdge:Qt.platform.os==="windows" && fullscreen && embeddedRdp && !fullscreenChrome.pinned ? 1/Screen.devicePixelRatio : 0
    property bool sidebarVisible: true
    // Auto-hide: the left panel keeps to its icon strip and slides out over the tabs while it is used,
    // hiding again when the pointer leaves it. Pinned, it stays open beside the tabs.
    property bool sidebarAutohide: false
    readonly property bool sidebarDocked: sidebarVisible && !sidebarAutohide
    readonly property bool sidebarFlyout: sidebarVisible && sidebarAutohide
    function setSidebarAutohide(on) {
        if (on === sidebarAutohide) return
        sidebarAutohide = on; sidebarVisible = !on
        if (ready) layoutSave.restart()
    }
    // Hides the slid-out panel once it is left, unless a menu or dialog is open or something in it is
    // being typed into.
    function closeFlyoutIfIdle() {
        if (!sidebarFlyout || sidebarHover.hovered || overlayOpen()) return false
        let item = root.activeFocusItem; const typing = !!item && item.cursorPosition !== undefined
        while (item) { if (item === sidebar && typing) return false; item = item.parent }
        sidebarVisible = false
        return true
    }
    property real sidebarWidth: 240
    // The docked panel's least width: the file browser's toolbar beside the icon rail, or 190.
    readonly property real sidebarLeast: Math.max(190, sftpPanel.toolbarWidth + 35 + 12)
    property bool filePane: false
    readonly property int terminalFontSize: fontSizeFor(activeTab)
    function fontSizeFor(id) {
        const tab=terminals.find(t=>t.id===id)
        return tabFontSizes[id] || (tab && tab.font_size) || preferences.font_size
    }
    function setTabFontSize(size) {
        if(!activeTab.length) return
        const sizes=Object.assign({},tabFontSizes)
        sizes[activeTab]=size
        tabFontSizes=sizes
    }
    property bool exitConfirmed: false
    property string formError: ""
    property var collapsedFolders: (root.action("tree_state_load",{}).value || {collapsed:[]}).collapsed
    readonly property color ink: AppStyle.Theme.windowText
    readonly property color muted: AppStyle.Theme.muted
    readonly property real cellWidth: fontMetrics.advanceWidth("M")
    readonly property real cellHeight: Math.ceil(fontMetrics.height)
    Component.onCompleted: { quickConnect.ToolTip.toolTip.contentItem.wrapMode=Text.WrapAtWordBoundaryOrAnywhere;AppStyle.Typography.catalog=action("ui_fonts").value;initialUiRendering=preferences.ui_text_rendering;ready = true; applyPreferences();windowPlacement.initialize();refreshWorkspaces() }
    onPreferencesChanged: if (ready) applyPreferences()
    function applySidebarSize() {
        const open=sidebarDocked, chosenWidth=sidebarWidth
        // Dragging replaces SplitView's preferred-width binding. Reapply after
        // the min/max bindings, retaining the chosen width across collapse.
        Qt.callLater(function(){if(root && root.sidebarDocked===open && root.sidebarWidth===chosenWidth)sidebar.SplitView.preferredWidth=open ? chosenWidth : 35})
    }
    onSidebarVisibleChanged: if (ready) {applySidebarSize();if (!sidebarAutohide) layoutSave.restart()}
    onSidebarAutohideChanged: if (ready) applySidebarSize()
    onSidebarWidthChanged: if (ready) {applySidebarSize();layoutSave.restart()}
    // The tabs' order as last seen, to find the neighbours of one that closes.
    property var tabOrderKnown:[]
    // The tab beside one that went: the next in the strip, or the one before when it was the last; a
    // group by the tab it shows. Empty when there is none.
    function neighbourOf(order,gone){
        const at=order.indexOf(gone);if(at<0)return ""
        const open=terminals.map(t=>t.id)
        const near=order.slice(at+1).concat(order.slice(0,at).reverse()).filter(id=>open.indexOf(id)>=0)
        for(let i=0;i<near.length;i++){const g=groupOf(near[i]),target=g?g.shown:near[i];if(open.indexOf(target)>=0)return target}
        return ""
    }
    // The tab in front went, however it closed: another pane's tab, or else the one beside it, comes forward.
    onTerminalsChanged: {pruneGroups();dropClosedPaneTabs();const before=tabOrderKnown;tabOrderKnown=terminals.map(t=>t.id);const tab=terminals.find(t=>t.id===activeTab);if(tab)activeName=tab.name;else if(activeTab.length){const gone=activeTab;activeTab="";activeName="";if(terminals.length)Qt.callLater(function(){if(root.activeTab==="" && root.terminals.length){const pane=root.paneTabs[root.focusedSlot] || root.paneTabs.find(id=>id.length);root.activateTab(pane || root.neighbourOf(before,gone) || root.nextActiveTab())}})}}
    onFrameChanged: if (frame.ended && manager.recording_target === activeTab) stopRecording()
    function findChildByName(item, name) { if (!item) return null; if (item.objectName === name) return item; const parts = item.children || []; for (let i = 0; i < parts.length; i++) { const found = findChildByName(parts[i], name); if (found) return found } return null }
    function action(name, payload) { const result=JSON.parse(manager.action(name, JSON.stringify(payload || {}))); actionError=result.ok ? "" : result.error; return result }
    // The community theme in use: resolved by id, or none on a safe start, which says why once.
    property string appliedTheme:"(unset)"
    property bool themeReverting:false
    property string themeSafeReason:""
    function applyTheme(id){
        const first=root.appliedTheme==="(unset)",previous=root.appliedTheme
        root.appliedTheme=id
        const r=action("theme_resolve",{id:id})
        AppStyle.Theme.custom=r.ok?r.value.theme:null
        action("theme_terminal",{terminal:AppStyle.Theme.custom?AppStyle.Theme.custom.terminal || null:null})
        if(r.ok && r.value.safe_start){root.themeSafeReason=r.value.safe_start;return}
        // A theme that stops LinXTerm before its window has been shown for a while is left out at
        // the next start.
        if(first && AppStyle.Theme.custom){action("theme_starting",{});themeStarted.restart()}
        // A theme chosen while LinXTerm runs is kept only when the person says so.
        if(!first && !root.themeReverting && AppStyle.Theme.custom)keepTheme.ask(previous)
        root.themeReverting=false
    }
    Timer {id:themeStarted;interval:8000;onTriggered:root.action("theme_starting",{done:true})}
    // "Keep this theme?": without an answer in 15 seconds the look goes back, as a display change does,
    // so that a theme that makes the window hard to use undoes itself.
    UiDialog {
        id:keepTheme;objectName:"KeepThemeDialog";modal:true;anchors.centerIn:parent;title:"Keep this theme?"
        closePolicy:Popup.NoAutoClose;standardButtons:Dialog.NoButton
        property string previous:""
        property int left:15
        function ask(before){previous=before;left=15;open()}
        function keep(){close();if(!root.preferences.theme_notice_seen)themeNotice.open()}
        function revert(){close();root.themeReverting=true;root.action("preferences",Object.assign({},root.preferences,{theme:previous==="(unset)"?"":previous}))}
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            PlainLabel {objectName:"KeepThemeText";Layout.preferredWidth:420;wrapMode:Text.WordWrap
                text:"LinXTerm is drawn with “"+(AppStyle.Theme.custom?AppStyle.Theme.custom.name:"")+"”. It goes back to the look before in "+keepTheme.left+(keepTheme.left===1?" second":" seconds")+" unless you keep it."}
            RowLayout {
                Layout.alignment:Qt.AlignRight
                UiButton {objectName:"KeepThemeYes";text:"Keep this theme";onClicked:keepTheme.keep()}
                UiButton {objectName:"KeepThemeNo";text:"Go back";onClicked:keepTheme.revert()}
            }
        }
        Timer {interval:1000;repeat:true;running:keepTheme.visible;onTriggered:{keepTheme.left--;if(keepTheme.left<=0)keepTheme.revert()}}
    }
    // Told once, the first time a theme is kept: how to start without it.
    UiDialog {
        id:themeNotice;objectName:"ThemeNoticeDialog";modal:true;anchors.centerIn:parent;title:"Starting without the theme"
        standardButtons:Dialog.Ok
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            PlainLabel {Layout.preferredWidth:440;wrapMode:Text.WordWrap
                text:"If a theme ever makes LinXTerm hard to use, "+(Qt.platform.os==="windows"?"hold Shift while LinXTerm starts":"start it from the menu's “LinXTerm (default theme)”")+", or start it with --default-theme: that start leaves the theme out, and Configuration can choose another. LinXTerm also leaves it out by itself after a start that did not finish."}
            UiCheckBox {id:themeNoticeSeen;objectName:"ThemeNoticeSeen";text:"Don't show this again";checked:true}
        }
        onClosed:if(themeNoticeSeen.checked)root.action("preferences",Object.assign({},root.preferences,{theme_notice_seen:true}))
    }
    function applyPreferences() {
        const typography={ui_font_family:preferences.ui_font_family,ui_font_size:preferences.ui_font_size,ui_font_weight:preferences.ui_font_weight,ui_font_italic:preferences.ui_font_italic,ui_text_rendering:preferences.ui_text_rendering}
        if(JSON.stringify(typography)!==JSON.stringify(AppStyle.Typography.preferences))AppStyle.Typography.preferences=typography
        AppStyle.Density.uiMetrics=AppStyle.Typography.metrics
        AppStyle.Density.preferences=preferences
        AppStyle.Theme.progressChoice=preferences.progress_color || ""
        if((AppStyle.Theme.preferences.appearance || "")!==(preferences.appearance || ""))AppStyle.Theme.preferences={appearance:preferences.appearance || ""}
        if(root.isPrimary && (preferences.theme || "")!==root.appliedTheme)root.applyTheme(preferences.theme || "")
        const value = JSON.stringify(preferences)
        if (value === appliedPreferences) return
        appliedPreferences = value
        sidebarWidth = preferences.sidebar_width; sidebarAutohide = !!preferences.sidebar_autohide
        sidebarVisible = sidebarAutohide ? false : preferences.sidebar_visible
        sidebar.SplitView.preferredWidth = Math.min(sidebarWidth, root.width - 445)
    }
    function persistLayout() {
        if (!isPrimary || !ready || !preferences) return
        const value = Object.assign({},preferences,{sidebar_width:Math.max(Math.round(root.sidebarLeast),Math.round(sidebarWidth)),sidebar_visible:sidebarAutohide ? preferences.sidebar_visible : sidebarVisible,sidebar_autohide:sidebarAutohide})
        if (JSON.stringify(value) !== JSON.stringify(preferences)) action("preferences",value)
    }
    // Tab groups: several tabs shown as one, for example the dev systems while working on others.
    // They last while their tabs are open, in this window.
    property var tabGroups: []
    property int groupsMade: 0
    function groupOf(id) { return tabGroups.find(g => g.members.indexOf(id) >= 0) || null }
    function groupLead(group) { const ids = terminals.map(t => t.id); return group.members.slice().sort((a, b) => ids.indexOf(a) - ids.indexOf(b))[0] }
    function tabName(id) { const tab = terminals.find(t => t.id === id); return tab ? tab.name : id }
    function groupTabs(ids, name) {
        ids = ids.filter((id, i) => ids.indexOf(id) === i && terminals.some(t => t.id === id) && !groupOf(id))
        if (ids.length < 2) return null
        groupsMade++
        const group = {id: "group-" + groupsMade, name: (name || "").trim().substring(0, 40) || "Group " + groupsMade, members: ids, shown: ids.indexOf(activeTab) >= 0 ? activeTab : ids[0]}
        tabGroups = tabGroups.concat([group])
        return group
    }
    function ungroup(groupId) { tabGroups = tabGroups.filter(g => g.id !== groupId) }
    function renameGroup(groupId, name) { const shown = (name || "").trim().substring(0, 40); if (shown.length) tabGroups = tabGroups.map(g => g.id === groupId ? Object.assign({}, g, {name: shown}) : g) }
    function takeOut(id) {
        const group = groupOf(id)
        if (!group) return
        const rest = group.members.filter(m => m !== id)
        tabGroups = rest.length < 2 ? tabGroups.filter(g => g !== group) : tabGroups.map(g => g === group ? Object.assign({}, g, {members: rest, shown: g.shown === id ? rest[0] : g.shown}) : g)
    }
    /// Works in one tab of a group: it becomes the one the group's tab shows.
    function showMember(id) { const group = groupOf(id); if (group && group.shown !== id) tabGroups = tabGroups.map(g => g === group ? Object.assign({}, g, {shown: id}) : g); activateTab(id) }
    /// Tabs that closed or moved to another window leave their group; a group of one is no group.
    function pruneGroups() {
        const open = terminals.map(t => t.id)
        const kept = []
        for (const group of tabGroups) {
            const members = group.members.filter(m => open.indexOf(m) >= 0)
            if (members.length >= 2) kept.push(Object.assign({}, group, {members: members, shown: members.indexOf(group.shown) >= 0 ? group.shown : members[0]}))
        }
        if (JSON.stringify(kept) !== JSON.stringify(tabGroups)) tabGroups = kept
    }
    /// The tab worked in becomes the one its group's tab shows.
    function followGroup() { const group = groupOf(activeTab); if (group && group.shown !== activeTab) tabGroups = tabGroups.map(g => g === group ? Object.assign({}, g, {shown: activeTab}) : g) }
    /// A group arriving from another window, its tabs already here.
    function adoptGroup(group) { const made = groupTabs(group.members, group.name); if (made) showMember(group.members.indexOf(group.shown) >= 0 ? group.shown : made.shown); return made }
    function moveGroupToNewWindow(group) { const lead = groupLead(group), copy = JSON.parse(JSON.stringify(group)); if (workspace.detach(lead, root)) workspace.carryGroup(copy, lead) }
    function moveGroupToMainWindow(group) { const lead = groupLead(group), copy = JSON.parse(JSON.stringify(group)); if (workspace.attach(lead)) workspace.carryGroup(copy, lead) }
    function openGroupMenu(tile) { groupMenu.group = tile.group; groupMenu.popup(tile, 0, tile.height) }
    function activateTab(id) {
        if(!terminals.some(t=>t.id===id) && workspace.allTabs.some(t=>t.id===id)) {workspace.move(id,windowKey);return}
        const tab = terminals.find(t => t.id === id)
        if (!tab) return
        activeTab = id; activeName = tab.name; placeActiveTab()
        findOffset = 0; terminalText.forceActiveFocus(); rdpView.sync()
    }
    function activateResult(result) {
        if (result.ok && typeof result.value === "string") {
            activateTab(result.value)
            if(root.embeddedRdp) rdpView.signIn((root.terminals.find(t=>t.id===activeTab) || {}).username)
        }
    }
    function showPane(page) { sidebarPage = page; sidebarVisible = true; filePane = page === "files"; if(workspace.tracing)workspace.traceNote("ui","pane",{page:page}) }
    // The Transfers page, for the file panel's connection or, from a File tab, one pane's.
    property var transfersSource:null
    function showTransfers(pane){transfersSource=pane;showPane("transfers")}
    function togglePane(page) { if (sidebarVisible && sidebarPage === page) sidebarVisible = false; else showPane(page) }
    // Plain text only: a text item's copy also offered HTML, where each line was a paragraph.
    function copyText(value) { manager.copy_plain(value) }
    // F2 in the session tree: renames the folder or session chosen last there.
    property string treeChosenKind:""
    function renameChosen(){
        if(treeChosenKind==="folder" && selectedFolder.length){editFolder(selectedFolder);return "folder"}
        if(selectedId.length && sessions.some(s=>s.id===selectedId)){prompt("rename_session");return "session"}
        return ""
    }
    function prompt(actionName) {
        textPrompt.actionName = actionName; textPrompt.target = actionName === "rename_tab" ? activeTab : selectedId
        const session = sessions.find(s => s.id === selectedId)
        textPrompt.title = actionName === "rename_tab" ? "Set tab title" : actionName === "connect_as" ? "Connect as" : "Rename session"
        promptValue.text = actionName === "rename_tab" ? activeName : actionName === "connect_as" ? (session ? session.settings.username : "") : (session ? session.name : "")
        textPrompt.open(); promptValue.forceActiveFocus(); promptValue.selectAll()
    }
    function startRecording() { if (action("record_start",{id:activeTab}).ok) { showPane("macros"); terminalText.forceActiveFocus() } }
    function stopRecording() { const result = action("record_stop"); if (result.ok) macroEditor.edit(result.value) }
    function editMacro() { const item = workspaceData.macros.find(m => m.id === selectedMacro); if (item) macroEditor.edit(item) }
    function runMacro(id) { action("macro_run",{id:id,terminal:activeTab}); if(vncTab) vncView.takeFocus(); else if(embeddedRdp) rdpView.focusRemote(); else terminalText.forceActiveFocus() }
    function findNext() {
        const query = findText.text; const text = terminalText.getText(0,terminalText.length)
        if (!query.length) return
        let index = text.toLowerCase().indexOf(query.toLowerCase(),findOffset)
        if (index < 0) index = text.toLowerCase().indexOf(query.toLowerCase())
        if (index >= 0) { terminalText.select(index,index+query.length); findOffset = index+query.length; findStatus.text = "Match" }
        else findStatus.text = "No match in visible output"
    }
    UiFileDialog {
        id: keyFileDialog
        title: "Choose an SSH private key"
        fileMode: NativeDialogs.FileDialog.OpenFile
        nameFilters: ["All files (*)"]
        onAccepted: identityFile.text = manager.local_file_path(selectedFile.toString())
    }

    FontMetrics { id: fontMetrics; font: terminalText.font }
    FontMetrics {id:quickFontMetrics;font:quickConnect.font}
    // Every hover text shares one tooltip. Its box is as wide as its widest line, up to most of the
    // window, and longer text wraps inside it, breaking a long name if it must: on Linux a box once
    // stayed narrow while a longer name ran out of it.
    FontMetrics { id: tipMetrics; font: quickConnect.ToolTip.toolTip.font }
    Binding {
        target: quickConnect.ToolTip.toolTip; property: "width"
        value: {
            const tip = quickConnect.ToolTip.toolTip
            const widest = Math.max(0, ...String(tip.text || "").split("\n").map(line => tipMetrics.advanceWidth(line)))
            return Math.min(Math.ceil(widest) + tip.leftPadding + tip.rightPadding + 2, Math.max(160, Math.min(560, root.width - 24)))
        }
    }
    readonly property int navigationRowHeight:Math.max(AppStyle.Density.rowHeight,Math.ceil(quickFontMetrics.height)+8)
    // The whole palette, from LinXTerm's theme, so that no colour comes from the system theme.
    palette.window:AppStyle.Theme.window;palette.windowText:AppStyle.Theme.windowText;palette.base:AppStyle.Theme.base;palette.alternateBase:AppStyle.Theme.alternateBase;palette.text:AppStyle.Theme.windowText;palette.button:AppStyle.Theme.button;palette.buttonText:AppStyle.Theme.windowText;palette.brightText:AppStyle.Theme.brightText;palette.highlight:AppStyle.Theme.highlight;palette.highlightedText:AppStyle.Theme.highlightedText;palette.light:AppStyle.Theme.rowHighlight;palette.midlight:AppStyle.Theme.rowPressed;palette.mid:AppStyle.Theme.mid;palette.dark:AppStyle.Theme.edge;palette.shadow:AppStyle.Theme.shadow;palette.placeholderText:AppStyle.Theme.placeholderText;palette.toolTipBase:AppStyle.Theme.toolTipBase;palette.toolTipText:AppStyle.Theme.windowText;palette.link:AppStyle.Theme.link;palette.linkVisited:AppStyle.Theme.linkVisited
    palette.disabled.text:AppStyle.Theme.disabledText;palette.disabled.windowText:AppStyle.Theme.disabledText;palette.disabled.buttonText:AppStyle.Theme.disabledText;palette.disabled.placeholderText:AppStyle.Theme.disabledText

    component IconAction: Action {
        property string symbol: ""
        icon.source: symbol.length ? AppStyle.Theme.icon(symbol) : ""
        icon.color: "transparent"; icon.width:16; icon.height:16
        // Each menu command chosen, while a trace records.
        onTriggered: AppStyle.Tracer.note("ui","menu",{command:text})
    }
    component SessionField: UiTextField {
        implicitHeight:AppStyle.Density.height
        topPadding: 4; bottomPadding: 4; leftPadding: 6; rightPadding: 6
        selectByMouse: true
        background: Rectangle { color: AppStyle.Theme.color("#141414"); border.color: parent.activeFocus ? AppStyle.Theme.edgeOf("fieldFocus", AppStyle.Theme.color("#9fb7c5")) : AppStyle.Theme.color("#777777"); radius: AppStyle.Theme.radius("field",0); border.width: AppStyle.Theme.borderWidth }
    }
    component AppIcon: Item {
        property string name: "terminal"
        readonly property int status: artwork.status
        // Layouts must see a stable implicit size, independent of SVG raster resolution.
        implicitWidth: 24; implicitHeight: 24
        width: 24; height: 24
        // Greyed out when unavailable; on the light theme less so, where faint symbols vanish into the bar
        //.
        opacity: enabled ? 1 : AppStyle.Theme.isLight ? 0.55 : 0.32
        Image {
            id: artwork
            anchors.fill: parent
            source: AppStyle.Theme.icon(parent.name)
            sourceSize: Qt.size(Math.ceil(width * Screen.devicePixelRatio), Math.ceil(height * Screen.devicePixelRatio))
            fillMode: Image.PreserveAspectFit
            smooth: true
        }
    }
    readonly property var protocolLabels:({ssh:"SSH",rdp:"RDP",telnet:"Telnet",rlogin:"Rlogin",rsh:"Rsh",serial:"Serial",mosh:"Mosh",xdmcp:"Xdmcp",wsl:"WSL",shell:"Shell",ftp:"FTP",sftp:"SFTP",vnc:"VNC",browser:"Browser",file:"File",s3:"Aws S3",database:"Database"})
    readonly property var protocolPorts:({SSH:"22",RDP:"3389",Telnet:"23",Rlogin:"513",Rsh:"514",Mosh:"22",Xdmcp:"177",Serial:"1",WSL:"1",Shell:"1",FTP:"21",SFTP:"22",VNC:"5900",Browser:"443",File:"1","Aws S3":"443",Database:"5432"})
    function protocolLabel(saved){return protocolLabels[saved]||"SSH"}
    function protocolIcon(saved){return ({rdp:"rdp",ssh:"ssh",telnet:"telnet",rlogin:"telnet",serial:"serial",mosh:"mosh",xdmcp:"xserver",wsl:"wsl",ftp:"globe",vnc:"vnc",browser:"globe",file:"files",s3:"packages",database:"database"})[saved]||"terminal"}
    // A database session's own engine drawn on its cylinder; a symbol chosen for it wins.
    readonly property var dbEngineIcons:["postgresql","mysql","sqlserver","oracle","sqlite"]
    function iconLabel(name){return ({database:"Database","db-postgresql":"PostgreSQL","db-mysql":"MySQL","db-sqlserver":"SQL Server","db-oracle":"Oracle","db-sqlite":"SQLite"})[name] || name}
    function dbIconOf(session){const s=session && session.settings;if(!s || s.protocol!=="database")return "";return dbEngineIcons.includes(s.engine)?"db-"+s.engine:"database"}
    // Where a session goes, in words: these do not all have a host.
    function sessionTarget(s){const v=s.settings;return v.protocol==="serial"?v.device:v.protocol==="wsl"?(v.distribution||"Default distribution"):v.protocol==="shell"?(v.program||"Default shell"):v.protocol==="browser"?v.url:v.protocol==="file"?(v.folder||"Home folder"):v.protocol==="s3"?(v.bucket?v.bucket+" on "+s.host:s.host):s.host+":"+s.port}
    readonly property bool directForm:!["SSH","RDP"].includes(protocol.currentText)
    // RDP sizes and colour depths offered; the first size follows the tab when connecting.
    // A size of its own that a session has, as one an agent or another program saved, is offered beside them.
    readonly property var rdpUsualSizes:[[],[1024,768],[1280,720],[1280,1024],[1366,768],[1440,900],[1600,900],[1680,1050],[1920,1080],[1920,1200],[2560,1440],[3840,2160]]
    property var rdpOwnSize:null
    readonly property var rdpSizes:rdpOwnSize?rdpUsualSizes.concat([rdpOwnSize]):rdpUsualSizes
    readonly property var rdpDepths:[32,24,16,15]
    readonly property var sshGatewayChoices:root.sessions.filter(s=>s.settings && s.settings.protocol==="ssh" && s.id!==root.editingId).concat(root.goneGateway.length?[{id:root.goneGateway,name:"A session that is no longer saved",host:""}]:[])
    // SFTP signs in as SSH does, with no terminal.
    readonly property bool sshSignIn:["SSH","SFTP"].includes(protocol.currentText)
    // The kinds that can go through a proxy or a VPN. Not whether that row shows, which it does only while its
    // page is in front: saved from another page, a session lost its VPN.
    readonly property bool networkForm:sshSignIn || ["FTP","VNC","Telnet","Aws S3","RDP","Browser"].includes(protocol.currentText)
    // What the session being edited goes through that is no longer saved, or did not come with an import. The
    // form shows it as a choice of its own, so that saving does not quietly send the session another way.
    property string goneGateway:""
    property string goneVpn:""
    readonly property var serialEndings:["cr","lf","cr_lf"]
    readonly property bool vncTab:(terminals.find(t=>t.id === activeTab) || {}).protocol === "vnc"
    readonly property bool serialTab:(terminals.find(t=>t.id === activeTab) || {}).protocol === "serial"
    readonly property bool browserTab:(terminals.find(t=>t.id === activeTab) || {}).protocol === "browser"
    // A File tab shows its two file panes instead of a terminal.
    readonly property bool fileTab:(terminals.find(t=>t.id === activeTab) || {}).protocol === "file"
    // The left panel explores what the tab in front connects to: its
    // name, symbol and tooltip, and what the panel shows, follow the connection's type.
    readonly property string activeProtocol:(terminals.find(t=>t.id === activeTab) || {}).protocol || ""
    // Tabs that show a terminal of their own can be shared; file, desktop, page and
    // database tabs, and another person's shared tab, cannot.
    readonly property bool shareableTab:activeTab!=="" && !["","rdp","rdp-embedded","vnc","browser","database","sftp","ftp","s3","file","shared"].includes(activeProtocol)
    property var sharedTabs:[]
    function openShareDialog(){const t=terminals.find(x=>x.id===activeTab);shareTabDialog.openFor(activeTab,t?t.name:"this tab")}
    readonly property var activeSavedSession:{const t=terminals.find(t=>t.id === activeTab);return t && t.session_id?sessions.find(s=>s.id===t.session_id) || null:null}
    readonly property var explorer:explorerFor(activeProtocol)
    function explorerFor(p){
        if(p==="browser")return {kind:"browser",name:"Pages",symbol:"globe",hint:"This browser session's pages, favorites and history"}
        if(p==="ssh" || p==="sftp")return {kind:"files",name:"Files",symbol:"transfer",hint:"The server's files, through SFTP"}
        if(p.indexOf("rdp")===0)return {kind:"files",name:"Desktop files",symbol:"rdp",hint:"The remote computer's files, through the LinXTerm file helper or its file shares"}
        if(p==="ftp")return {kind:"files",name:"FTP files",symbol:"transfer",hint:"The FTP server's files"}
        if(p==="s3")return {kind:"files",name:"S3 files",symbol:"drive",hint:"The bucket's files"}
        if(p==="file")return {kind:"files",name:"Files",symbol:"files",hint:"This computer's files"}
        if(p==="database")return {kind:"database",name:"Database",symbol:"database",hint:"The server's databases, tables, views and columns"}
        if(p==="serial")return {kind:"serial",name:"Serial port",symbol:"serial",hint:"The serial port's settings, and BREAK"}
        if(p==="wsl")return {kind:"local",name:"WSL files",symbol:"wsl",hint:"The WSL distribution's files"}
        if(p==="shell")return {kind:"local",name:"Files",symbol:"files",hint:"This computer's files"}
        if(p==="")return {kind:"empty",name:"Files",symbol:"files",hint:"What the tab in front connects to: its files, pages or port"}
        return {kind:"nothing",name:"Nothing to explore",symbol:"transfer",hint:"A "+protocolLabel(p)+" connection has nothing to explore in this panel"}
    }
    // Where a WSL or local shell's files are, for a File tab to browse them: the distribution on
    // Windows' own share for WSL, the shell's folder (or the home folder) for a local shell.
    function localExplorerFolder(){
        const s=root.activeSavedSession,v=s?s.settings:{}
        if(root.activeProtocol==="wsl"){
            let name=v.distribution || ""
            if(!name.length){const listed=root.action("wsl_distributions",{});name=listed.ok && listed.value.length?listed.value[0]:""}
            return name.length?"\\\\wsl.localhost\\"+name+"\\":""
        }
        return v.folder || ""
    }
    // Opens the new session form as a File session at that folder, for the person to save or connect.
    function browseLocally(){
        const folder=localExplorerFolder(),label=root.activeSavedSession?root.activeSavedSession.name:"This computer"
        newSession("File");sessionName.text=label+" files";host.text=folder
    }
    readonly property bool databaseTab:(terminals.find(t=>t.id === activeTab) || {}).protocol === "database"
    readonly property bool embeddedDesktop:embeddedRdp || vncTab || browserTab || fileTab || databaseTab
    // The engines a Database session offers: those LinXTerm connects to now.
    readonly property var dbEngines:[{id:"postgresql",name:"PostgreSQL",port:"5432"},{id:"mysql",name:"MariaDB or MySQL",port:"3306"},{id:"sqlserver",name:"SQL Server",port:"1433"},{id:"oracle",name:"Oracle",port:"1521"},{id:"sqlite",name:"SQLite file",port:"1"},{id:"cockroachdb",name:"CockroachDB (PostgreSQL protocol)",port:"26257"},{id:"yugabytedb",name:"YugabyteDB (PostgreSQL protocol)",port:"5433"},{id:"redshift",name:"Amazon Redshift (PostgreSQL protocol)",port:"5439"},{id:"tidb",name:"TiDB (MySQL protocol)",port:"4000"},{id:"singlestore",name:"SingleStore (MySQL protocol)",port:"3306"}]
    // How a SQL Server session signs in: an account and password, this computer's own sign-in, or a Windows account.
    readonly property var dbAuths:Qt.platform.os==="windows"?["","integrated","windows"]:["","integrated"]
    readonly property var dbAuthNames:Qt.platform.os==="windows"?["A SQL Server account and password","This computer's sign-in (Windows)","A Windows account and its password"]:["A SQL Server account and password","This computer's sign-in (Kerberos ticket)"]
    // The saved SSH sessions a Database session can go through.
    readonly property var dbTunnels:[{id:"",name:"Directly, no tunnel"}].concat(sessions.filter(s=>s.settings && s.settings.protocol==="ssh").map(s=>({id:s.id,name:"Through SSH: "+s.name}))).concat(root.goneGateway.length?[{id:root.goneGateway,name:"Through an SSH session that is no longer saved"}]:[])
    // Oracle encrypts with TLS only with the certificate checked; without TLS it uses its own encryption
    // when the server asks for it. The other engines take all four choices.
    readonly property bool dbOracle:dbEngine && root.dbEngines[dbEngine.currentIndex].id==="oracle"
    readonly property var dbSecurities:dbOracle?["prefer","verify"]:["prefer","require","verify","off"]
    readonly property var dbSecurityNames:dbOracle?["Without TLS: Oracle's own encryption if the server asks for it","TLS, certificate checked"]:["When the server offers it, certificate not checked","Always, certificate not checked","Always, certificate checked","Not encrypted"]
    readonly property bool sqliteForm:protocol.currentText==="Database" && dbEngines[dbEngine.currentIndex].id==="sqlite"
    readonly property var browserPaneItem:browserPane
    ToolDialogs {id:toolDialogs;controller:root}
    TabColorsDialog {id:tabColorsDialog;controller:root;anchors.centerIn:parent}
    RiskMeter {id:riskDialog;manager:root.sessionManager;anchors.centerIn:parent;onPresetsRequested:root.showRiskSettings()}
    // The risk meter of the tab in front, for the button beside X server and Exit.
    property var riskStatus:({meter:0,level:"calm",locked:false,enabled:true})
    function refreshRisk(){
        if(!root.activeTab){riskStatus={meter:0,level:"calm",locked:false,enabled:true};return}
        const r=JSON.parse(root.sessionManager.agent_action("risk_status",JSON.stringify({tab:root.activeTab})))
        if(r.ok)riskStatus=r.value
    }
    Timer {interval:1000;repeat:true;running:root.visible && mainToolbar.visible;onTriggered:root.refreshRisk()}
    readonly property var ftpSecurities:["explicit","implicit","none"]
    // Bright for the tab in front, dimmed for the rest.
    // Tab colours are a person's own: named, changed and added in Manage tab colours. A tab out of
    // focus shows its colour dimmed into the tab bar's own.
    readonly property var tabColors:workspaceData.tab_colors || []
    function tabColorOf(id){return tabColors.find(c=>c.id===id)||null}
    function environmentFill(id,active){
        const chosen=tabColorOf(id);if(!chosen)return ""
        if(active)return chosen.color
        const c=Qt.color(chosen.color);return Qt.tint(AppStyle.Theme.color("#292d32"),Qt.rgba(c.r,c.g,c.b,0.35)).toString()
    }
    function lightColour(hex){const c=Qt.color(hex);return 0.299*c.r+0.587*c.g+0.114*c.b>0.6}
    function colourSwatch(hex){return "data:image/svg+xml,"+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect x="1.5" y="2.5" width="13" height="11" rx="2" fill="'+hex+'" stroke="#d0d0d0"/></svg>')}
    function setSessionEnvironment(kind){root.activateResult(root.action("session_environment",{id:root.selectedId,environment:kind}))}
    // A folder's terminal settings, and the undo for sessions handed back to it.
    property var folderTerminalUndo:[]
    property string folderTerminalUndoFolder:""
    function editFolderTerminal(path){const r=root.action("folder_terminal_get",{folder:path});if(r.ok)folderTerminalDialog.edit(path,r.value);return r}
    function saveFolderTerminal(path,terminal,follow){
        const r=root.action("folder_terminal_save",{folder:path,terminal:terminal,follow:follow})
        if(!r.ok){folderTerminalDialog.problem=r.error || "The folder's settings were not saved.";return r}
        folderTerminalDialog.close()
        if(r.value.changed>0){root.folderTerminalUndo=r.value.undo;root.folderTerminalUndoFolder=path}
        return r
    }
    function undoFolderTerminal(){const r=root.action("folder_terminal_undo",{sessions:root.folderTerminalUndo});if(r.ok){root.folderTerminalUndo=[];root.folderTerminalUndoFolder=""}return r}
    function setFolderEnvironment(kind){root.activateResult(root.action("folder_environment",{folder:root.selectedFolder,environment:kind}))}
    readonly property var proxyKinds:["","socks5","socks4","http"]
    property var identities:[]
    function refreshIdentities(){const r=action("identities_list",{});if(r.ok)identities=r.value.identities}
    readonly property bool hostlessForm:["Serial","WSL","Shell","Browser","File"].includes(protocol.currentText)
    function hostHeading(kind){return ({Serial:"Serial port *",WSL:"Distribution",Shell:"Program",Browser:"Web address *",File:"Start in folder","Aws S3":"Endpoint *",Database:"Server *"})[kind]||"Remote host *"}
    // What a session of each kind does, under its settings. Each kind has its own; none borrows another's.
    function protocolNote(kind){
        const plain=kind+" is not encrypted: anything typed, including passwords, can be read on the network. Use it only for equipment that offers nothing better."
        return ({
            SSH:"Sign-in opens in a dialog when you connect, where a host key this computer has not seen is shown for you to check. The file panel connects after sign-in. X11 forwarding needs an X server on this computer.",
            RDP:Qt.platform.os==="windows"?"The remote desktop opens inside this tab using the Windows RDP control. Sign-in and the certificate check come when you connect. Clipboard and dynamic resize depend on the server's policy.":"The remote desktop opens inside this tab using FreeRDP. Sign-in, the certificate check and any errors stay in LinXTerm.",
            Telnet:plain+" Sign-in happens in the terminal, and a username, if set, is offered to the server.",
            Rlogin:plain+" Many servers accept it only from a privileged port, which needs administrator rights on Linux.",
            Rsh:plain+" It runs the one command below, and many servers accept it only from a privileged port.",
            Serial:"A list beside the port shows what this computer found. A port it does not list can still be typed in.",
            Mosh:"This runs the mosh client installed on this computer, which signs in with OpenSSH and then uses UDP. The server needs mosh-server.",
            Xdmcp:"An X server on this computer asks the host for a login and shows the host's desktop: in this tab when Xvnc is installed (TigerVNC on Linux, Cygwin's tigervnc-server package on Windows), otherwise in a window of its own: VcXsrv, Xming or Cygwin/X on Windows, Xephyr or Xnest on Linux. The host's display manager must allow XDMCP, which is not encrypted.",
            WSL:"This opens a Linux distribution from Windows Subsystem for Linux in a terminal tab.",
            Shell:"This runs a program on this computer in a terminal tab. Leave Program empty for the usual shell.",
            FTP:"Files appear in the file panel, and the tab shows the conversation with the server. Leave the username off to sign in anonymously. An encrypted session never falls back to an unencrypted one, and a certificate this computer cannot verify is shown for you to check first.",
            SFTP:"Files over SSH, with no terminal. They appear in the file panel, where the host key and any sign-in questions are shown. It signs in with the same settings as an SSH session.",
            VNC:"VNC is encrypted only when the server offers it with a certificate. Otherwise what is on the desktop and what you type can be read on the network, and the password check is weak: use it on a trusted network, or through an SSH tunnel. A password is asked for when one is needed, and never saved.",
            Browser:manager.from_store?"The page opens in a browser installed on this computer, in a tab or in a window of its own, as chosen above.":"The page opens in a tab, in LinXTerm's own browser or in a browser installed on this computer, as chosen above.",
            File:"This computer's own files in two panes in the tab, starting in the folder above, or your home folder when it is blank. Either pane can show another open tab's files instead, to copy and move between them. Nothing connects over the network.",
            Database:"Queries run in the tab, with their results below them; the databases, tables and columns appear in the side panel. Choose the engine above. The password is asked for when you connect, and is kept only if you choose the system vault. Read-only sessions are kept from changing anything by the server itself; SQL Server has no such mode, so LinXTerm refuses its changes and rolls back the rest. Oracle needs Oracle's own client library: the tab asks before downloading it from Oracle the first time.",
            "Aws S3":"Buckets and objects appear in the file panel. Enter the access key ID as the username. The secret key is asked for when you connect, and is saved only if you choose the system vault above."
        })[kind]||""
    }
    // Whether the Network settings page has anything for this kind.
    readonly property bool networkSettings:sshSignIn || !directForm || ["FTP","VNC","Telnet","Aws S3"].includes(protocol.currentText)
    function hostHint(kind){return ({Serial:Qt.platform.os==="windows"?"COM3":"/dev/ttyUSB0",WSL:"Default distribution",Shell:"Default shell",Browser:"https://example.com",File:"Home folder","Aws S3":"s3.amazonaws.com",Database:"Server name or address; localhost for a SQLite file"})[kind]||"Hostname or IP address"}
    property var detected:[]
    function detect(kind){
        const answer=kind==="Serial"?root.action("serial_ports",{}):kind==="WSL"?root.action("wsl_distributions",{}):null
        detected=answer && answer.ok?answer.value.map(v=>typeof v==="string"?v:v.name):[]
    }
    component ProtocolSymbol: AppIcon {
        property string kind: "SSH"
        property bool available: true
        name: ({SSH:"ssh", RDP:"rdp", Telnet:"telnet", Rlogin:"telnet", Rsh:"terminal", Xdmcp:"xserver", VNC:"vnc", FTP:"globe", SFTP:"transfer", Serial:"serial", File:"files", Shell:"terminal", Browser:"globe", Mosh:"mosh", "Aws S3":"packages", WSL:"wsl", Database:"database"})[kind] || "terminal"
        enabled: available
    }
    component ClassicTool: UiToolButton {
        id: tool
        readonly property Item toolbarIcon: toolGlyph
        readonly property Item toolbarLabel: toolbarCaption
        property string symbol: "terminal"
        property string hint: text
        property bool compact: !root.preferences.toolbar_captions
        implicitWidth: compact ? 33 : Math.max(54,toolbarCaption.implicitWidth+10)
        implicitHeight: compact ? Math.max(28,AppStyle.Density.height) : AppStyle.Density.toolbarHeight-4
        Layout.minimumWidth: implicitWidth; Layout.maximumWidth: implicitWidth
        Layout.preferredHeight: implicitHeight
        padding: 2
        hoverEnabled: true
        Accessible.name: text
        contentItem: Item {
            AppIcon { id:toolGlyph; name: tool.symbol; width: tool.compact ? 19 : 23; height: width; anchors.horizontalCenter: parent.horizontalCenter; y: tool.compact ? (parent.height-height)/2 : 2; enabled: tool.enabled }
            UiText { id:toolbarCaption;visible: !tool.compact; anchors.horizontalCenter: parent.horizontalCenter; anchors.bottom: parent.bottom; anchors.bottomMargin: 3; text: tool.text; color: tool.enabled ? root.ink : AppStyle.Theme.isLight ? AppStyle.Theme.muted : AppStyle.Theme.color("#737777"); font.pixelSize:AppStyle.Typography.px(10) }
        }
        background: Rectangle { color: tool.down ? AppStyle.Theme.color("#3a4449") : tool.hovered ? AppStyle.Theme.color("#2c3236") : tool.checked ? AppStyle.Theme.color("#272f33") : "transparent"; border.color: tool.activeFocus ? AppStyle.Theme.color("#91b8c9") : "transparent"; radius: AppStyle.Theme.radius("button",2) }
        ToolTip.visible: hovered && hint.length > 0
        ToolTip.delay: 600
        ToolTip.text: hint
    }

    // Opens the tunnel manager, where an RDP tab's SSH gateway asks its questions.
    function showTunnels() { tunnelManager.open() }
    // Scrolls the tab strip by one tab: to the next tab's far edge, or, where no tab edge is past the view, by most of
    // the strip's width.
    function scrollTabs(direction) {
        const view=tabStrip.width,most=Math.max(0,tabStrip.contentWidth-view),from=tabStrip.contentX
        let to=from+direction*Math.max(80,view*0.6)
        const tiles=[]
        for(let i=0;i<tabsRow.children.length;++i){const t=tabsRow.children[i];if(t.visible && t.width>0)tiles.push(t)}
        if(direction>0){const next=tiles.find(t=>t.x+t.width>from+view+1);if(next)to=next.x+next.width-view}
        else{const before=tiles.filter(t=>t.x<from-1);if(before.length)to=before[before.length-1].x}
        tabStrip.contentX=Math.max(0,Math.min(most,to))
    }
    function sessionRows() {
        root.sessions; root.workspaceData
        return JSON.parse(manager.session_rows(JSON.stringify(root.collapsedFolders), search.text))
    }
    function toggleFolder(path) {
        const list = root.collapsedFolders.includes(path) ? root.collapsedFolders.filter(f => f !== path) : root.collapsedFolders.concat([path])
        // The list keeps its place: its rows are made again from the new state, which
        // showed its top, so a folder opened further down jumped out of sight.
        const keep = sessionList.contentY - sessionList.originY
        root.collapsedFolders = list
        sessionList.forceLayout()
        sessionList.contentY = sessionList.originY + Math.max(0, Math.min(keep, sessionList.contentHeight - sessionList.height))
        root.action("tree_state_save", {collapsed: list})
    }
    // The active tab's log. Tabs report it, so that it updates when the tab changes.
    readonly property var activeLog: (terminals.find(t => t.id === activeTab) || {}).log || null
    function startLog(folder) { return root.action("log_start", {id: activeTab, folder: folder}) }
    function toggleLogging() {
        if (activeLog) root.action("log_stop", {id: activeTab})
        else if (preferences.log_folder) startLog(preferences.log_folder)
        else logFolderDialog.open()
    }
    property var openAllIds: []
    property var recentIds: (root.action("tree_state_load",{}).value || {recent:[]}).recent
    // Sessions opened most recently, and then the newest ones saved, so that a new install still shows something.
    function homeSessions() {
        const query = homeSearch.text.toLowerCase()
        const found = root.sessions.filter(s => (s.name + " " + s.host).toLowerCase().includes(query))
        const opened = root.recentIds.map(id => found.find(s => s.id === id)).filter(s => s !== undefined)
        return opened.concat(found.filter(s => !root.recentIds.includes(s.id)).reverse()).slice(0, 9)
    }
    function openAllSessions(path) {
        root.openAllIds = root.action("folder_sessions", {folder: path}).value || []
        if (root.openAllIds.length) openAllDialog.open()
    }

    function configure(page) {
        configurationDialog.defaults=root.action("preference_defaults").value
        configurationDialog.dataDirectory=root.action("data_directory").value
        configurationDialog.drawing=root.action("drawing").value || ({})
        configurationDialog.edit(root.preferences,page)
    }
    // A tab's own close button names its tab, so closing one that is not showing leaves the panes alone.
    property string closeTarget: ""
    readonly property string closeTargetName: (terminals.find(t=>t.id===closeTarget) || {}).name || ""
    // Several tabs closed at once: a group's, or every open tab in every window.
    property var closeTargets: []
    property string closeGroupName: ""
    function requestCloseTab(id) {
        closeTarget=id || activeTab;closeTargets=[];closeGroupName=""
        if(root.preferences.confirm_tab_close) closeTerminalDialog.open()
        else root.closeTab(closeTarget)
    }
    function requestCloseTabs(ids,groupName) {
        const open=(ids || []).filter(id=>workspace.allTabs.some(t=>t.id===id))
        if(!open.length)return
        if(open.length===1 && !groupName){root.requestCloseTab(open[0]);return}
        closeTarget="";closeTargets=open;closeGroupName=groupName || ""
        if(root.preferences.confirm_tab_close) closeTerminalDialog.open()
        else root.closeTabs(open)
    }
    function requestCloseGroup(id) { const group=root.groupOf(id || activeTab); if(group) root.requestCloseTabs(group.members.slice(),group.name || "Group") }
    function requestCloseAll() { root.requestCloseTabs(workspace.allTabs.map(t=>t.id),"") }
    function closeTabs(ids) {
        // The window's own tabs last, so the one it shows is chosen once, from what is left.
        const own=ids.filter(id=>terminals.some(t=>t.id===id)),others=ids.filter(id=>own.indexOf(id)<0)
        for(let i=0;i<others.length;i++)root.closeTab(others[i])
        for(let i=0;i<own.length;i++)root.closeTab(own[i])
    }
    readonly property string closeQuestionTitle: closeTargets.length ? (closeGroupName.length ? "Close the "+closeTargets.length+" tabs of the group?" : "Close all "+closeTargets.length+" tabs?") : "Close this connection tab?"
    readonly property string closeQuestionText: closeTargets.length ? (closeGroupName.length ? "Every tab in the group \u201c"+closeGroupName+"\u201d will close, and its connection end." : "Every open tab, in every window, will close, and its connection end.") : "The connection in \u201c" + root.closeTargetName + "\u201d will end."
    function newTab() {
        if(root.preferences.new_tab_action === "terminal") root.localTerminal()
        else if(root.preferences.new_tab_action === "session") root.newSession("SSH")
        else newTabMenu.popup()
    }
    function toolbarAction(name) {
        if(name === "session") root.newSession("SSH")
        else if(name === "terminal") root.localTerminal()
        else if(name === "rdp") root.newSession("RDP")
        else if(name === "tools" || name === "sessions") root.showPane(name)
        else if(name === "view") root.sidebarVisible=!root.sidebarVisible
        else if(name === "split") splitMenu.popup()
        else if(name === "settings") root.configure(0)
        else if(name === "help") aboutDialog.open()
        else if(name === "tunnel") tunnelManager.open()
        else if(name === "multiexec") root.toggleMultiExec()
        else if(name === "close-all") root.requestCloseAll()
        // The buttons a person may add.
        else if(name.startsWith("new-")) root.newSession(({"new-telnet":"Telnet","new-rlogin":"Rlogin","new-rsh":"Rsh","new-xdmcp":"Xdmcp","new-vnc":"VNC","new-ftp":"FTP","new-sftp":"SFTP","new-serial":"Serial","new-file":"File","new-shell":"Shell","new-browser":"Browser","new-mosh":"Mosh","new-s3":"Aws S3","new-wsl":"WSL","new-database":"Database"})[name])
        else if(name === "workspaces") {root.refreshWorkspaces();workspacesPopup.popup()}
        else if(name === "lock") root.lockLinXTerm()
        else if(name === "vpn") vpnDialog.open()
        else if(name === "packages") packagesDialog.open()
        else if(name === "theme-builder") themeBuilder.start("",false)
        else if(name === "reports") reportsDialog.open()
        else if(name === "macros" || name === "transfers") root.showPane(name)
        else if(name === "network-tools") toolDialogs.show("scanners")
        else if(name === "local-servers") toolDialogs.show("servers")
        else if(name === "agent-access") agentAccess.open()
        else if(name === "approvals") root.showApprovalRules()
        else if(name === "fullscreen") root.toggleFullscreen()
    }
    function toggleMultiExec() {
        const on=!workspace.multiExecOn
        workspace.setMultiExec(on)
        if(on && root.activeTab!=="" && !root.embeddedDesktop)terminalText.forceActiveFocus()
    }
    readonly property string ownBrowserLabel:"LinXTerm's own browser"
    property var browserChoiceKeys:[""]
    property var browserChoiceLabels:[ownBrowserLabel]
    // The installed Chrome in the session's own tab, first where it can be used.
    readonly property string chromeTabKey:"chrome-tab"
    // And the installed Firefox.
    readonly property string firefoxTabKey:"firefox-tab"
    readonly property string browserChoice:browserChoiceKeys[browserOpenIn.currentIndex] || ""
    readonly property bool browserOwn:browserChoice===""
    readonly property bool browserInTab:browserChoice===chromeTabKey || browserChoice===firefoxTabKey
    readonly property bool browserOutside:!browserOwn && !browserInTab
    property string chromeMissing:""
    property string firefoxMissing:""
    // What sites are told a session in LinXTerm's own browser is: itself, or another browser.
    readonly property var browserIdentities:["","chrome","firefox"]
    // The browsers installed here, and the session's own choice even when it is not.
    function refreshBrowserChoices(current) {
        const ready=JSON.parse(manager.browser_action("chrome_ready","{}")),fox=JSON.parse(manager.browser_action("chrome_ready",JSON.stringify({firefox:true})))
        chromeMissing=ready.ok?"":ready.error;firefoxMissing=fox.ok?"":fox.error
        // A session that uses it keeps the choice where it is missing, as on another computer.
        const inTab=ready.ok || current===chromeTabKey
        const keys=[],labels=[],found=root.action("outside_browsers").value || []
        if(inTab){keys.push(chromeTabKey);labels.push("Chrome, in this tab")}
        if(fox.ok || current===firefoxTabKey){keys.push(firefoxTabKey);labels.push("Firefox, in this tab")}
        // From the Microsoft Store LinXTerm has no browser of its own; a session that asks for it gets the first of these.
        if(!manager.from_store){keys.push("");labels.push(ownBrowserLabel)}
        for(const b of found)if(b.installed || b.key===current){keys.push(b.key);labels.push(b.name+(b.installed?"":" (not found on this computer)"))}
        if(!keys.length){keys.push("");labels.push("No browser was found on this computer")}
        browserChoiceKeys=keys;browserChoiceLabels=labels
        // Nothing chosen yet is a new session: Chrome, or LinXTerm's own where Chrome cannot be used.
        browserOpenIn.currentIndex=Math.max(0,keys.indexOf(current===undefined?(inTab?chromeTabKey:""):current || ""))
    }
    // The saved VPNs a session can go through, and the one waited for before a session opens.
    property var vpnChoices:[]
    function refreshVpnChoices(){
        const keep=sessionVpn.currentIndex>0 && root.vpnChoices[sessionVpn.currentIndex-1]?root.vpnChoices[sessionVpn.currentIndex-1].id:""
        const r=root.action("vpn_list",{}),saved=r.ok?r.value.profiles:[]
        root.vpnChoices=root.goneVpn.length && !saved.some(v=>v.id===root.goneVpn)?saved.concat([{id:root.goneVpn,name:"A VPN that is no longer saved"}]):saved
        sessionVpn.currentIndex=keep?Math.max(0,root.vpnChoices.findIndex(v=>v.id===keep)+1):0
    }
    // Several can wait, as when a folder's sessions are opened together: those of one VPN open with it.
    property var vpnWaits:[]
    readonly property string vpnWaitFor:vpnWaits.length?vpnWaits[0].vpn:""
    function vpnReady(id){const r=root.action("vpn_summary",{});return r.ok && r.value.vpns.some(v=>v.id===id && ["connected","reconnecting"].includes(v.phase))}
    // A session through a VPN that is not connected: the VPN window opens on it, and the session
    // opens once the person has connected it.
    // An agent asked, and a person agreed: the VPN window opens on the VPN for the password.
    function openVpnFor(id){
        if(root.vpnReady(id))return false
        const r=root.action("vpn_summary",{});if(r.ok && r.value.vpns.some(v=>v.id===id))return false
        vpnDialog.openOn(id,"An agent asked to connect this VPN: type its password and connect, or close the window.");return true
    }
    function waitForVpn(sessionId,vpnId){
        const r=root.action("vpn_list",{});const profile=r.ok?r.value.profiles.find(p=>p.id===vpnId):null
        const session=sessions.find(s=>s.id===sessionId)
        if(!profile){manager.notice=(session?session.name:"This session")+" goes through a VPN that is no longer saved: choose another in its settings.";return}
        if(!root.vpnWaits.some(w=>w.session===sessionId))root.vpnWaits=root.vpnWaits.concat([{session:sessionId,vpn:vpnId}])
        if(root.vpnWaitFor===vpnId)root.askForVpn()
    }
    /// The VPN window on the VPN waited for, naming the session, or how many go through it.
    function askForVpn(){
        const mine=root.vpnWaits.filter(w=>w.vpn===root.vpnWaitFor);if(!mine.length)return
        vpnDialog.openOn(root.vpnWaitFor,mine.length===1?root.sessionNamed(mine[0].session)+" goes through this VPN: connect it, and the session opens."
            :mine.length+" sessions go through this VPN: connect it, and they open.",true)
    }
    function sessionNamed(id){const s=sessions.find(s=>s.id===id);return s?s.name:"The session"}
    Timer {
        objectName:"VpnWait";interval:400;repeat:true;running:root.vpnWaits.length>0
        onTriggered:{
            const r=root.action("vpn_summary",{});const v=r.ok?r.value.vpns.find(x=>x.id===root.vpnWaitFor):null
            const ready=!!v && ["connected","reconnecting"].includes(v.phase)
            if(!ready && (vpnDialog.visible || v))return
            const mine=root.vpnWaits.filter(w=>w.vpn===root.vpnWaitFor).map(w=>w.session)
            root.vpnWaits=root.vpnWaits.filter(w=>w.vpn!==root.vpnWaitFor)
            if(ready){vpnDialog.close();mine.forEach(id=>root.connectSession(id))}
            else manager.notice=(mine.length===1?root.sessionNamed(mine[0])+" was":mine.length+" sessions were")+" not opened: the VPN "+(mine.length===1?"it goes":"they go")+" through is not connected."
            if(root.vpnWaits.length)root.askForVpn()
        }
    }
    function newSession(type) {
        editingId = ""; sessionName.clear(); host.clear(); username.clear(); identityFile.clear(); goneGateway = ""; goneVpn = ""
        root.refreshVpnChoices(); sessionVpn.currentIndex=0
        root.formError = ""; sessionFolder.clear(); specifyUsername.checked = false; usePrivateKey.checked = false
        username.text = type === "SSH" ? root.preferences.ssh_default_username : ""; specifyUsername.checked = username.text.length>0
        compression.checked = root.preferences.ssh_compression; keepalive.value = root.preferences.ssh_keepalive || 15; keepaliveOn.checked = root.preferences.ssh_keepalive_off !== true
        connectTimeout.value = root.preferences.ssh_connect_timeout || 0
        vncClipboard.checked=false; vncPointer.currentIndex=0; ftpActive.checked=false; proxyKind.currentIndex=0; proxyHost.clear(); proxyPort.text=""; proxyUser.clear(); root.refreshIdentities(); sessionIdentity.currentIndex=0
        jumpHost.clear(); remoteCommand.clear(); forwardX11.checked = root.preferences.ssh_forward_x11; forwardAgent.checked = root.preferences.ssh_forward_agent===true
        rdpDomain.clear(); rdpClipboard.checked = root.preferences.rdp_clipboard_default!==false
        rdpDynamic.checked = root.preferences.rdp_dynamic_resolution_default!==false
        rdpSave.currentIndex=0; rdpShare.clear(); rdpFiles.checked=root.preferences.rdp_file_helper_default===true; rdpScreens.checked=false
        rdpScale.currentIndex=Math.max(0,root.rdpScales.indexOf(root.preferences.rdp_remote_scale_default || 0)); rdpKeyboard.currentIndex=Math.max(0,root.rdpLayouts.findIndex(l=>l.id===(root.preferences.rdp_keyboard_layout_default || "")))
        { const d=root.preferences.rdp_devices_default || {}; rdpSound.currentIndex=Math.max(0,["local","remote","off"].indexOf(d.audio || "local")); rdpMicrophone.checked=d.microphone===true; rdpPrinters.checked=d.printers===true; rdpCards.checked=d.smart_cards===true; rdpPorts.checked=d.ports===true; rdpDrives.checked=d.drives===true }
        root.loadRdpOptions({})
        browserKeep.checked=false;browserHistory.checked=true;browserUsual.checked=false;browserIdentity.currentIndex=0;refreshBrowserChoices();vncViewOnly.checked=root.preferences.vnc_view_only_default===true; ftpSecurity.currentIndex=Math.max(0,ftpSecurities.indexOf(root.preferences.ftp_security_default || "explicit")); shellFolder.clear(); serialBaud.editText=String(root.preferences.serial_baud_default || 9600); serialData.currentIndex=3; serialParity.currentIndex=0; serialStop.currentIndex=0; serialFlow.currentIndex=0
        serialEcho.checked=false;serialEnding.currentIndex=0
        s3Bucket.clear();s3Region.text="us-east-1";s3Http.checked=false;s3Remember.checked=false;s3Token.checked=false
        dbEngine.currentIndex=0;dbDatabase.clear();dbSecurity.currentIndex=0;dbRemember.checked=false;dbReadOnly.checked=false;dbProduction.checked=false;dbAuth.currentIndex=0;dbTunnel.currentIndex=0
        if(type==="Database")specifyUsername.checked=true
        if(type==="Aws S3"){host.text="s3.amazonaws.com";specifyUsername.checked=true}
        const retry=root.preferences.reconnect_default || {}
        autoReconnect.checked=retry.enabled!==false;retryDelay.value=retry.delay_seconds || 5;retryLimit.value=retry.max_attempts || 0
        inheritSessionFont.checked = true; sessionFont.value = root.preferences.font_size
        sessionScheme.currentIndex = 0; sessionStartup.currentIndex = 0; advancedTabs.currentIndex = 0; loadAudit("")
        sessionHighlight.currentIndex = 0; sessionHighlightChosen = root.highlightSets.filter(s => s.on).map(s => s.id)
        protocol.currentIndex = Math.max(0,protocol.model.indexOf(type))
        port.text = protocolPorts[protocol.currentText]
        sessionDialog.open(); host.forceActiveFocus()
    }
    function confirmExit() {
        const unsaved=workspace.unsavedEditor()
        if(unsaved){unsaved.raiseUnsaved();return}
        root.exitConfirmed = true
        workspace.finishLayout()
        manager.close_all_terminals()
        root.close()
    }
    function connectSession(id) {
        const session = sessions.find(s => s.id === id)
        if (!session) return
        if (session.vpn && !root.vpnReady(session.vpn)) {root.waitForVpn(id,session.vpn);return}
        const terminal = manager.open_terminal(id)
        if (terminal.length) {
            root.recentIds = root.action("tree_state_save", {opened: id}).value.recent
            activeTab = terminal; activeName = session.name; filePane = false
            activateTab(terminal)
            if(root.vncTab) {vncView.takeFocus();return}
            if(root.browserTab) {browserPane.takeFocus();return}
            const signedIn=root.embeddedRdp
            if(root.embeddedRdp) rdpView.signIn(session.settings.username)
            else if(["ssh","ftp","sftp","s3","browser"].includes(session.settings.protocol)) root.showPane("files")
            terminalText.forceActiveFocus()
            // The new tab stays in front once the double-click that opened it has finished, even if
            // something in that click moved the window to another tab: on Kubuntu an RDP tab once opened
            // behind the others, where its sign-in waited unseen.
            root.openedTab=terminal
            Qt.callLater(function(){
                if(root.openedTab!==terminal)return
                root.openedTab=""
                if(root.activeTab!==terminal && root.terminals.some(t=>t.id===terminal)){root.activateTab(terminal);if(root.embeddedRdp && !signedIn)rdpView.signIn(session.settings.username)}
            })
        }
    }
    property string openedTab:""
    // A session's audit choices into the form; none for a new session.
    function loadAudit(id) {
        const r = id ? root.action("audit_get",{id:id}) : {ok:false}
        const c = r.ok ? r.value : {connections:false,transcript:false,files:false,agents:false,keep_days:30}
        auditConnections.checked = c.connections; auditTranscript.checked = c.transcript; auditFiles.checked = c.files; auditAgents.checked = c.agents; auditDays.value = c.keep_days
    }
    function editSession(id) {
        const session = sessions.find(s => s.id === id)
        if (!session) return
        newSession(protocolLabel(session.settings.protocol))
        loadAudit(id)
        const hostless=session.settings.protocol==="serial"?session.settings.device:session.settings.protocol==="wsl"?session.settings.distribution:session.settings.protocol==="shell"?session.settings.program:session.settings.protocol==="browser"?session.settings.url:session.settings.protocol==="file"?session.settings.folder:null
        const through = session.settings.protocol === "rdp" ? (session.settings.options || {}).ssh_gateway : session.settings.protocol === "database" ? session.settings.tunnel : ""
        goneGateway = through && !sessions.some(s => s.id === through && s.settings.protocol === "ssh") ? through : ""
        goneVpn = session.vpn || ""; refreshVpnChoices()
        editingId = id; sessionName.text = session.name; host.text = hostless===null ? session.host : (hostless||"")
        port.text = session.port.toString(); username.text = session.settings.username || ""
        shellFolder.text = session.settings.folder || ""
        vncViewOnly.checked=session.settings.view_only===true;vncPointer.currentIndex=1+configurationDialog.vncPointers.findIndex(p=>p.id===session.settings.pointer);vncClipboard.checked=session.settings.clipboard===true
        browserKeep.checked=session.settings.keep_signins===true
        browserHistory.checked=typeof session.settings.keep_history==="boolean"?session.settings.keep_history:browserKeep.checked
        browserIdentity.currentIndex=Math.max(0,root.browserIdentities.indexOf(session.settings.identity || ""))
        refreshBrowserChoices(session.settings.chrome===true?chromeTabKey:session.settings.firefox===true?firefoxTabKey:session.settings.open_in || "");browserUsual.checked=session.settings.usual_profile===true
        if(["ftp","vnc","telnet","s3","rdp","browser"].includes(session.settings.protocol)){const p=session.settings.proxy||null;proxyKind.currentIndex=p?Math.max(0,root.proxyKinds.indexOf(p.kind)):0;proxyHost.text=p?p.host:"";proxyPort.text=p?String(p.port):"";proxyUser.text=p?(p.username||""):""}
        if(session.settings.protocol==="database"){const v=session.settings;dbEngine.currentIndex=Math.max(0,root.dbEngines.findIndex(e=>e.id===v.engine));username.text=v.username||"";specifyUsername.checked=!!v.username;dbDatabase.text=v.database||"";dbSecurity.currentIndex=Math.max(0,root.dbSecurities.indexOf(v.tls||"prefer"));dbRemember.checked=v.remember_password===true;dbReadOnly.checked=v.read_only===true;dbProduction.checked=v.production===true;dbAuth.currentIndex=Math.max(0,root.dbAuths.indexOf(v.auth||""));dbTunnel.currentIndex=Math.max(0,root.dbTunnels.findIndex(t=>t.id===(v.tunnel||"")))}
        if(session.settings.protocol==="s3"){username.text=session.settings.access_key||"";specifyUsername.checked=true;s3Bucket.text=session.settings.bucket||"";s3Region.text=session.settings.region||"us-east-1";s3Http.checked=session.settings.http===true;s3Remember.checked=session.settings.remember_secret===true;s3Token.checked=session.settings.session_token===true}
        if(session.settings.protocol==="ftp"){ftpSecurity.currentIndex=Math.max(0,ftpSecurities.indexOf(session.settings.security));ftpActive.checked=session.settings.active===true}
        if(session.settings.protocol==="serial"){
            serialBaud.editText=String(session.settings.baud);serialData.currentIndex=serialData.model.indexOf(String(session.settings.data_bits));serialParity.currentIndex=serialParity.model.indexOf(session.settings.parity);serialStop.currentIndex=serialStop.model.indexOf(String(session.settings.stop_bits));serialFlow.currentIndex=serialFlow.model.indexOf(session.settings.flow)
            const input=session.settings.input || {}
            serialEcho.checked=input.local_echo===true
            serialEnding.currentIndex=Math.max(0,serialEndings.indexOf(input.line_ending))
        }
        identityFile.text = session.settings.identity_file || ""
        sessionFolder.text = session.folder
        specifyUsername.checked = username.text.length > 0
        usePrivateKey.checked = identityFile.text.length > 0
        inheritSessionFont.checked = (session.terminal || {}).inherit_font_size === true
        sessionFont.value = inheritSessionFont.checked ? root.preferences.font_size : ((session.terminal || {}).font_size || 14)
        sessionScheme.currentIndex = Math.max(0, sessionSchemes.findIndex(s => s.id === ((session.terminal && session.terminal.color_scheme) || "")))
        { const own = session.terminal && session.terminal.highlight_sets; sessionHighlight.currentIndex = own ? 1 : 0; sessionHighlightChosen = own ? own.slice() : root.highlightSets.filter(s => s.on).map(s => s.id) }
        sessionStartup.currentIndex = Math.max(0, root.workspaceData.macros.findIndex(m => m.id === ((session.terminal && session.terminal.startup_macro) || "")) + 1)
        autoReconnect.checked=(session.reconnect || {}).enabled !== false;retryDelay.value=(session.reconnect || {}).delay_seconds || 5;retryLimit.value=(session.reconnect || {}).max_attempts || 0
        const options = session.settings.options || {}
        compression.checked = options.compression === true
        keepalive.value = options.server_alive_interval || 15; keepaliveOn.checked = options.keepalive_off !== true
        connectTimeout.value = options.connect_timeout || 0
        { const p=options.proxy || session.settings.proxy || null; proxyKind.currentIndex=p?Math.max(0,root.proxyKinds.indexOf(p.kind)):0; proxyHost.text=p?p.host:""; proxyPort.text=p?String(p.port):""; proxyUser.text=p?(p.username || ""):""; root.refreshIdentities(); sessionIdentity.currentIndex=Math.max(0,root.identities.findIndex(i=>i.id===options.identity)+1) }
        sessionVpn.currentIndex = session.vpn ? root.vpnChoices.findIndex(v=>v.id===session.vpn)+1 : 0
        jumpHost.text = options.jump_host || ""; remoteCommand.text = options.command || session.settings.command || ""
        forwardX11.checked = options.forward_x11 === true; forwardAgent.checked = options.forward_agent === true
        rdpSave.currentIndex=session.settings.save_credentials===true ? 1 : session.settings.save_credentials===false ? 2 : 0
        rdpDomain.text = session.settings.domain || ""; rdpShare.text = session.settings.shared_folder || ""; rdpFiles.checked = session.settings.file_helper === true; rdpScreens.checked = session.settings.all_screens === true; rdpScale.currentIndex = Math.max(0, root.rdpScales.indexOf(session.settings.remote_scale || 0)); rdpKeyboard.currentIndex = Math.max(0, root.rdpLayouts.findIndex(l => l.id === (session.settings.keyboard_layout || "")));
        { const d = session.settings.devices || {}; rdpSound.currentIndex = Math.max(0, ["local","remote","off"].indexOf(d.audio || "local")); rdpMicrophone.checked = d.microphone === true; rdpPrinters.checked = d.printers === true; rdpCards.checked = d.smart_cards === true } rdpClipboard.checked = session.settings.clipboard !== false; rdpDynamic.checked = session.settings.dynamic_resolution !== false
        { const d = session.settings.devices || {}; rdpPorts.checked = d.ports === true; rdpDrives.checked = d.drives === true }
        root.loadRdpOptions(session.settings.options || {})
    }
    // The RDP choices into the dialog, and back out of it as the session saves them.
    function loadRdpOptions(o) {
        rdpAdmin.checked=o.admin_console===true; rdpProgram.text=o.start_program || ""; rdpProgramFolder.text=o.start_folder || ""
        rdpOwnSize=o.resolution && !rdpUsualSizes.some(s=>s.length && s[0]===o.resolution[0] && s[1]===o.resolution[1])?o.resolution:null
        rdpServerCheck.currentIndex=o.server_check==="refuse"?1:0; rdpKeys.currentIndex=Math.max(0,["fullscreen","remote","local"].indexOf(o.key_combinations || "fullscreen"))
        rdpSize.currentIndex=o.resolution ? Math.max(0,root.rdpSizes.findIndex(s=>s.length && s[0]===o.resolution[0] && s[1]===o.resolution[1])) : 0
        rdpDepth.currentIndex=Math.max(0,root.rdpDepths.indexOf(o.colour_depth || 32))
        rdpWallpaper.checked=o.wallpaper!==false; rdpSmoothing.checked=o.font_smoothing!==false; rdpStyles.checked=o.visual_styles!==false
        rdpDrag.checked=o.window_drag!==false; rdpAnimations.checked=o.animations!==false; rdpComposition.checked=o.composition===true
        rdpSshGateway.currentIndex=o.ssh_gateway ? root.sshGatewayChoices.findIndex(s=>s.id===o.ssh_gateway)+1 : 0; rdpGateway.text=o.rd_gateway || ""
    }
    function rdpOptions() {
        const gateway=rdpSshGateway.currentIndex>0 ? root.sshGatewayChoices[rdpSshGateway.currentIndex-1] : null
        return {admin_console:rdpAdmin.checked,start_program:rdpProgram.text.trim(),start_folder:rdpProgram.text.trim().length?rdpProgramFolder.text.trim():"",
            server_check:["warn","refuse"][rdpServerCheck.currentIndex],key_combinations:["fullscreen","remote","local"][rdpKeys.currentIndex],
            resolution:root.rdpSizes[rdpSize.currentIndex].length?root.rdpSizes[rdpSize.currentIndex]:null,colour_depth:root.rdpDepths[rdpDepth.currentIndex],
            wallpaper:rdpWallpaper.checked,font_smoothing:rdpSmoothing.checked,visual_styles:rdpStyles.checked,window_drag:rdpDrag.checked,animations:rdpAnimations.checked,composition:rdpComposition.checked,
            ssh_gateway:gateway?gateway.id:"",rd_gateway:rdpGateway.text.trim()}
    }
    function localTerminal() {
        const terminal = manager.open_terminal("")
        if (terminal.length) {
            activeTab = terminal; activeName = "Local terminal"; filePane = false
            activateTab(terminal)
            terminalText.forceActiveFocus()
        }
    }
    // With the last tab gone there are no files to browse, so the sidebar goes back to the sessions.
    Connections {
        target: root.workspace
        function onAllTabsChanged() {
            if (root.isPrimary && root.workspace.allTabs.length === 0 && root.sidebarPage === "files") { root.sidebarPage = "sessions"; root.filePane = false }
        }
    }
    function closeTab(id) {
        if (manager.recording_target === id) stopRecording()
        manager.close_terminal(id)
        if (activeTab === id) {
            activeTab = ""; activeName = ""
            const next = nextActiveTab()
            if (next.length) activateTab(next)
        }
        if(workspace.allTabs.length === 0 && root.preferences.close_last_tab_exits) root.close()
    }
    function pasteClipboard() {
        if (!activeTab || root.embeddedDesktop) return
        pasteBuffer.clear(); pasteBuffer.paste()
        // Lines reaching several terminals always ask, whatever the single-terminal preference says.
        if ((root.preferences.warn_multiline_paste || workspace.multiExecReaches(root.activeTab)) && /[\r\n]/.test(pasteBuffer.text)) {pasteDialog.target=root.activeTab;pasteDialog.open()}
        else if (pasteBuffer.text.length) {
            workspace.sendInput(root.activeTab, pasteBuffer.text, true)
            pasteBuffer.clear(); terminalText.forceActiveFocus()
        }
    }
    function saveConnection(connectNow, allowDuplicate) {
        if (protocol.currentText === "SSH" && usePrivateKey.checked && !identityFile.text.trim().length) {
            root.formError = "Choose a private key file, or clear Use private key."
            advancedTabs.currentIndex = 0; return
        }
        const terminal = protocol.currentText !== "RDP" && inheritSessionFont.checked
            ? {inherit_font_size:true} : {font_size:sessionFont.value}
        const scheme = sessionSchemes[sessionScheme.currentIndex].id
        if(scheme) terminal.color_scheme = scheme
        if(sessionHighlight.currentIndex === 1) terminal.highlight_sets = sessionHighlightChosen.filter(id => root.highlightSets.some(s => s.id === id))
        const macro = root.workspaceData.macros[sessionStartup.currentIndex-1]
        if(macro) terminal.startup_macro = macro.id
        const serial = protocol.currentText==="Serial" ? {
            baud:parseInt(serialBaud.editText)||0,data_bits:parseInt(serialData.currentText),
            parity:serialParity.currentText,stop_bits:parseInt(serialStop.currentText),flow:serialFlow.currentText,
            input:{local_echo:serialEcho.checked,line_ending:serialEndings[serialEnding.currentIndex]}
        } : null
        const details = JSON.stringify({id: editingId, identity_file: usePrivateKey.checked ? identityFile.text : "", folder:sessionFolder.text,
            vpn:root.networkForm && sessionVpn.currentIndex>0 && root.vpnChoices[sessionVpn.currentIndex-1] ? root.vpnChoices[sessionVpn.currentIndex-1].id : "",
            ssh_options:{identity:sessionIdentity.currentIndex>0?root.identities[sessionIdentity.currentIndex-1].id:"",proxy:proxyKind.currentIndex>0?{kind:root.proxyKinds[proxyKind.currentIndex],host:proxyHost.text.trim(),port:parseInt(proxyPort.text)||0,username:proxyUser.text.trim()}:null,compression:compression.checked, server_alive_interval:keepalive.value===15?0:keepalive.value, keepalive_off:!keepaliveOn.checked, connect_timeout:connectTimeout.value,jump_host:jumpHost.text.trim(),forward_x11:forwardX11.checked,forward_agent:forwardAgent.checked,command:remoteCommand.text},
            browser_keep_signins:browserKeep.checked,browser_keep_history:browserHistory.checked,browser_open_in:root.browserOutside?root.browserChoice:"",browser_chrome:root.browserChoice===root.chromeTabKey,browser_firefox:root.browserChoice===root.firefoxTabKey,browser_usual_profile:browserUsual.checked,browser_identity:root.browserOwn?root.browserIdentities[browserIdentity.currentIndex]:"",vnc_view_only:vncViewOnly.checked,vnc_clipboard:vncClipboard.checked,vnc_pointer:vncPointer.currentIndex>0?configurationDialog.vncPointers[vncPointer.currentIndex-1].id:"",ftp_security:ftpSecurities[ftpSecurity.currentIndex],ftp_active:ftpActive.checked,s3_bucket:s3Bucket.text,s3_region:s3Region.text,s3_http:s3Http.checked,s3_remember:s3Remember.checked,s3_token:s3Token.checked,db_engine:root.dbEngines[dbEngine.currentIndex].id,db_database:dbDatabase.text,db_tls:root.dbSecurities[dbSecurity.currentIndex]==="prefer"?"":root.dbSecurities[dbSecurity.currentIndex],db_remember:dbRemember.checked,db_read_only:dbReadOnly.checked,db_production:dbProduction.checked,db_auth:root.dbEngines[dbEngine.currentIndex].id==="sqlserver"?root.dbAuths[dbAuth.currentIndex]:"",db_tunnel:root.dbEngines[dbEngine.currentIndex].id==="sqlite"?"":(root.dbTunnels[dbTunnel.currentIndex] || {id:""}).id,rsh_command:remoteCommand.text,shell_folder:shellFolder.text,serial:serial,rdp_domain:rdpDomain.text,rdp_clipboard:rdpClipboard.checked,rdp_shared_folder:rdpShare.text,rdp_file_helper:rdpFiles.checked,rdp_all_screens:rdpScreens.checked,rdp_remote_scale:root.rdpScales[rdpScale.currentIndex],rdp_keyboard_layout:root.rdpLayouts[rdpKeyboard.currentIndex].id,rdp_devices:{audio:["local","remote","off"][rdpSound.currentIndex],microphone:rdpMicrophone.checked,printers:rdpPrinters.checked,smart_cards:rdpCards.checked,ports:rdpPorts.checked,drives:rdpDrives.checked},rdp_options:protocol.currentText==="RDP"?root.rdpOptions():null,rdp_dynamic_resolution:rdpDynamic.checked,rdp_credential_policy:["default","save","never"][rdpSave.currentIndex],
            terminal:terminal,reconnect:root.directForm ? undefined : {enabled:autoReconnect.checked,delay_seconds:retryDelay.value,max_attempts:retryLimit.value},
                allow_duplicate:allowDuplicate===true})
        if (manager.save_session(sessionName.text || host.text || protocol.currentText, host.text.trim(), parseInt(port.text) || 0, specifyUsername.checked ? username.text : "", protocol.currentText, details)) {
            selectedId = editingId || sessions[sessions.length - 1].id
            const audited = root.action("audit_set",{id:selectedId,choice:{connections:auditConnections.checked,transcript:auditTranscript.checked,files:auditFiles.checked,agents:auditAgents.checked,keep_days:auditDays.value}})
            if (!audited.ok) { root.formError = audited.error; return }
            sessionDialog.close()
            if (connectNow) connectSession(selectedId)
        } else {
            const same = root.action("last_duplicate")
            if (same.ok && same.value) {
                root.duplicateId = same.value.id; root.duplicateName = same.value.name
                root.pendingConnectNow = connectNow === true; root.formError = ""
                duplicateQuestion.open()
            } else root.formError = manager.notice
        }
    }
    function quickConnection() {
        const value = quickConnect.text.trim()
        const saved = sessions.find(s => s.name.toLowerCase() === value.toLowerCase())
        if (saved) { connectSession(saved.id); return }
        if (/^https?:\/\//i.test(value)) { newSession("Browser"); host.text = value; return }
        newSession("SSH")
        const at = value.lastIndexOf("@")
        username.text = at >= 0 ? value.substring(0, at) : root.preferences.ssh_default_username
        specifyUsername.checked = username.text.length > 0
        const endpoint = at >= 0 ? value.substring(at + 1) : value
        const parts = endpoint.split(":")
        const bracket = endpoint.match(/^\[([^\]]+)\](?::([0-9]+))?$/)
        host.text = bracket ? bracket[1] : parts.length === 2 ? parts[0] : endpoint
        if (bracket && bracket[2]) port.text = bracket[2]
        else if (parts.length === 2) port.text = parts[1]
    }

    Shortcut { sequence:"Ctrl+Shift+P"; onActivated:root.configure(0) }
    Shortcut { id:lockShortcut; objectName:"lockShortcut"; sequence:root.shortcuts.lock || ""; enabled:!!root.shortcuts.lock; context:Qt.ApplicationShortcut; onActivated:root.lockLinXTerm() }
    Shortcut { objectName:"nextWorkspaceShortcut"; sequence:root.shortcuts.next_workspace || ""; enabled:!!root.shortcuts.next_workspace; context:Qt.ApplicationShortcut; onActivated:root.cycleWorkspace(1) }
    Shortcut { objectName:"previousWorkspaceShortcut"; sequence:root.shortcuts.previous_workspace || ""; enabled:!!root.shortcuts.previous_workspace; context:Qt.ApplicationShortcut; onActivated:root.cycleWorkspace(-1) }
    // Each workspace's own shortcut brings its window to the front, opening it if need be.
    Instantiator { model:root.workspaceList
        delegate:Shortcut { required property var modelData; sequence:modelData.hotkey || ""; enabled:!!modelData.hotkey && !modelData.current; context:Qt.ApplicationShortcut; onActivated:root.switchWorkspace(modelData.id) } }
    // Another workspace opens in a LinXTerm of its own, or is brought up if it is open.
    // Sessions copied or moved to another workspace: those chosen, the one the menu
    // is on, or a folder with its subfolders.
    function sendToWorkspace(target,moving,folder){
        const ids=folder?[]:(root.chosenIds.length>1?root.chosenIds:[root.selectedId])
        const r=root.action("workspaces_send",folder?{target:target,move:moving,folder:folder}:{target:target,move:moving,ids:ids})
        manager.notice=r.ok?r.value.message:r.error
        if(r.ok && moving){root.selectedIds=[];root.selectedId=""}
        return r
    }
    // In a window of its own (and one hidden in a window comes out into one of its own).
    function openWorkspace(id){const r=root.action("workspaces_open",{id:id});manager.notice=r.ok?r.value.message:r.error;return r}
    function lockLinXTerm(){const r=workspace.lockNow();if(!r.ok){manager.notice=r.error;root.configure(7)}return r}
    menuBar: MenuBar {
        id: applicationMenu
        visible:root.preferences.menu_visible && !root.fullscreen
        height: visible ? AppStyle.Density.menuHeight : 0
        implicitHeight: visible ? AppStyle.Density.menuHeight : 0
        topPadding: 0; bottomPadding: 0
        clip: true
        delegate: MenuBarItem {
            id: menuEntry
            implicitHeight: AppStyle.Density.menuHeight; height: AppStyle.Density.menuHeight
            hoverEnabled: true
            leftPadding: 10; rightPadding: 10; topPadding: 0; bottomPadding: 0
            contentItem: UiText {
                text: menuEntry.text; font: root.font; color: root.ink
                verticalAlignment: Text.AlignVCenter
            }
            background: Rectangle {
                color: menuEntry.hovered || menuEntry.highlighted || menuEntry.down ? AppStyle.Theme.color("#363636") : "transparent"
            }
        }
        background: Rectangle { color: AppStyle.Theme.color("#151515") }
        IconMenu {
            id:terminalActionsMenu; title: "Terminal"
            IconAction { symbol:"terminal"; text:"Start local terminal"; shortcut: "Ctrl+Shift+T"; onTriggered: root.localTerminal() }
            IconAction { symbol:"copy"; text:"Copy selection"; shortcut: "Ctrl+Shift+C"; enabled: root.activeTab !== "" && !root.embeddedDesktop; onTriggered: root.focusedPane.copySelection() }
            IconAction { symbol:"paste"; text:"Paste…"; shortcut: "Ctrl+Shift+V"; enabled: root.activeTab !== "" && !root.embeddedDesktop; onTriggered: root.pasteClipboard() }
            IconAction { symbol:"find"; text:"Find in visible output…"; shortcut:"Ctrl+Shift+F"; enabled:root.activeTab !== "" && !root.embeddedDesktop; onTriggered:{ root.findVisible = true; findText.forceActiveFocus() } }
            IconAction { symbol:"find"; text:"Find next"; shortcut:"F3"; enabled:root.findVisible && root.activeTab !== "" && !root.embeddedDesktop && findText.text.length > 0; onTriggered:root.findNext() }
            IconAction { symbol:"save"; text:"Save terminal text…"; enabled:root.activeTab !== "" && !root.embeddedDesktop; onTriggered:textExportDialog.open() }
            IconAction { symbol:"save"; text:root.activeLog ? "Stop logging" : "Start logging to a file…"; enabled:root.activeTab !== "" && !root.embeddedDesktop; onTriggered:root.toggleLogging() }
            IconAction { id:serialBreakAction; symbol:"serial"; text:"Send serial BREAK"; enabled:root.serialTab && !root.frame.ended; onTriggered:root.action("serial_break",{id:root.activeTab}) }
            MenuSeparator {}
            IconAction { symbol:"multiexec"; text:root.workspace.multiExecOn?"Stop MultiExec":"Start MultiExec"; onTriggered:root.toggleMultiExec() }
            MenuSeparator {}
            IconAction { symbol:"rename"; text:"Set tab title…"; enabled:root.activeTab !== ""; onTriggered:root.prompt("rename_tab") }
            IconAction { symbol:"duplicate"; text:"Duplicate current tab"; enabled:root.activeTab !== ""; onTriggered:root.activateResult(root.action("duplicate_tab",{id:root.activeTab})) }
            IconAction { symbol:"reconnect"; text:"Reconnect current tab…"; enabled:root.activeTab !== ""; onTriggered:reconnectDialog.open() }
            IconAction { symbol:"close"; text:"Close terminal…"; shortcut: "Ctrl+Shift+W"; enabled: root.activeTab !== ""; onTriggered: root.requestCloseTab() }
            IconAction { objectName:"lockAction"; symbol:"key"; text:"Lock LinXTerm"; shortcut:root.shortcuts.lock || ""; onTriggered: root.lockLinXTerm() }
            IconAction { symbol:"exit"; text:"Exit"; onTriggered: root.close() }
        }
        IconMenu {
            title: "Sessions"
            IconAction { symbol:"session"; text:"New session…"; shortcut: "Ctrl+Shift+N"; onTriggered: root.newSession("SSH") }
            IconAction { symbol:"connect"; text:"Connect selected session"; enabled: root.selectedId !== ""; onTriggered: root.connectSession(root.selectedId) }
            IconAction { symbol:"edit"; text:"Edit selected session…"; enabled: root.selectedId !== ""; onTriggered: root.editSession(root.selectedId) }
            IconAction { symbol:"rename"; text:"Rename session…"; enabled:root.selectedId !== ""; onTriggered:root.prompt("rename_session") }
            IconAction { symbol:"duplicate"; text:"Duplicate session"; enabled:root.selectedId !== ""; onTriggered:{ const result = root.action("duplicate_session",{id:root.selectedId}); if (result.ok) root.selectedId = result.value } }
            IconAction { symbol:"delete"; text:"Remove saved session…"; enabled: root.selectedId !== ""; onTriggered: removeDialog.open() }
            IconAction { symbol:"find"; text:"Find duplicate sessions…"; enabled:root.sessions.length > 1; onTriggered:duplicateSessions.show() }
            MenuSeparator {}
            IconAction { symbol:"close"; text:"Close all tabs…"; enabled:workspace.allTabs.length>0; onTriggered:root.requestCloseAll() }
            MenuSeparator {}
            IconAction { objectName:"shareTabAction"; symbol:"link"; text:"Share this tab…"; enabled:root.shareableTab; onTriggered:root.openShareDialog() }
            IconAction { objectName:"joinTabAction"; symbol:"connect"; text:"Join a shared tab…"; onTriggered:joinTabDialog.open() }
            IconAction { objectName:"sharedListsAction"; symbol:"refresh"; text:"Read shared session lists again"; enabled:(root.preferences.shared_sessions || []).length>0; onTriggered:{const r=root.action("shared_lists",{reload:true});if(r.ok){const bad=r.value.lists.filter(l=>l.error);manager.notice=bad.length?bad.map(l=>l.name+": "+l.error).join(" "):r.value.sessions+" shared sessions read."}} }
            MenuSeparator {}
            IconAction { symbol:"import"; text:"Import from OpenSSH, PuTTY, MobaXterm, WinSCP or FileZilla…"; onTriggered:foreignImportDialog.open() }
            IconAction { symbol:"key"; text:"Import MobaXterm passwords…"; onTriggered:passwordFileDialog.open() }
            IconAction { symbol:"import"; text:"Import LinXTerm sessions…"; onTriggered:root.importSessions("") }
            IconAction { symbol:"export"; text:"Export all sessions…"; enabled:root.sessions.length > 0; onTriggered:root.exportSessions("",[],"") }
            MenuSeparator {}
            IconMenu { id:workspacesMenu; title:"Workspaces"
                onAboutToShow:root.refreshWorkspaces()
                Instantiator { model:root.workspaceList
                    delegate:IconMenuItem { required property var modelData; text:root.workspaceLabel(modelData); icon.source:root.colourSwatch(modelData.colour); enabled:!modelData.current; onTriggered:root.switchWorkspace(modelData.id) }
                    onObjectAdded:function(index,object){workspacesMenu.insertItem(index,object)}
                    onObjectRemoved:function(index,object){workspacesMenu.removeItem(object)} }
                MenuSeparator {}
                IconMenu { id:workspacesWindowMenu; objectName:"openWorkspaceWindow"; title:"Open in a new window"; enabled:root.workspaceList.length>1
                    Instantiator { model:root.workspaceList.filter(w=>!w.current)
                        delegate:IconMenuItem { required property var modelData; text:root.workspaceLabel(modelData); icon.source:root.colourSwatch(modelData.colour); onTriggered:root.openWorkspace(modelData.id) }
                        onObjectAdded:function(index,object){workspacesWindowMenu.insertItem(index,object)}
                        onObjectRemoved:function(index,object){workspacesWindowMenu.removeItem(object)} } }
                IconMenuItem { objectName:"newWorkspace"; symbol:"add"; text:"New workspace…"; onTriggered:workspacesDialog.show(true) }
                IconMenuItem { symbol:"settings"; text:"Manage workspaces…"; onTriggered:workspacesDialog.show(false) }
            }
        }
        IconMenu {
            title: "View"
            IconAction { symbol:"sidebar"; text:"Show sidebar"; checkable: true; checked: root.sidebarVisible; onTriggered: root.sidebarVisible = checked }
            IconAction { symbol:"pin"; text:"Auto-hide sidebar"; checkable: true; checked: root.sidebarAutohide; onTriggered: root.setSidebarAutohide(checked) }
            IconAction { symbol:"split"; text:"Layouts…"; enabled:root.isPrimary; onTriggered:layoutsDialog.open() }
            IconMenu {
                title:"Split terminals"
                IconMenuItem {action:splitSingle}
                IconMenuItem {action:splitSide}
                IconMenuItem {action:splitStacked}
                IconMenuItem {action:splitGrid}
            }
            IconAction { symbol:"zoom-in"; text:"Larger terminal text"; onTriggered: root.setTabFontSize(Math.min(28, root.terminalFontSize + 1)) }
            IconAction { symbol:"zoom-out"; text:"Smaller terminal text"; onTriggered: root.setTabFontSize(Math.max(9, root.terminalFontSize - 1)) }
            IconAction { symbol:"home"; text:"Home"; onTriggered: { root.activeTab = ""; root.activeName = "" } }
            IconAction { symbol:"fullscreen"; text:"Fullscreen"; shortcut:"F11"; checkable:true; checked:root.visibility === Window.FullScreen; onTriggered:root.toggleFullscreen() }
            IconAction { symbol:"captions"; text:"Show toolbar captions"; checkable:true; checked:root.preferences.toolbar_captions; onTriggered:root.action("preferences",Object.assign({},root.preferences,{toolbar_captions:checked})) }
        }
        IconMenu { title: "X server"; onAboutToShow: root.refreshXServer()
            IconAction { symbol:"play"; text:root.xServer.running?"X server running: "+root.xServer.running.name:"Start X server"; enabled:!root.xServer.running; onTriggered:root.startXServer() }
            IconAction { symbol:"stop"; text:"Stop X server"; enabled:!!root.xServer.running; onTriggered:root.stopXServer() }
            MenuSeparator {}
            IconAction { symbol:"help"; text:"About the X server…"; onTriggered:{root.refreshXServer();xServerDialog.open()} }
        }
        IconMenu { title: "Tools"
            IconAction { symbol:"tools"; text:"Show toolbox"; onTriggered:root.showPane("tools") }
            MenuSeparator {}
            IconAction { symbol:"system"; text:"System information"; onTriggered:root.activateResult(root.action("tool",{id:"hardware"})) }
            IconAction { symbol:"processes"; text:"List running processes"; onTriggered:root.activateResult(root.action("tool",{id:"processes"})) }
            IconAction { symbol:"ports"; text:"List open network ports"; onTriggered:root.activateResult(root.action("tool",{id:"ports"})) }
            IconAction { symbol:"network"; text:"Network information"; onTriggered:root.activateResult(root.action("tool",{id:"network"})) }
            IconAction { symbol:"key"; text:"SSH key generator"; onTriggered:root.activateResult(root.action("tool",{id:"keygen"})) }
            IconAction { symbol:"ascii"; text:"ASCII table"; onTriggered:asciiDialog.open() }
            MenuSeparator {}
            IconAction { symbol:"chart"; text:"Reports and alerts…"; onTriggered:reportsDialog.open() }
            IconAction { symbol:"vpn"; text:"VPN connections…"; onTriggered:vpnDialog.open() }
            MenuSeparator {}
            IconMenu { id:funMenu; objectName:"FunMenu"; title:"Fun mode"
                property var today:new Date()
                onAboutToShow: today=root.funDate()
                IconAction { symbol:"play"; text:root.funData.settings.enabled ? "Turn off Fun mode" : "Turn on Fun mode…"; onTriggered:root.funData.settings.enabled ? root.funSet({enabled:false}) : root.funTurnOn() }
                MenuSeparator {}
                IconAction { symbol:"help"; text:"Surprise me"; enabled:root.funData.settings.enabled===true; onTriggered:root.funStart("random",true) }
                Instantiator { id:funItems; model:root.funData.effects.filter(e=>e.id!=="jokes" && root.funAvailable(e,funMenu.today))
                    delegate:IconMenuItem { required property var modelData; text:modelData.name; enabled:root.funData.settings.enabled===true && !(root.funData.settings.disabled || []).includes(modelData.id); onTriggered:root.funStart(modelData.id,true) }
                    onObjectAdded:function(index,object) { funMenu.insertItem(3+index,object) }
                    onObjectRemoved:function(index,object) { funMenu.removeItem(object) } }
                IconMenu {
                    id:jokeMenu
                    title:"IT jokes"
                    enabled:root.funData.settings.enabled===true && !(root.funData.settings.disabled || []).includes("jokes")
                    IconAction { symbol:"help"; text:"Surprise me"; onTriggered:root.funStart("jokes",true) }
                    MenuSeparator {}
                    Instantiator {
                        model:root.funData.jokes
                        delegate:IconMenuItem {
                            required property var modelData
                            text:modelData.word
                            onTriggered:root.funStart("jokes",true,modelData.word)
                        }
                        onObjectAdded:function(index,object){jokeMenu.insertItem(2+index,object)}
                        onObjectRemoved:function(index,object){jokeMenu.removeItem(object)}
                    }
                }
                MenuSeparator {}
                IconAction { symbol:"settings"; text:"Fun mode settings…"; onTriggered:funSettings.open() }
            }
        }
        IconMenu { title: "Settings"
            IconAction { symbol:"connect"; text:"Agent access…"; onTriggered:agentAccess.open() }
            IconAction { symbol:"settings"; text:"Configuration…"; onTriggered:root.configure(0) }
            IconAction { symbol:"import"; text:"Import configuration…"; onTriggered:configurationImportDialog.open() }
            IconAction { symbol:"export"; text:"Export configuration…"; onTriggered:configurationExportDialog.open() }
            IconAction { symbol:"palette"; text:"Terminal preferences…"; onTriggered:root.configure(1) }
            IconAction { symbol:"find"; text:"Terminal highlighting…"; onTriggered:highlightDialog.open() }
            IconAction { symbol:"play"; text:"Fun mode…"; onTriggered:funSettings.open() }
            MenuSeparator {}
            IconAction { symbol:"import"; text:"Import from OpenSSH, PuTTY, MobaXterm, WinSCP or FileZilla…"; onTriggered:foreignImportDialog.open() }
            IconAction { symbol:"key"; text:"Import MobaXterm passwords…"; onTriggered:passwordFileDialog.open() }
            IconAction { symbol:"import"; text:"Import LinXTerm sessions…"; onTriggered:root.importSessions("") }
            IconAction { symbol:"export"; text:"Export all sessions…"; enabled:root.sessions.length > 0; onTriggered:root.exportSessions("",[],"") }
        }
        IconMenu { title: "Macros"
            IconAction { symbol:"macro"; text:"Show saved macros"; onTriggered:root.showPane("macros") }
            IconAction { symbol:manager.recording_target.length ? "stop" : "record"; text:manager.recording_target.length ? "Stop recording macro" : "Record new terminal macro"; enabled:root.activeTab !== "" && !root.embeddedRdp && !manager.playing_target.length; onTriggered:manager.recording_target.length ? root.stopRecording() : root.startRecording() }
            IconAction { symbol:"add"; text:"New macro…"; onTriggered:macroEditor.edit({id:"",name:"New macro",hotkey:"",steps:[]}) }
            IconAction { symbol:"stop"; text:"Stop playback"; enabled:manager.playing_target.length > 0; onTriggered:root.action("macro_cancel") }
            IconAction { symbol:"export"; text:"Export macros…"; enabled:root.workspaceData.macros.length > 0; onTriggered:macroExportDialog.open() }
            IconAction { symbol:"import"; text:"Import macros…"; onTriggered:macroImportDialog.open() }
            MenuSeparator {}
            IconMenu { id:savedMacrosMenu; title:"Saved macros"
                Instantiator { model:root.workspaceData.macros
                    delegate:IconMenuItem { id:savedMacroItem; symbol:"macro"; required property var modelData; contentItem:Row { spacing:7; AppIcon { name:"macro"; width:16; height:16; anchors.verticalCenter:parent.verticalCenter; enabled:savedMacroItem.enabled } PlainLabel { text:savedMacroItem.text; color:savedMacroItem.enabled ? root.ink : AppStyle.Theme.color("#777777"); anchors.verticalCenter:parent.verticalCenter } } text:modelData.name; enabled:root.activeTab !== "" && !manager.recording_target.length && !manager.playing_target.length; onTriggered:root.runMacro(modelData.id) }
                    onObjectAdded:function(index,object) { savedMacrosMenu.insertItem(index,object) }
                    onObjectRemoved:function(index,object) { savedMacrosMenu.removeItem(object) }
                }
            }
        }
        IconMenu {
            title: "Help"
            IconAction { symbol:"help"; text:"About LinXTerm…"; onTriggered: aboutDialog.open() }
            IconAction { symbol:"view"; text:"Full feature roadmap…"; onTriggered: roadmapDialog.open() }
            IconAction { objectName:"checkUpdatesAction"; symbol:"refresh"; text:"Check for updates…"; onTriggered: updatesDialog.open() }
            MenuSeparator {}
            IconAction { objectName:"recordTraceAction"; symbol:"record"; text:workspace.tracing ? "Trace recording: stop and save…" : "Record a trace to report a problem…"; onTriggered: traceDialog.open() }
            IconAction { symbol:"globe"; text:"Report a problem…"; onTriggered: {const r=root.action("trace_report",{});if(r.ok)Qt.openUrlExternally(r.value)} }
        }
    }

    // What a theme's glass blurs behind menus and dialogs: the window's content, never its popups.
    readonly property Item glassSource: workspaceLayout
    // Tooltips share one instance, which takes the theme's corners and border.
    Item {
        Component.onCompleted:{
            const tip=ToolTip.toolTip
            if(tip && tip.contentItem)tip.contentItem.textFormat=Text.PlainText
            if(tip && tip.background && tip.background.radius!==undefined){
                tip.background.radius=Qt.binding(()=>AppStyle.Theme.radius("tooltip",0))
                if(tip.background.border)tip.background.border.width=Qt.binding(()=>AppStyle.Theme.borderWidth)
            }
        }
    }
    // A theme's own font for the interface, while no interface font is chosen.
    Binding { target: AppStyle.Typography; property: "themeFamily"; value: AppStyle.Theme.fontFamily }
    // A theme's terminal colours, while the default terminal colour scheme is in use.
    readonly property bool themeTerminal: !!AppStyle.Theme.custom && !!AppStyle.Theme.custom.terminal && (preferences.color_scheme || "linxterm") === "linxterm" && !(preferences.palette && preferences.palette.length)
    readonly property color terminalBackground: themeTerminal && AppStyle.Theme.custom.terminal.background ? AppStyle.Theme.custom.terminal.background : (preferences.background || "#101010")
    readonly property color terminalCursor: themeTerminal && AppStyle.Theme.custom.terminal.cursor ? AppStyle.Theme.custom.terminal.cursor : themeTerminal && AppStyle.Theme.custom.terminal.foreground ? AppStyle.Theme.custom.terminal.foreground : (preferences.foreground || "#dedede")
    ColumnLayout {
        id: workspaceLayout
        anchors.fill: parent; anchors.topMargin:root.fullscreen && fullscreenChrome.pinned ? fullscreenChrome.barHeight : root.fullscreenEdge; spacing: 0
        Rectangle {
            id: mainToolbar
            visible:root.preferences.toolbar_visible && !root.fullscreen
            Layout.fillWidth: true; height: root.preferences.toolbar_captions ? AppStyle.Density.toolbarHeight : Math.max(34,AppStyle.Density.height+6); color: AppStyle.Theme.color("#151515"); clip: true
            RowLayout {
                id:toolbarRow
                anchors.fill: parent; anchors.leftMargin: 4; anchors.rightMargin: 4; spacing: 1
                Repeater { id:toolbarButtons; model:root.preferences.toolbar_order
                    delegate:ClassicTool { required property string modelData; objectName:"toolbar-"+modelData; text:configurationDialog.toolNames[modelData] || modelData; symbol:configurationDialog.toolIcon(modelData); hint:configurationDialog.toolHints[modelData] || text; checked:modelData==="multiexec" && root.workspace.multiExecOn; onClicked:root.toolbarAction(modelData) }
                }
                Item { Layout.fillWidth: true }
                ClassicTool {
                    id:riskTool; objectName:"RiskMeterTool"
                    readonly property string level:root.riskStatus.level||"calm"
                    readonly property color shade:AppStyle.Theme.color(({calm:"#5fae6e",warn:"#e6b34a",hold:"#e07a3a",lock:"#d9534f"})[level]||"#5fae6e")
                    text:root.riskStatus.locked?"Locked":root.riskStatus.enabled===false?"Risk off":"Risk "+Math.round(root.riskStatus.meter||0)+"%"
                    symbol:"risk"
                    hint:(root.riskStatus.locked?"This tab is locked by the risk meter: agents can send it nothing until you reset it. ":root.riskStatus.enabled===false?"The risk meter is off. ":"Risk meter for this tab: "+Math.round(root.riskStatus.meter||0)+"%. ")+"Click to see what agents sent, set what the session is for, and change the levels."
                    onClicked:riskDialog.show(root.activeTab,root.activeName)
                    Rectangle {objectName:"RiskMeterMark";width:parent.width-10;height:3;radius:1;anchors.horizontalCenter:parent.horizontalCenter;anchors.bottom:parent.bottom;anchors.bottomMargin:1;color:riskTool.shade;visible:root.riskStatus.enabled!==false
                        opacity:riskTool.level==="calm"?0.55:1.0}
                }
                ClassicTool { objectName:"XServerTool"; text: "X server"; symbol: "xserver"; checkable:true; checked:!!root.xServer.running; hint:root.xServer.running?"X server running ("+root.xServer.running.name+"); click to stop it":"Start an X server for X11 programs"; onClicked:{ if(root.xServer.running)root.stopXServer();else root.startXServer() } }
                ClassicTool { text: "Exit"; symbol: "exit"; hint: "Close LinXTerm"; onClicked: root.close() }
            }
        }

        Rectangle {
            visible:!root.fullscreen && (manager.recording_target.length > 0 || manager.playing_target.length > 0)
            Layout.fillWidth:true; Layout.preferredHeight:36; color:manager.recording_target.length ? AppStyle.Theme.color("#3b2725") : AppStyle.Theme.color("#25343a")
            RowLayout { anchors.fill:parent; anchors.leftMargin:12; anchors.rightMargin:8
                PlainLabel { text:manager.recording_target.length ? manager.macro_status + " (" + (root.terminals.find(t => t.id === manager.recording_target) || {}).name + ")" : manager.macro_status; Layout.fillWidth:true; elide:Text.ElideRight }
                IconButton { symbol:"stop"; text:"STOP"; implicitHeight:AppStyle.Density.height; onClicked:manager.recording_target.length ? root.stopRecording() : root.action("macro_cancel") }
            }
        }

        RowLayout {
            visible:!root.fullscreen
            Layout.fillWidth: true; Layout.preferredHeight:root.navigationRowHeight; Layout.minimumHeight:root.navigationRowHeight; Layout.maximumHeight:root.navigationRowHeight; spacing: 0
            Item {
                Layout.preferredWidth: root.sidebarDocked ? sidebar.width : Math.min(root.sidebarWidth, root.width - 445)
                Layout.minimumWidth: 190; Layout.fillHeight: true
                UiTextField { id: quickConnect; anchors.fill: parent; anchors.topMargin:AppStyle.Typography.size>12?0:1; anchors.bottomMargin:anchors.topMargin; placeholderText: "Quick connect…"; font.pixelSize:AppStyle.Typography.px(13); onAccepted: root.quickConnection(); onTextEdited: root.quickFilter(text); ToolTip.visible: hovered; ToolTip.text: "Saved session name or user@host:port. Typing filters the saved sessions." }
            }
                Rectangle {
                    Layout.fillWidth:true; height:AppStyle.Density.rowHeight; color:AppStyle.Theme.color("#151515")
                    ThemeBackdrop {kind:"tabs";anchors.fill:parent;tint:parent.color}
                    RowLayout {
                        anchors.fill: parent; spacing: 2
                        ClassicTool { text: "Home"; symbol: "home"; compact: true; implicitHeight:AppStyle.Density.height; checked: !root.activeTab; onClicked: { root.activeTab = ""; root.activeName = "" } }
                        Flickable {
                            id:tabStrip
                            Layout.fillWidth: true; Layout.fillHeight: true; clip: true; contentWidth: tabsRow.width
                            Rectangle {objectName:"TabInsertMark";visible:root.tabInsertAt>=0;x:root.tabInsertAt;width:2;height:parent.height;color:AppStyle.Theme.color("#91b8c9");z:3}
                            Row {
                                id: tabsRow; height: parent.height; spacing: 2
                                Repeater {
                                    id:tabRepeater
                                    model: root.terminals
                                    delegate: Rectangle {
                                        required property var modelData
                                        required property int index
                                        id:tabTile
                                        objectName:"LinXTermTab-"+sessionId
                                        readonly property string sessionId:modelData.id
                                        // A tab group shows as one tab, at its first member: the tab worked in, chosen
                                        // from its drop-down. The others stay open, only out of the strip.
                                        readonly property var group:root.groupOf(modelData.id)
                                        readonly property bool groupLead:!!group && root.groupLead(group)===modelData.id
                                        readonly property string target:group?group.shown:modelData.id
                                        readonly property bool current:group?group.members.indexOf(root.activeTab)>=0:root.activeTab===modelData.id
                                        visible:!group || groupLead
                                        Drag.active:tabMouse.drag.active
                                        Drag.dragType:Drag.Automatic
                                        Drag.supportedActions:Qt.MoveAction
                                        Drag.proposedAction:Qt.MoveAction
                                        Drag.mimeData:({"application/x-linxterm-tab":JSON.stringify({id:sessionId,token:root.workspace.dragToken})})
                                        Drag.onDragStarted:{root.workspace.draggingId=sessionId;root.workspace.pendingDrop=null}
                                        Drag.onDragFinished:function(action){const id=sessionId,source=root,group=tabTile.group?JSON.parse(JSON.stringify(tabTile.group)):null;Qt.callLater(function(){source.workspace.finishDrag(id,source,action);if(group)source.workspace.carryGroup(group,id)})}
                                        Item {id:dragProxy;width:1;height:1;visible:false}
                                        Rectangle {objectName:"MultiExecMark";visible:root.workspace.multiExecReaches(tabTile.sessionId);anchors.left:parent.left;anchors.right:parent.right;anchors.bottom:parent.bottom;height:3;color:AppStyle.Theme.color("#e6b34a");z:2}
                                        width: Math.min(235, Math.max(150, tabLabel.implicitWidth + 64)); height:AppStyle.Density.rowHeight-1
                                        readonly property string environment:modelData.environment||""
                                        readonly property string environmentFill:root.environmentFill(environment,tabTile.current)
                                        color: environmentFill.length ? environmentFill : (tabTile.current ? AppStyle.Theme.color("#454b51") : AppStyle.Theme.color("#292d32")); border.color: environmentFill.length ? Qt.lighter(environmentFill,1.5) : (tabTile.current ? AppStyle.Theme.edgeOf("tabEdge", AppStyle.Theme.color("#9da9b3")) : AppStyle.Theme.color("#555d65")); radius: 3
                                        Rectangle { id:tabBadge; width:22;height:22; anchors.left:parent.left;anchors.leftMargin:4;anchors.verticalCenter:parent.verticalCenter;color:tabTile.current ? AppStyle.Theme.color("#30363b") : AppStyle.Theme.color("#20252a");radius:2
                                            AppIcon { id:tabIcon; objectName:"SessionTabIcon"; name:modelData.protocol.indexOf("rdp")===0 ? "rdp" : root.protocolIcon(modelData.protocol); width:18; height:18; anchors.centerIn:parent }
                                        }
                                        // Something happened here while it was out of view: blue for output,
                                        // amber for the bell, green when a watched tab went quiet.
                                        readonly property string activityMark:group?group.members.map(m=>root.activityMark(m)).find(m=>m.length>0) || "":root.activityMark(modelData.id)
                                        readonly property bool wentQuiet:group?group.members.some(m=>root.wentQuiet(m)):root.wentQuiet(modelData.id)
                                        readonly property bool marked:activityMark.length>0 || wentQuiet
                                        Rectangle {
                                            objectName:"TabActivity-"+tabTile.sessionId;visible:tabTile.marked;z:3
                                            width:9;height:9;radius:5;x:tabBadge.x+tabBadge.width-6;y:tabBadge.y-2
                                            color:tabTile.wentQuiet?AppStyle.Theme.color("#7fd17f"):tabTile.activityMark==="bell"?AppStyle.Theme.color("#f0b44a"):AppStyle.Theme.color("#5fb4f0")
                                            border.color:AppStyle.Theme.color("#151515");border.width:1
                                        }
                                        ToolTip.visible:tabMouse.containsMouse && tabTile.marked;ToolTip.text:root.activityText(modelData.id);ToolTip.delay:400
                                        PlainLabel { id: tabLabel; font.bold:tabTile.marked; color:tabTile.environmentFill.length && tabTile.current ? (root.lightColour(tabTile.environmentFill) ? "#1c1c1c" : "#ffffff") : (tabTile.current ? AppStyle.Theme.color("#ffffff") : tabTile.marked && !tabTile.environmentFill.length ? AppStyle.Theme.color("#8fc4e8") : AppStyle.Theme.color("#d2d7dc")); anchors.left: tabBadge.right; anchors.leftMargin: 5; anchors.right: tabClose.visible ? tabClose.left : groupDrop.visible ? groupDrop.left : parent.right; anchors.rightMargin:5; anchors.verticalCenter: parent.verticalCenter; text: tabTile.group ? tabTile.group.name + " · " + root.tabName(tabTile.group.shown) + " (" + tabTile.group.members.length + ")" : (root.preferences.tab_numbers ? (index + 1) + ". " : "") + modelData.name; elide: Text.ElideRight; font.pixelSize:AppStyle.Typography.px(11) }
                                        MouseArea {id:tabMouse;anchors.fill:parent;anchors.rightMargin:root.preferences.tab_close_buttons || tabTile.group ? 26 : 0;hoverEnabled:true;acceptedButtons:Qt.LeftButton | Qt.RightButton;drag.target:dragProxy;drag.threshold:12;cursorShape:pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
                                            onPressed:function(mouse){if(mouse.button===Qt.LeftButton)root.activateTab(tabTile.target)}
                                            onClicked:function(mouse){root.activateTab(tabTile.target);if(mouse.button===Qt.RightButton)tabMenu.popup()}
                                            onDoubleClicked:{if(tabTile.group)root.moveGroupToNewWindow(tabTile.group);else root.workspace.detach(modelData.id,root)}
                                        }
                                        UiToolButton { id: groupDrop; objectName:"TabGroupDrop-"+tabTile.sessionId; visible:!!tabTile.group; anchors.right: parent.right; width:25;height:AppStyle.Density.rowHeight-2;text:"▾"; ToolTip.visible:hovered; ToolTip.text:"The tabs in this group"; onClicked: root.openGroupMenu(tabTile) }
                                        UiToolButton { id: tabClose; visible:root.preferences.tab_close_buttons && !tabTile.group; anchors.right: parent.right; width:25;height:AppStyle.Density.rowHeight-2;text:"×"; onClicked: root.requestCloseTab(modelData.id) }
                                    }
                                }
                            }
                        }
                        // Buttons that scroll the tabs, for when dragging the strip starts moving a tab
                        // instead. Always there, so the strip keeps its width; each is off when there is nothing more
                        // that way. Held down, they go on scrolling.
                        ClassicTool { id:tabsLeft; objectName:"TabsScrollLeft"; text: "Scroll tabs left"; symbol: "tabs-left"; compact: true; implicitHeight:AppStyle.Density.height; enabled: tabStrip.contentX > 0.5; autoRepeat: true; autoRepeatDelay: 400; autoRepeatInterval: 150; onClicked: root.scrollTabs(-1) }
                        ClassicTool { id:tabsRight; objectName:"TabsScrollRight"; text: "Scroll tabs right"; symbol: "tabs-right"; compact: true; implicitHeight:AppStyle.Density.height; enabled: tabStrip.contentX < tabStrip.contentWidth - tabStrip.width - 0.5; autoRepeat: true; autoRepeatDelay: 400; autoRepeatInterval: 150; onClicked: root.scrollTabs(1) }
                        ClassicTool { text: "New terminal or session"; symbol: "add"; compact: true; implicitHeight:AppStyle.Density.height; onClicked: root.newTab() }
                        Item { width: 6 }
                    }
                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: AppStyle.Theme.color("#666666") }
                }
        }

        Rectangle {
            id:layoutOfferBar;objectName:"LayoutOfferBar"
            visible:root.isPrimary && !root.fullscreen && !!root.workspace.layoutOffer
            readonly property var offer:root.workspace.layoutOffer
            readonly property int tabCount:offer?offer.windows.reduce((sum,w)=>sum+w.tabs.length,0):0
            readonly property int windowCount:offer?offer.windows.filter(w=>w.tabs.length).length:0
            Layout.fillWidth:true;Layout.preferredHeight:AppStyle.Density.height+8;color:AppStyle.Theme.color("#303b43")
            RowLayout {anchors.fill:parent;anchors.margins:4;anchors.leftMargin:10;spacing:7
                PlainLabel {
                    id:layoutOfferText;Layout.fillWidth:true;elide:Text.ElideRight
                    text:"Your last workspace had "+layoutOfferBar.tabCount+(layoutOfferBar.tabCount===1?" tab":" tabs")+(layoutOfferBar.windowCount>1?" in "+layoutOfferBar.windowCount+" windows":"")+". Reopening starts its connections."+(root.workspace.layoutSkipped?" "+root.workspace.layoutSkipped+(root.workspace.layoutSkipped===1?" tab's session no longer exists.":" tabs' sessions no longer exist."):"")
                }
                IconButton {id:layoutReopen;symbol:"reconnect";text:"Reopen";onClicked:root.workspace.reopenLayout()}
                IconButton {id:layoutDismiss;symbol:"cancel";text:"Dismiss";onClicked:root.workspace.dismissLayout()}
            }
        }
        Rectangle {
            // Stopped, a remote desktop's own bar says why it ended and has Reconnect: no second bar.
            visible:!root.fullscreen && !!root.activeTab && root.retry.enabled===true && ["waiting","attempting","stopped"].includes(root.retry.phase) && !(root.embeddedRdp && root.retry.phase==="stopped")
            Layout.fillWidth:true;Layout.preferredHeight:AppStyle.Density.height+8;color:AppStyle.Theme.color("#303b43")
            RowLayout {anchors.fill:parent;anchors.margins:4;spacing:7
                PlainLabel {text:root.retry.phase==="waiting" ? "Reconnect in "+root.retry.seconds+" s · attempt "+(root.retry.attempts+1) : root.retry.phase==="attempting" ? "Reconnecting · attempt "+root.retry.attempts : "Automatic reconnect stopped";Layout.fillWidth:true;elide:Text.ElideRight}
                IconButton {symbol:"stop";text:"Stop attempts";visible:root.retry.phase!=="stopped";onClicked:root.reconnectCall("stop")}
                IconButton {objectName:"RetryReconnect";symbol:"reconnect";text:"Reconnect…";visible:root.retry.phase==="stopped";onClicked:root.reconnectCall("resume")}
                IconButton {symbol:"home";text:"Attach";visible:!root.isPrimary;onClicked:workspace.attach(root.activeTab)}
            }
        }
        SplitView {
            Layout.fillWidth: true; Layout.fillHeight: true
            orientation: Qt.Horizontal
            onResizingChanged: if (!resizing && root.sidebarDocked) root.sidebarWidth = sidebar.width
            handle: Rectangle {
                implicitWidth: root.fullscreen ? 0 : root.sidebarDocked ? 5 : 1
                color: T.SplitHandle.pressed ? AppStyle.Theme.color("#6d9eaf") : T.SplitHandle.hovered ? AppStyle.Theme.color("#4b6873") : AppStyle.Theme.color("#2c3032")
            }
            Rectangle {
                id: sidebar
                visible:!root.fullscreen
                // Slid out, the panel is drawn over the tabs beside it, wider than its place.
                clip: !root.sidebarFlyout
                z: root.sidebarFlyout ? 5 : 0
                SplitView.preferredWidth: root.fullscreen ? 0 : root.sidebarDocked ? root.sidebarWidth : 35
                // Never narrower than the file browser's toolbar, so that none of its buttons is hidden.
                SplitView.minimumWidth: root.fullscreen ? 0 : root.sidebarDocked ? root.sidebarLeast : 35
                SplitView.maximumWidth: root.fullscreen ? 0 : root.sidebarDocked ? Math.max(root.sidebarLeast, root.width - 445) : 35
                color: AppStyle.Theme.color("#131313"); border.color: AppStyle.Theme.color("#606060"); border.width: 1
                ThemeBackdrop {kind:"sidebar";anchors.fill:parent;anchors.margins:1;tint:parent.color}
                readonly property real flyoutWidth: Math.max(root.sidebarLeast, Math.min(root.sidebarWidth, root.width - 120))
                property real reveal: root.sidebarFlyout ? 1 : 0
                Behavior on reveal { NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }
                Rectangle {
                    visible: root.sidebarFlyout; width: sidebarContent.width + 2; height: parent.height
                    color: AppStyle.Theme.color("#131313"); border.color: AppStyle.Theme.color("#606060"); border.width: 1
                    Rectangle { anchors.left: parent.right; width: 6; height: parent.height; opacity: 0.35
                        gradient: Gradient { orientation: Gradient.Horizontal; GradientStop { position: 0; color: AppStyle.Theme.color("#000000") } GradientStop { position: 1; color: "transparent" } } }
                }
                Timer { id: flyoutClose; interval: 700; repeat: true; running: root.sidebarFlyout && !sidebarHover.hovered; onTriggered: root.closeFlyoutIfIdle() }
                ColumnLayout {
                    id: sidebarContent
                    x: 1; y: 1; height: parent.height - 2
                    width: root.sidebarFlyout ? 34 + (sidebar.flyoutWidth - 34) * sidebar.reveal : parent.width - 2
                    spacing: 0
                    HoverHandler { id: sidebarHover }
                    RowLayout {
                        Layout.fillWidth: true; Layout.fillHeight: true; spacing: 0
                        Rectangle {
                            Layout.preferredWidth: 34; Layout.fillHeight: true; color: AppStyle.Theme.color("#202020"); border.color: AppStyle.Theme.color("#555555")
                            // Auto-hidden, resting on the strip slides the panel out with the page shown last.
                            HoverHandler { id: stripHover }
                            Timer { interval: 350; running: stripHover.hovered && root.sidebarAutohide && !root.sidebarVisible; onTriggered: root.showPane(root.sidebarPage) }
                            ClassicTool { objectName: "SidebarPin"; anchors.bottom: parent.bottom; anchors.bottomMargin: 3; anchors.horizontalCenter: parent.horizontalCenter; compact: true; checkable: true
                                checked: !root.sidebarAutohide; symbol: "pin"; text: root.sidebarAutohide ? "Pin the panel open" : "Auto-hide the panel"
                                onClicked: root.setSidebarAutohide(!root.sidebarAutohide) }
                            Column {
                                width: parent.width
                                ClassicTool { text:"Sessions"; symbol:"sessions"; compact:true; onClicked:root.togglePane("sessions") }
                                ClassicTool { text:"Tools"; symbol:"tools"; compact:true; onClicked:root.togglePane("tools") }
                                ClassicTool { text:"Macros"; symbol:"macro"; compact:true; onClicked:root.togglePane("macros") }
                                ClassicTool { objectName:"ExplorerTool"; text:root.explorer.name; symbol:root.explorer.symbol; hint:root.explorer.hint; enabled:root.explorer.kind!=="nothing" || (root.sidebarVisible && root.sidebarPage==="files"); compact:true; onClicked:root.togglePane("files") }
                                ClassicTool { objectName:"TransfersTool"; text:"Transfers"; symbol:"transfers"; compact:true; onClicked:{if(!(root.sidebarVisible && root.sidebarPage==="transfers"))root.transfersSource=root.fileTab?fileManager.leftPaneItem:null;root.togglePane("transfers")} }
                            }
                        }
                        ColumnLayout {
                            visible: root.sidebarVisible && root.sidebarPage === "sessions"; Layout.fillWidth: true; Layout.fillHeight: true; spacing: 2
                            PlainLabel { id:userHeading; text: "▾  User sessions"; Layout.fillWidth: true; Layout.leftMargin: 8; Layout.topMargin: 9; Layout.bottomMargin: 6; font.bold: true; font.pixelSize:AppStyle.Typography.px(11) }
                            UiTextField { id: search; Layout.fillWidth: true; Layout.leftMargin: 5; Layout.rightMargin: 5; Layout.preferredHeight:Math.max(25,AppStyle.Typography.lineHeight+6); placeholderText: "Filter sessions"; font.pixelSize:AppStyle.Typography.px(11) }
                            ListView {
                                id: sessionList
                                objectName: "sessionList"
                                Layout.fillWidth: true; Layout.fillHeight: true; clip: true
                                model: root.sessionRows()
                                // F2 renames what was chosen; only while the tree has the keyboard, so programs in
                                // terminals keep their own F2.
                                Keys.onPressed: function(event) {
                                    if (event.key === Qt.Key_F2 && !(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.ShiftModifier | Qt.MetaModifier)) && root.renameChosen().length) event.accepted = true
                                }
                                // Dragging is done here rather than with Qt's system drag, so that it behaves the same on every platform.
                                property var dragged: null
                                property var dropTarget: null
                                property real dragY: 0
                                property real dragX: 0
                                function dropAt(x, y) {
                                    if (x < 0 || x > width) return null
                                    const index = indexAt(10, y + contentY)
                                    if (index < 0) return {index:-1, mode:"root", folder:""}
                                    const row = model[index], item = itemAtIndex(index)
                                    if (row.folderHeader) return {index:index, mode:"into", folder:row.folder}
                                    if (dragged.kind === "folder") return {index:index, mode:"into", folder:row.folder}
                                    const after = y + contentY - item.y >= item.height / 2
                                    const next = model[index + 1]
                                    const before = after ? (next && !next.folderHeader && next.folder === row.folder ? next.id : "") : row.id
                                    return {index:index, mode:after ? "after" : "before", folder:row.folder, before:before}
                                }
                                function trackDrag(row, x, y) {
                                    if (!dragged) {
                                        if (search.text.length) return
                                        dragged = row.folderHeader ? {kind:"folder", folder:row.folder, name:row.name} : {kind:"session", id:row.id, name:row.name}
                                    }
                                    dragX = x; dragY = y
                                    if (y < 16 && contentY > 0) contentY = Math.max(0, contentY - AppStyle.Density.rowHeight)
                                    else if (y > height - 16 && contentY + height < contentHeight) contentY = Math.min(contentHeight - height, contentY + AppStyle.Density.rowHeight)
                                    dropTarget = dropAt(x, y)
                                }
                                function finishDrag() {
                                    const moved = dragged, target = dropTarget
                                    dragged = null; dropTarget = null
                                    if (!moved || !target) return
                                    if (moved.kind === "session") root.action("session_place", {id:moved.id, folder:target.folder, before:target.before || ""})
                                    else if (moved.folder !== target.folder) root.action("folder_move", {from:moved.folder, parent:target.folder})
                                }
                                delegate: Rectangle {
                                    required property var modelData
                                    required property int index
                                    property bool folderHeader: modelData.folderHeader === true
                                    readonly property bool dropInto: sessionList.dropTarget !== null && sessionList.dropTarget.index === index && sessionList.dropTarget.mode === "into"
                                    width:sessionList.width;height:AppStyle.Density.rowHeight
                                    color: dropInto ? AppStyle.Theme.color("#3b5364") : ((root.selectedIds.length > 1 ? root.selectedIds.includes(modelData.id) : root.selectedId === modelData.id) ? AppStyle.Theme.color("#353b42") : (sessionMouse.containsMouse ? AppStyle.Theme.color("#292929") : "transparent"))
                                    Row {
                                        visible: !parent.folderHeader
                                        anchors.left: parent.left; anchors.leftMargin: 12 + (parent.modelData.depth || 0) * 14; anchors.verticalCenter: parent.verticalCenter; spacing: 7
                                        ProtocolSymbol { kind: modelData.settings ? root.protocolLabel(modelData.settings.protocol) : "SSH"; width: 16; height: 16; objectName: "sessionIcon"; visible: !modelData.icon && !root.dbIconOf(modelData) }
                                        AppIcon { name: modelData.icon || root.dbIconOf(modelData) || "session"; visible: !!(modelData.icon || root.dbIconOf(modelData)); width: 16; height: 16; objectName: "customSessionIcon" }
                                        PlainLabel { text: modelData.name; width: Math.max(20, sessionList.width - 46 - (modelData.depth || 0) * 14); elide: Text.ElideRight; font.pixelSize:AppStyle.Typography.px(11); font.bold:!parent.parent.folderHeader && root.sessionActivity(modelData.id) }
                                    }
                                    Rectangle {objectName:"SessionActivity";visible:!parent.folderHeader && root.sessionActivity(modelData.id);width:7;height:7;radius:4;anchors.right:parent.right;anchors.rightMargin:8;anchors.verticalCenter:parent.verticalCenter;color:AppStyle.Theme.color("#5fb4f0")}
                                    Row {visible:parent.folderHeader;anchors.left:parent.left;anchors.leftMargin:5 + (parent.modelData.depth || 0) * 14;anchors.verticalCenter:parent.verticalCenter;spacing:4
                                        PlainLabel {text:root.collapsedFolders.includes(modelData.folder)?"▸":"▾";width:10;height:Math.max(22,AppStyle.Typography.lineHeight+2);verticalAlignment:Text.AlignVCenter}
                                        FolderSymbol {width:22;height:22;iconName:root.folderStyle(modelData.folder).icon;folderColor:root.folderStyle(modelData.folder).color}
                                        PlainLabel {text:modelData.name;width:Math.max(20, sessionList.width-54-(modelData.depth || 0)*14);height:Math.max(22,AppStyle.Typography.lineHeight+2);verticalAlignment:Text.AlignVCenter;elide:Text.ElideRight;font.pixelSize:AppStyle.Typography.px(11)}
                                    }
                                    // Where a dropped session would land.
                                    Rectangle {
                                        visible: sessionList.dropTarget !== null && sessionList.dropTarget.index === index && sessionList.dropTarget.mode !== "into"
                                        width: parent.width; height: 2; color: AppStyle.Theme.color("#8fb4cc")
                                        y: visible && sessionList.dropTarget.mode === "after" ? parent.height - 1 : -1
                                    }
                                    MouseArea {
                                        id: sessionMouse; anchors.fill: parent; hoverEnabled: true; acceptedButtons: Qt.LeftButton | Qt.RightButton
                                        preventStealing: true
                                        property point pressedAt
                                        property bool dragging: false
                                        onPressed: function(mouse) { pressedAt = Qt.point(mouse.x, mouse.y); dragging = false }
                                        onPositionChanged: function(mouse) {
                                            if (!(mouse.buttons & Qt.LeftButton)) return
                                            if (!dragging && Math.abs(mouse.x - pressedAt.x) + Math.abs(mouse.y - pressedAt.y) < 8) return
                                            dragging = true
                                            const point = mapToItem(sessionList, mouse.x, mouse.y)
                                            sessionList.trackDrag(modelData, point.x, point.y)
                                        }
                                        onReleased: if (dragging) sessionList.finishDrag()
                                        onCanceled: { dragging = false; sessionList.dragged = null; sessionList.dropTarget = null }
                                        onClicked: function(mouse) {
                                            if (dragging) { dragging = false; return }
                                            sessionList.forceActiveFocus()
                                            root.treeChosenKind = parent.folderHeader ? "folder" : "session"
                                            if (parent.folderHeader) {
                                                root.selectedFolder=modelData.folder
                                                if(mouse.button===Qt.RightButton){folderMenu.popup();return}
                                                root.toggleFolder(modelData.folder)
                                            } else if (mouse.button === Qt.RightButton && root.selectedIds.length > 1 && root.selectedIds.includes(modelData.id)) {
                                                selectionMenu.popup()
                                            } else {
                                                root.chooseSession(modelData.id, mouse.button === Qt.LeftButton ? mouse.modifiers : Qt.NoModifier)
                                                if (mouse.button === Qt.RightButton) sessionMenu.popup()
                                            }
                                        }
                                        onDoubleClicked: if (!parent.folderHeader) root.connectSession(modelData.id)
                                    }
                                    ToolTip.visible: sessionMouse.containsMouse && !folderHeader && !sessionList.dragged; ToolTip.text: folderHeader ? modelData.folder + " · " + modelData.sessions + (modelData.sessions === 1 ? " session" : " sessions") : root.protocolLabel(modelData.settings.protocol) + " · " + root.sessionTarget(modelData)
                                }
                                Rectangle {
                                    visible: sessionList.dragged !== null
                                    z: 5; x: Math.min(sessionList.dragX + 10, sessionList.width - width); y: sessionList.dragY - height / 2
                                    width: Math.min(sessionList.width - 8, ghostLabel.implicitWidth + 12); height: AppStyle.Density.rowHeight; radius: 2
                                    color: AppStyle.Theme.color("#3b5364"); opacity: 0.9
                                    PlainLabel { id: ghostLabel; anchors.centerIn: parent; width: parent.width - 8; elide: Text.ElideRight; text: sessionList.dragged ? sessionList.dragged.name : ""; font.pixelSize:AppStyle.Typography.px(11) }
                                }
                                MouseArea {anchors.fill:parent;z:-1;acceptedButtons:Qt.RightButton;onClicked:sessionsPaneMenu.popup()}
                                PlainLabel { anchors.centerIn: parent; visible: root.sessions.length === 0 && root.folderNames().length===0; text: "No saved sessions yet.\nUse + Session to add one."; color: root.muted; font.pixelSize:AppStyle.Typography.px(11); horizontalAlignment: Text.AlignHCenter }
                            }
                            // New folder beside New session: with many sessions there is no empty space left to
                            // right-click for one.
                            RowLayout {
                                Layout.fillWidth: true; Layout.margins: 6; spacing: 6
                                IconButton { id:sideNewSession; objectName:"sidebarNewSession"; symbol:"session"; text:"+ New session"; Layout.fillWidth: true; Layout.preferredWidth: 1; onClicked: root.newSession("SSH") }
                                IconButton { id:sideNewFolder; objectName:"sidebarNewFolder"; symbol:"folder"; text:"+ New folder"; Layout.fillWidth: true; Layout.preferredWidth: 1; onClicked: root.editFolder("","")
                                    ToolTip.visible:hovered; ToolTip.delay:1000; ToolTip.text:"A folder at the top of the sessions; drag sessions into it" }
                            }
                        }
                        ColumnLayout {
                            visible:root.sidebarVisible && root.sidebarPage === "tools"; Layout.fillWidth:true; Layout.fillHeight:true; spacing:2
                            ListView {
                                id:toolsList; Layout.fillWidth:true; Layout.fillHeight:true; clip:true
                                model:[
                                    {group:"System",name:"System information",id:"hardware",icon:"system",available:true},
                                    {group:"System",name:"List running processes",id:"processes",icon:"processes",available:true},
                                    {group:"System",name:"Local terminal",id:"terminal",icon:"terminal",available:true},
                                    {group:"System",name:"X server",id:"x11",icon:"xserver",available:true},
                                    {group:"System",name:"Unix tools and packages",id:"packages",icon:"packages",available:true},
                                    {group:"Office",name:"ASCII table",id:"ascii",icon:"ascii",available:true},
                                    {group:"Office",name:"Compare two text files",id:"compare",icon:"files",available:true},
                                    {group:"Office",name:"File viewer (text, picture, hex)",id:"viewer",icon:"view",available:true},
                                    {group:"Office",name:"Text editor",id:"texteditor",icon:"edit",available:true},
                                    {group:"Office",name:"Hex editor",id:"hexeditor",icon:"edit",available:true},
                                    {group:"Network",name:"Network information",id:"network",icon:"network",available:true},
                                    {group:"Network",name:"List open network ports",id:"ports",icon:"ports",available:true},
                                    {group:"Network",name:"SSH key generator",id:"keygen",icon:"key",available:true},
                                    {group:"Network",name:"SSH tunnels",id:"tunnels",icon:"tunnel",available:true},
                                    {group:"Network",name:"VPN connections",id:"vpn",icon:"vpn",available:true},
                                    {group:"Network",name:"Port verify and name lookup",id:"scanners",icon:"globe",available:true},
                                    {group:"Network",name:"Certificate check",id:"certificate",icon:"key",available:true},
                                    {group:"Network",name:"Subnet calculator",id:"subnet",icon:"network",available:true},
                                    {group:"Network",name:"Local servers (HTTP, FTP, TFTP, SSH, Telnet)",id:"servers",icon:"servers",available:true}]
                                section.property:"group"
                                section.delegate:Rectangle { required property string section; width:toolsList.width; height:Math.max(26,AppStyle.Density.rowHeight); color:AppStyle.Theme.color("#303030"); PlainLabel { anchors.left:parent.left; anchors.leftMargin:10; anchors.verticalCenter:parent.verticalCenter; text:section; font.bold:true; font.pixelSize:AppStyle.Typography.px(11) } }
                                delegate:ItemDelegate {
                                    id:toolEntry
                                    required property var modelData; width:toolsList.width; height:Math.max(29,AppStyle.Density.rowHeight); text:modelData.name
                                    enabled:modelData.available; font.pixelSize:AppStyle.Typography.px(11); icon.source:AppStyle.Theme.icon(modelData.icon); icon.color:"transparent"; icon.width:16; icon.height:16
                                    contentItem:Row { spacing:7; AppIcon { name:toolEntry.modelData.icon; width:16; height:16; enabled:toolEntry.enabled; anchors.verticalCenter:parent.verticalCenter } PlainLabel { text:toolEntry.text; width:toolsList.width-50; elide:Text.ElideRight; font.pixelSize:AppStyle.Typography.px(11); color:toolEntry.enabled ? root.ink : AppStyle.Theme.color("#666666"); anchors.verticalCenter:parent.verticalCenter } }
                                    onClicked: { if (["compare","scanners","servers","ports","viewer","texteditor","hexeditor","certificate","subnet"].includes(modelData.id)) toolDialogs.show(modelData.id); else if (modelData.id === "x11") { root.refreshXServer(); xServerDialog.open() } else if (modelData.id === "ascii") asciiDialog.open(); else if (modelData.id === "tunnels") tunnelManager.open(); else if (modelData.id === "vpn") vpnDialog.open(); else if (modelData.id === "packages") packagesDialog.open(); else if (modelData.id === "terminal") root.localTerminal(); else root.activateResult(root.action("tool",{id:modelData.id})) }
                                }
                                ScrollBar.vertical:ScrollBar {}
                            }
                            PlainLabel { text:"These run on this computer."; Layout.fillWidth:true; Layout.margins:7; wrapMode:Text.WordWrap; color:root.muted; font.pixelSize:AppStyle.Typography.px(10) }
                        }
                        ColumnLayout {
                            visible:root.sidebarVisible && root.sidebarPage === "macros"; Layout.fillWidth:true; Layout.fillHeight:true; spacing:3
                            UiButton { id:recordButton; text:manager.recording_target.length ? "Stop recording macro" : "Record new macro"; implicitHeight:AppStyle.Density.height; Layout.fillWidth:true; Layout.margins:5; enabled:root.activeTab !== "" && !manager.playing_target.length
                                contentItem:Row { spacing:7; AppIcon { name:manager.recording_target.length ? "stop" : "record"; width:16; height:16; anchors.verticalCenter:parent.verticalCenter; enabled:recordButton.enabled } PlainLabel { text:recordButton.text; font.pixelSize:AppStyle.Typography.px(11); anchors.verticalCenter:parent.verticalCenter; color:recordButton.enabled ? root.ink : AppStyle.Theme.color("#777777") } }
                                onClicked:manager.recording_target.length ? root.stopRecording() : root.startRecording()
                            }
                            PlainLabel { text:"Saved macros"; font.bold:true; Layout.margins:7; font.pixelSize:AppStyle.Typography.px(11) }
                            ListView {
                                id:macroList; Layout.fillWidth:true; Layout.fillHeight:true; clip:true; model:root.workspaceData.macros
                                delegate:ItemDelegate {
                                    id:macroEntry
                                    required property var modelData; width:macroList.width; height:Math.max(29,AppStyle.Density.rowHeight); text:modelData.name; font.pixelSize:AppStyle.Typography.px(11); highlighted:root.selectedMacro === modelData.id
                                    contentItem:Row { spacing:7; AppIcon { name:"macro"; width:16; height:16; anchors.verticalCenter:parent.verticalCenter } PlainLabel { text:macroEntry.text; width:macroList.width-50; elide:Text.ElideRight; font.pixelSize:AppStyle.Typography.px(11); anchors.verticalCenter:parent.verticalCenter } }
                                    onClicked:root.selectedMacro = modelData.id
                                    onDoubleClicked: { root.selectedMacro = modelData.id; root.runMacro(modelData.id) }
                                    MouseArea { anchors.fill:parent; acceptedButtons:Qt.RightButton; onClicked: { root.selectedMacro = modelData.id; macroContext.popup() } }
                                    ToolTip.visible:hovered; ToolTip.text:modelData.hotkey || "Double-click to execute in the selected terminal"
                                }
                                PlainLabel { anchors.centerIn:parent; visible:!root.workspaceData.macros.length; text:"No saved macros"; color:root.muted; font.pixelSize:AppStyle.Typography.px(11) }
                                ScrollBar.vertical:ScrollBar {}
                            }
                            PlainLabel { text:manager.macro_status; Layout.fillWidth:true; Layout.margins:7; wrapMode:Text.WordWrap; color:root.muted; font.pixelSize:AppStyle.Typography.px(10) }
                            IconButton { symbol:"add"; text:"New macro…"; Layout.fillWidth:true; Layout.margins:6; onClicked:macroEditor.edit({id:"",name:"New macro",hotkey:"",steps:[]}) }
                        }
                        DatabaseTree {id:databaseTree;objectName:"DatabasePanel";view:databaseView;sessionId:root.activeSavedSession?root.activeSavedSession.id:"";activeId:root.databaseTab?root.activeTab:"";engine:root.activeSavedSession && root.activeSavedSession.settings.protocol==="database"?root.activeSavedSession.settings.engine:"";visible:root.sidebarVisible && root.sidebarPage === "files" && root.databaseTab;Layout.fillWidth:true;Layout.fillHeight:true}
                        BrowserPages {id:browserPages;pane:browserPane;visible:root.sidebarVisible && root.sidebarPage === "files" && root.browserTab;Layout.fillWidth:true;Layout.fillHeight:true}
                        // The Transfers page: the active tab's file transfers, running and finished.
                        TransferQueueView {id:transfersPage;objectName:"TransfersPage";page:true;panel:root.transfersSource || sftpPanel;visible:root.sidebarVisible && root.sidebarPage === "transfers";Layout.fillHeight:true}
                        // What the panel offers where the connection has no files of its own.
                        ColumnLayout {
                            id:explorerNote;objectName:"ExplorerNote"
                            visible:root.sidebarVisible && root.sidebarPage === "files" && ["serial","local","nothing","empty"].includes(root.explorer.kind)
                            Layout.fillWidth:true;Layout.fillHeight:true;spacing:6
                            IconLabel {Layout.fillWidth:true;Layout.margins:6;symbol:root.explorer.symbol;text:root.explorer.name;font.bold:true}
                            PlainLabel {
                                objectName:"ExplorerNoteText";Layout.fillWidth:true;Layout.leftMargin:6;Layout.rightMargin:6;wrapMode:Text.WordWrap;color:root.muted
                                text:root.explorer.kind==="serial"?"The port this tab uses. Its settings are the session's; edit the session to change them."
                                    :root.explorer.kind==="local"?(root.activeProtocol==="wsl"?"A WSL tab's files are the distribution's. Browse them in a File tab, which also copies to and from the other tabs.":"A local shell's files are this computer's. Browse them in a File tab, which also copies to and from the other tabs.")
                                    :root.explorer.kind==="nothing"?"A "+root.protocolLabel(root.activeProtocol)+" connection has no files, pages or port to explore here."
                                    :"Open a session: this panel then shows what it connects to. An SSH, SFTP, FTP, S3, File or RDP tab shows its files, a browser tab its pages, a serial tab its port."
                            }
                            GridLayout {
                                visible:root.explorer.kind==="serial" && !!root.activeSavedSession;columns:2;columnSpacing:8;rowSpacing:3;Layout.leftMargin:10
                                readonly property var serialSettings:root.activeSavedSession && root.activeSavedSession.settings.protocol==="serial"?root.activeSavedSession.settings:({})
                                PlainLabel {text:"Port";color:root.muted} PlainLabel {objectName:"ExplorerSerialPort";text:parent.serialSettings.device || ""}
                                PlainLabel {text:"Speed";color:root.muted} PlainLabel {text:(parent.serialSettings.baud || "")+" baud"}
                                PlainLabel {text:"Framing";color:root.muted} PlainLabel {text:(parent.serialSettings.data_bits || 8)+({none:"N",even:"E",odd:"O",mark:"M",space:"S"}[parent.serialSettings.parity] || "N")+(parent.serialSettings.stop_bits || 1)}
                                PlainLabel {text:"Flow control";color:root.muted} PlainLabel {text:({none:"None",hardware:"RTS/CTS",software:"XON/XOFF"}[parent.serialSettings.flow] || parent.serialSettings.flow || "None")}
                                PlainLabel {text:"Enter sends";color:root.muted} PlainLabel {text:({cr:"CR",lf:"LF",cr_lf:"CR + LF"}[(parent.serialSettings.input || {}).line_ending] || "CR")}
                                PlainLabel {text:"Local echo";color:root.muted} PlainLabel {text:(parent.serialSettings.input || {}).local_echo?"On":"Off"}
                            }
                            IconButton {visible:root.explorer.kind==="serial";Layout.fillWidth:true;Layout.margins:6;symbol:"serial";text:"Send BREAK";enabled:!root.frame.ended;onClicked:root.action("serial_break",{id:root.activeTab})}
                            IconButton {visible:root.explorer.kind==="serial" && !!root.activeSavedSession;Layout.fillWidth:true;Layout.leftMargin:6;Layout.rightMargin:6;symbol:"edit";text:"Edit the session…";onClicked:root.editSession(root.activeSavedSession.id)}
                            IconButton {objectName:"ExplorerBrowseLocally";visible:root.explorer.kind==="local" || root.explorer.kind==="empty";Layout.fillWidth:true;Layout.margins:6;symbol:"files"
                                text:root.explorer.kind==="local" && root.activeProtocol==="wsl"?"Browse the distribution's files…":"Browse this computer's files…";onClicked:root.browseLocally()}
                            Item {Layout.fillHeight:true}
                        }
                        SftpPanel {id:sftpPanel;onTransfersRequested:root.showTransfers(null);workspace:root.workspace;visible:root.sidebarVisible && root.sidebarPage === "files" && root.explorer.kind==="files";Layout.fillWidth:true;Layout.fillHeight:true;manager:root.sessionManager;activeId:root.activeTab;ftpSelected:(root.terminals.find(t=>t.id===root.activeTab) || {}).protocol === "ftp";sftpSessionSelected:(root.terminals.find(t=>t.id===root.activeTab) || {}).protocol === "sftp";rdpSelected:((root.terminals.find(t=>t.id===root.activeTab) || {}).protocol || "").indexOf("rdp")===0;sshSelected:!root.fullscreen && (["ssh","ftp","sftp","s3","file"].includes((root.terminals.find(t=>t.id===root.activeTab) || {}).protocol) || ((root.terminals.find(t=>t.id===root.activeTab) || {}).protocol || "").indexOf("rdp")===0);filesOnly:["ftp","s3","file"].includes((root.terminals.find(t=>t.id===root.activeTab) || {}).protocol);title:({file:"This computer's files",s3:"Amazon S3 files"})[(root.terminals.find(t=>t.id===root.activeTab) || {}).protocol] || "";promptsHere:!root.fileTab;onCopyPathRequested:function(path){root.copyText(path)}}
                    }
                }
            }
            ColumnLayout {
                SplitView.fillWidth: true; SplitView.minimumWidth: 440; spacing: 0
                Rectangle {
                    id: tabSurface
                    color: AppStyle.Theme.color("#202020")
                    Layout.fillWidth: true; Layout.fillHeight: true
                    Item {
                        anchors.fill: parent; visible: !root.activeTab
                        ThemeBackdrop {kind:"home";anchors.fill:parent;tint:AppStyle.Theme.color("#202020")}
                        ColumnLayout {
                            anchors.centerIn: parent; width: Math.min(560, parent.width - 80); spacing: 16
                            RowLayout {
                                Layout.alignment: Qt.AlignHCenter; spacing: 17
                                Image { id: brandMark; source: "qrc:/linxterm/linxterm.svg"; sourceSize: Qt.size(Math.ceil(64 * Screen.devicePixelRatio), Math.ceil(64 * Screen.devicePixelRatio)); Layout.minimumWidth: 64; Layout.maximumWidth: 64; Layout.preferredWidth: 64; Layout.minimumHeight: 64; Layout.maximumHeight: 64; Layout.preferredHeight: 64 }
                                PlainLabel { id:homeBrand; text: "LinXTerm"; font.pixelSize: 33; font.weight: Font.Light }
                            }
                            Item { height: 4 }
                            RowLayout {
                                Layout.alignment: Qt.AlignHCenter; spacing: 30
                                UiButton { id:homeLocal; text: "Start local terminal"; icon.source: AppStyle.Theme.icon("add"); icon.color: "transparent"; implicitWidth: 205; onClicked: root.localTerminal() }
                                UiButton { id:homeRemote; text: "New remote session"; icon.source: AppStyle.Theme.icon("session"); icon.color: "transparent"; implicitWidth: 205; onClicked: root.newSession("SSH") }
                            }
                            UiTextField { id: homeSearch; Layout.alignment: Qt.AlignHCenter; Layout.preferredWidth: Math.min(435, parent.width); placeholderText: "Find existing session or server name…"; onTextChanged: search.text = text }
                            Item { height: 13 }
                            PlainLabel { id:homeRecent; text: "Recent sessions"; font.bold: true; Layout.alignment: Qt.AlignHCenter }
                            Flow {
                                // A positioner tolerates rapid delegate replacement on Qt 6.4.
                                id:recentSessions
                                Layout.preferredWidth:Math.min(528,parent.width); Layout.alignment:Qt.AlignHCenter; spacing:4
                                Repeater {
                                    model: root.homeSessions()
                                    delegate: UiToolButton { id:recentButton; required property var modelData; contentItem:Row { spacing:6; AppIcon { name:root.protocolIcon(modelData.settings.protocol); width:16; height:16; anchors.verticalCenter:parent.verticalCenter } PlainLabel { text:recentButton.text; width:Math.max(0,recentButton.availableWidth-22); elide:Text.ElideRight; font.pixelSize:AppStyle.Typography.px(11); anchors.verticalCenter:parent.verticalCenter } } text: modelData.name; icon.source: AppStyle.Theme.icon(modelData.settings.protocol); icon.color: "transparent"; icon.width: 16; icon.height: 16; font.pixelSize:AppStyle.Typography.px(11); width:Math.floor((recentSessions.width-8)/3); height:AppStyle.Density.height; onClicked: root.connectSession(modelData.id) }
                                }
                            }
                            PlainLabel { visible: root.sessions.length === 0; text: "Save a session to see it here."; color: root.muted; font.pixelSize:AppStyle.Typography.px(11); Layout.alignment: Qt.AlignHCenter }
                            Item { height: 14 }
                            PlainLabel { id:homeHint; text: "Every session opens in its own tab"; color: root.muted; font.pixelSize:AppStyle.Typography.px(11); Layout.alignment: Qt.AlignHCenter }
                        }
                    }
                    FileManager { id:fileManager; objectName:"FileManager"; anchors.fill:parent; visible:root.fileTab; manager:root.sessionManager; workspace:root.workspace; tabs:root.terminals; tabId:root.fileTab?root.activeTab:""; showTransfers:root.showTransfers; copyText:root.copyText }
                    BrowserPane { id:browserPane; anchors.fill:parent; visible:root.browserTab; manager:root.sessionManager; hub:root.workspace; controller:root; tabs:root.terminals; activeId:root.browserTab?root.activeTab:""; overlayBlocked:root.overlayOpen; overlayRects:root.overlayShown }
                    DatabaseView { id:databaseView; objectName:"DatabaseView"; anchors.fill:parent; visible:root.databaseTab; active:root.databaseTab; manager:root.sessionManager; kept:root.workspace.databaseTabs; activeId:root.databaseTab?root.activeTab:""; copyText:root.copyText; production:!!root.activeSavedSession && root.activeSavedSession.settings.production===true }
                    VncView { id:vncView; preferredPointer:root.preferences.vnc_pointer || "dot"; anchors.fill:parent; copyText:root.copyText; readClipboard:root.clipboardText; visible:root.vncTab; active:root.vncTab; manager:root.sessionManager; activeId:root.vncTab?root.activeTab:""; overlayBlocked:root.overlayOpen }
                    RdpView { id:rdpView; controller:root; anchors.fill:parent; visible:root.embeddedRdp; manager:root.sessionManager; tabs:root.terminals; activeId:root.activeTab; overlayBlocked:root.overlayOpen; overlayRects:root.overlayShown }
                    Rectangle {
                        id: terminalArea
                        anchors.fill: parent; visible: root.activeTab !== "" && !root.embeddedDesktop; color: root.terminalBackground; clip: true
                        Rectangle {
                            id:multiExecBar;objectName:"MultiExecBar";visible:root.workspace.multiExecOn;anchors.top:parent.top;width:parent.width;height:visible?multiExecRow.implicitHeight+6:0;color:AppStyle.Theme.color("#4a3a16")
                            RowLayout {
                                id:multiExecRow;anchors.left:parent.left;anchors.right:parent.right;anchors.verticalCenter:parent.verticalCenter;anchors.leftMargin:7;anchors.rightMargin:7
                                PlainLabel {
                                    color:AppStyle.Theme.color("#ffe2a0");font.bold:true;font.pixelSize:AppStyle.Typography.px(11)
                                    text:root.workspace.multiExecReaches(root.activeTab)?"MultiExec: typing goes to "+root.workspace.multiExecTargets.length+(root.workspace.multiExecTargets.length===1?" terminal":" terminals"):"MultiExec: this tab is not included, so typing stays here"
                                }
                                Flickable {
                                    Layout.fillWidth:true;Layout.preferredHeight:multiExecTabs.height;clip:true;contentWidth:multiExecTabs.width;flickableDirection:Flickable.HorizontalFlick
                                    Row {
                                        id:multiExecTabs;spacing:6
                                        Repeater {
                                            model:root.workspace.multiExecEligible
                                            delegate:UiCheckBox {
                                                required property var modelData
                                                readonly property bool included:root.workspace.multiExecTargets.includes(modelData.id)
                                                // The same number as its tab, since names are often identical.
                                                readonly property int tabNumber:root.terminals.findIndex(t=>t.id===modelData.id)+1
                                                text:tabNumber?tabNumber+". "+modelData.name:modelData.name+" (other window)";checked:included;font.pixelSize:AppStyle.Typography.px(11)
                                                onToggled:{root.workspace.includeInMultiExec(modelData.id,checked);checked=Qt.binding(()=>included);terminalText.forceActiveFocus()}
                                            }
                                        }
                                    }
                                }
                                IconButton {symbol:"stop";text:"Stop";implicitHeight:AppStyle.Density.height;onClicked:{root.workspace.setMultiExec(false);terminalText.forceActiveFocus()}}
                            }
                        }
                        Rectangle {
                            id:findBar;visible:root.findVisible; anchors.top:multiExecBar.bottom; width:parent.width; height:visible?36:0; color:AppStyle.Theme.color("#292929")
                            RowLayout { anchors.fill:parent; anchors.leftMargin:7; anchors.rightMargin:7
                                UiTextField { id:findText; Layout.preferredWidth:250; implicitHeight:AppStyle.Density.height; placeholderText:"Find in visible output"; onTextChanged:root.findOffset = 0; onAccepted:root.findNext() }
                                IconButton { symbol:"find"; text:"Next"; implicitHeight:AppStyle.Density.height; onClicked:root.findNext() }
                                PlainLabel { id:findStatus; Layout.fillWidth:true; color:root.muted; font.pixelSize:AppStyle.Typography.px(11) }
                                UiToolButton { text:"×"; implicitHeight:AppStyle.Density.height; onClicked: { root.findVisible=false; terminalText.forceActiveFocus() } }
                            }
                        }
                        Item {
                            id:paneArea;objectName:"PaneArea";anchors.top:findBar.bottom;anchors.left:parent.left;anchors.right:parent.right;anchors.bottom:parent.bottom
                            readonly property bool twoColumns:root.paneLayout==="side" || root.paneLayout==="grid"
                            readonly property bool twoRows:root.paneLayout==="stacked" || root.paneLayout==="grid"
                            readonly property int columnEdge:Math.round(width*root.splitX)
                            readonly property int rowEdge:Math.round(height*root.splitY)
                            function paneX(slot){return twoColumns && slot%2===1 ? columnEdge+2 : 0}
                            function paneY(slot){return root.paneLayout==="stacked" ? (slot===1 ? rowEdge+2 : 0) : root.paneLayout==="grid" && slot>=2 ? rowEdge+2 : 0}
                            function paneWidth(slot){return !twoColumns ? width : slot%2===1 ? width-columnEdge-2 : columnEdge-2}
                            function paneHeight(slot){return !twoRows ? height : paneY(slot)>0 ? height-rowEdge-2 : rowEdge-2}
                            TerminalPane {id:pane0;controller:root;slot:0;x:paneArea.paneX(0);y:paneArea.paneY(0);width:paneArea.paneWidth(0);height:paneArea.paneHeight(0)}
                            TerminalPane {id:pane1;controller:root;slot:1;visible:root.paneCount>1;x:paneArea.paneX(1);y:paneArea.paneY(1);width:paneArea.paneWidth(1);height:paneArea.paneHeight(1)}
                            TerminalPane {id:pane2;controller:root;slot:2;visible:root.paneCount>2;x:paneArea.paneX(2);y:paneArea.paneY(2);width:paneArea.paneWidth(2);height:paneArea.paneHeight(2)}
                            TerminalPane {id:pane3;controller:root;slot:3;visible:root.paneCount>3;x:paneArea.paneX(3);y:paneArea.paneY(3);width:paneArea.paneWidth(3);height:paneArea.paneHeight(3)}
                            MouseArea {
                                id:columnDivider;visible:paneArea.twoColumns;x:paneArea.columnEdge-3;width:6;height:parent.height;cursorShape:Qt.SplitHCursor;preventStealing:true
                                onPositionChanged:function(mouse){if(pressed)root.splitX=Math.max(.15,Math.min(.85,mapToItem(paneArea,mouse.x,0).x/paneArea.width))}
                                onDoubleClicked:root.splitX=.5
                            }
                            MouseArea {
                                id:rowDivider;visible:paneArea.twoRows;y:paneArea.rowEdge-3;height:6;width:parent.width;cursorShape:Qt.SplitVCursor;preventStealing:true
                                onPositionChanged:function(mouse){if(pressed)root.splitY=Math.max(.15,Math.min(.85,mapToItem(paneArea,0,mouse.y).y/paneArea.height))}
                                onDoubleClicked:root.splitY=.5
                            }
                        }
                    }
                }
            }
        }
        MonitoringStrip {id:monitoringStrip;Layout.fillWidth:true;Layout.preferredHeight:implicitHeight;manager:root.sessionManager;activeId:root.activeTab;sshSelected:!root.fullscreen && ["ssh","rdp-embedded"].includes((root.terminals.find(t=>t.id===root.activeTab) || {}).protocol);onCopyRequested:function(text){root.copyText(text)}
            // The fields a person chose, kept with the other preferences.
            Component.onCompleted:if((root.preferences.monitoring_fields || []).length)fields=root.preferences.monitoring_fields
            onFieldsChosen:function(chosen){root.action("preferences",Object.assign({},root.preferences,{monitoring_fields:chosen}))}}
        Rectangle {
            visible:!root.fullscreen && root.actionError.length > 0; Layout.fillWidth:true; Layout.preferredHeight:Math.max(30,AppStyle.Density.height); color:AppStyle.Theme.color("#4b3424")
            RowLayout { anchors.fill:parent; anchors.leftMargin:8; PlainLabel { text:root.actionError; Layout.fillWidth:true; elide:Text.ElideRight; font.pixelSize:AppStyle.Typography.px(11) } UiToolButton { text:"×"; implicitHeight:AppStyle.Density.height; onClicked:root.actionError="" } }
        }
        Rectangle {
            id: statusStrip
            visible:!root.fullscreen
            Layout.fillWidth: true; height:Math.max(27,AppStyle.Density.height); color: AppStyle.Theme.color("#151515"); border.color: AppStyle.Theme.color("#525252")
            RowLayout {
                anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 8; spacing:AppStyle.Density.gap
                Rectangle {id:approveAllBanner;objectName:"ApproveAllBanner";visible:root.isPrimary && approvalPrompt.approveAll;Layout.fillHeight:true;Layout.topMargin:2;Layout.bottomMargin:2;implicitWidth:approveAllRow.implicitWidth+12;color:AppStyle.Theme.color("#5c2626");radius:2
                    RowLayout {id:approveAllRow;anchors.fill:parent;anchors.leftMargin:6;anchors.rightMargin:6;spacing:6
                        PlainLabel {text:"Approving all agent requests · "+(approvalPrompt.state.logged||0)+" logged";color:AppStyle.Theme.color("#ffffff");font.pixelSize:AppStyle.Typography.px(11)}
                        UiToolButton {id:approveAllOff;text:"Turn off";Layout.fillHeight:true;font.pixelSize:AppStyle.Typography.px(11);onClicked:approvalPrompt.setApproveAll(false)}
                    }
                }
                PlainLabel { text: root.activeTab ? root.activeName : "Ready"; color: AppStyle.Theme.color("#c4c4c4"); font.pixelSize:AppStyle.Typography.px(11); Layout.maximumWidth: 220; elide: Text.ElideRight }
                Rectangle { width: 1; height: 16; color: AppStyle.Theme.color("#505050") }
                PlainLabel { text: root.credentialStatus || (root.browserTab ? browserPane.statusText : root.vncTab ? (vncView.snapshot.message || "") : root.databaseTab ? (databaseView.snapshot.message || "") : root.embeddedRdp ? (rdpView.credentialNotice || rdpView.status) : root.uiFontRestartPending ? "Restart LinXTerm to finish applying text rendering" : root.activeTab ? (root.frame.status || "Starting…") : manager.notice); color: root.muted; font.pixelSize:AppStyle.Typography.px(11); Layout.fillWidth: true; elide: Text.ElideRight }
                UiToolButton {objectName:"TraceStatus";visible:workspace.tracing;text:"Tracing";implicitHeight:Math.max(20,AppStyle.Typography.lineHeight+4);font.pixelSize:AppStyle.Typography.px(10);icon.source:AppStyle.Theme.icon("record");icon.color:"transparent";icon.width:14;icon.height:14;ToolTip.visible:hovered;ToolTip.text:"A trace is recording. Click to stop and save it.";onClicked:traceDialog.open()}
                UiToolButton {text:workspace.agentState.listening ? (workspace.agentState.global_input ? "AI: input enabled" : "AI: read only") : workspace.agentState.global_enabled ? "AI: unavailable" : "AI: off";implicitHeight:Math.max(20,AppStyle.Typography.lineHeight+4);font.pixelSize:AppStyle.Typography.px(10);onClicked:agentAccess.open()}
                UiToolButton {
                    objectName:"ReportsStatus"
                    readonly property var r:root.reportsState
                    visible:root.isPrimary && (r.scheduled>0 || r.running>0 || r.unseen_alerts>0 || !!r.problem)
                    text:(r.problem?"Reports cannot be read":r.paused?"Reports paused":r.waiting_for_master?"Reports wait for the master password":r.polling>0?"Polling "+r.polling:r.running>0?"Reports running":"Reports idle")+(r.unseen_alerts>0?" · "+r.unseen_alerts+(r.unseen_alerts===1?" alert":" alerts"):"")
                    implicitHeight:Math.max(20,AppStyle.Typography.px(11)+8);font.pixelSize:AppStyle.Typography.px(11)
                    icon.source:AppStyle.Theme.icon("chart");icon.color:"transparent";icon.width:14;icon.height:14
                    onClicked:reportsDialog.open()
                }
                // The VPNs connected or on their way, each reached only by what is set to use it.
                UiToolButton {
                    objectName:"VpnStatus"
                    readonly property var vpns:root.workspace.vpnSummary || []
                    readonly property int up:vpns.filter(v=>v.phase==="connected").length
                    visible:root.isPrimary && vpns.length>0
                    text:up===vpns.length?(up===1?"VPN connected":up+" VPNs connected"):vpns.some(v=>v.phase==="waiting")?"VPN waits for you":"VPN connecting"
                    implicitHeight:Math.max(20,AppStyle.Typography.px(11)+8);font.pixelSize:AppStyle.Typography.px(11)
                    icon.source:AppStyle.Theme.icon("vpn");icon.color:"transparent";icon.width:14;icon.height:14
                    ToolTip.visible:hovered;ToolTip.text:"Only what is set to use a VPN goes through it: this computer's own network is unchanged"
                    onClicked:vpnDialog.open()
                }
                // Updates the extension schedule found, waiting for a person to review them.
                UiToolButton {
                    objectName:"ExtensionUpdatesStatus"
                    visible:root.isPrimary && root.workspace.extensionUpdatesWaiting>0
                    text:root.workspace.extensionUpdatesWaiting+(root.workspace.extensionUpdatesWaiting===1?" extension update":" extension updates")
                    implicitHeight:Math.max(20,AppStyle.Typography.px(11)+8);font.pixelSize:AppStyle.Typography.px(11)
                    icon.source:AppStyle.Theme.icon("packages");icon.color:"transparent";icon.width:14;icon.height:14
                    ToolTip.visible:hovered;ToolTip.text:"The Chrome Web Store has newer versions of browser extensions: review them before they are added"
                    onClicked:browserPane.extensionsDialogItem.showUpdates()
                }
                UiToolButton {
                    objectName:"ReportsPauseAll"
                    visible:root.isPrimary && root.reportsState.scheduled>0 && !root.reportsState.waiting_for_master
                    text:root.reportsState.paused?"Resume":"Pause all"
                    implicitHeight:Math.max(20,AppStyle.Typography.px(11)+8);font.pixelSize:AppStyle.Typography.px(11)
                    onClicked:root.action("reports_pause",{paused:!root.reportsState.paused})
                }
                PlainLabel {
                    id: logStatus
                    visible: root.activeLog !== null
                    text: root.activeLog && root.activeLog.problem ? "Log stopped" : "Logging"
                    color: root.activeLog && root.activeLog.problem ? AppStyle.Theme.color("#f58080") : AppStyle.Theme.color("#ffe2a0"); font.pixelSize:AppStyle.Typography.px(10)
                    MouseArea { id: logHover; anchors.fill: parent; hoverEnabled: true }
                    ToolTip.visible: logHover.containsMouse
                    ToolTip.text: root.activeLog ? (root.activeLog.problem ? root.activeLog.problem + "\n" : "") + root.activeLog.path : ""
                }
                PlainLabel { text: root.activeTab ? (AppStyle.MacKeys.mac ? "\u21e7\u2318C / V   |   " : "Ctrl+Shift+C / V   |   ") + root.terminalFontSize + " px" : root.sessions.length + (root.sessions.length === 1 ? " saved session" : " saved sessions"); color: root.muted; font.pixelSize:AppStyle.Typography.px(10) }
            }
        }
    }
    TextEdit { id: pasteBuffer; visible: false; textFormat: TextEdit.PlainText }
    IconMenu { id:sessionMenu
        IconMenuItem { symbol:"connect"; text:"Execute"; onTriggered:root.connectSession(root.selectedId) }
        IconMenuItem { symbol:"user"; text:"Connect as…"; enabled:(root.sessions.find(s => s.id === root.selectedId) || {settings:{}}).settings.protocol === "ssh"; onTriggered:root.prompt("connect_as") }
        IconMenuItem { symbol:"ping"; text:"Ping host"; onTriggered:root.activateResult(root.action("ping",{id:root.selectedId})) }
        // A certificate remembered for an RDP session; the next connection asks again. Linux only: on
        // Windows the Microsoft RDP control keeps its own choices.
        IconMenuItem { objectName:"ForgetRdpCertificate"; symbol:"delete"; text:"Forget remembered certificate"; visible:Qt.platform.os!=="windows" && (root.sessions.find(s => s.id === root.selectedId) || {settings:{}}).settings.protocol === "rdp"; height:visible?implicitHeight:0
            onTriggered:{const s=root.sessions.find(x=>x.id===root.selectedId);const r=root.action("rdp_forget_certificate",{host:s.host,port:s.port});manager.notice=!r.ok?r.error:r.value.forgot?"Forgot the certificate remembered for "+s.name+". The next connection asks again.":"No certificate was remembered for "+s.name+"."} }
        MenuSeparator {}
        IconMenuItem { symbol:"rename"; text:"Rename session…"; onTriggered:root.prompt("rename_session") }
        IconMenuItem { symbol:"palette"; text:"Choose icon…"; onTriggered:{root.iconSession=root.selectedId;sessionIconDialog.open()} }
        IconMenuItem { objectName:"auditRecord"; symbol:"find"; text:"Audit record…"; onTriggered:auditDialog.show(root.selectedId) }
        WorkspaceSendMenu { objectName:"copyToWorkspace"; title:"Copy to workspace" }
        WorkspaceSendMenu { objectName:"moveToWorkspace"; title:"Move to workspace"; moving:true }
        IconMenu { id:sessionColourMenu; title:"Tab colour"
            Instantiator { model:root.tabColors
                delegate:IconMenuItem { required property var modelData; text:modelData.label; icon.source:root.colourSwatch(modelData.color); onTriggered:root.setSessionEnvironment(modelData.id) }
                onObjectAdded:function(index,object){sessionColourMenu.insertItem(index,object)}
                onObjectRemoved:function(index,object){sessionColourMenu.removeItem(object)}
            }
            MenuSeparator {}
            IconMenuItem { text:"None, or as its folder"; onTriggered:root.setSessionEnvironment("") }
            IconMenuItem { symbol:"palette"; text:"Manage tab colours…"; onTriggered:tabColorsDialog.edit() }
        }
        IconMenuItem { visible:!AppStyle.MacKeys.mac; height:visible ? implicitHeight : 0; symbol:"session"; text:"Create desktop shortcut"; onTriggered:root.action("session_shortcut",{id:root.selectedId}) }
        IconMenuItem { symbol:"edit"; text:"Edit session…"; onTriggered:root.editSession(root.selectedId) }
        IconMenuItem { symbol:"delete"; text:"Delete session…"; onTriggered:removeDialog.open() }
        IconMenuItem { symbol:"duplicate"; text:"Duplicate session"; onTriggered: { const result=root.action("duplicate_session",{id:root.selectedId}); if (result.ok) root.selectedId=result.value } }
        IconMenuItem {symbol:"folder";text:"Move to folder…";onTriggered:{moveFolder.currentIndex=0;moveDialog.open()}}
        IconMenuItem { symbol:"export"; text:"Save session to file…"; onTriggered: root.exportSessions(root.selectedId,[],"") }
        MenuSeparator {}
        IconMenuItem { symbol:"copy"; text:"Copy session settings"; onTriggered: { const result=root.action("session_json",{id:root.selectedId}); if (result.ok) root.copyText(result.value) } }
    }
    // "Copy to workspace" and "Move to workspace", on a session, several or a folder.
    component WorkspaceSendMenu: IconMenu {
        id:sendMenu
        property bool moving:false
        property string folder:""
        enabled:root.workspaceList.length>1
        onAboutToShow:root.refreshWorkspaces()
        Instantiator { model:root.workspaceList.filter(w=>!w.current)
            delegate:IconMenuItem { required property var modelData; text:modelData.name; icon.source:root.colourSwatch(modelData.colour); onTriggered:root.sendToWorkspace(modelData.id,sendMenu.moving,sendMenu.folder) }
            onObjectAdded:function(index,object){sendMenu.insertItem(index,object)}
            onObjectRemoved:function(index,object){sendMenu.removeItem(object)} }
    }
    IconMenu {id:selectionMenu;objectName:"sessionSelectionMenu"
        IconMenuItem {symbol:"connect";text:"Open "+root.chosenIds.length+" sessions";onTriggered:root.openChosen()}
        IconMenuItem {symbol:"folder";text:"Move "+root.chosenIds.length+" sessions to folder…";onTriggered:{moveFolder.currentIndex=0;moveDialog.open()}}
        WorkspaceSendMenu { title:"Copy "+root.chosenIds.length+" sessions to workspace" }
        WorkspaceSendMenu { title:"Move "+root.chosenIds.length+" sessions to workspace"; moving:true }
        IconMenuItem {symbol:"export";text:"Export "+root.chosenIds.length+" sessions…";onTriggered:root.exportSessions("",root.chosenIds,"")}
        MenuSeparator {}
        IconMenuItem {symbol:"delete";text:"Delete "+root.chosenIds.length+" sessions…";onTriggered:removeManyDialog.open()}
    }
    UiDialog {id:removeManyDialog;anchors.centerIn:parent;modal:true;title:"Remove "+root.chosenIds.length+" saved sessions?";standardButtons:Dialog.Yes|Dialog.No
        PlainLabel {text:"Only their saved connection settings will be removed. Open connections are not affected."}
        onAccepted:root.removeChosen()}
    IconMenu {id:sessionsPaneMenu
        IconMenuItem {symbol:"session";text:"New session…";onTriggered:root.newSession("SSH")}
        IconMenuItem {symbol:"folder";text:"New folder…";onTriggered:root.editFolder("")}
        MenuSeparator {}
        IconMenuItem {symbol:"import";text:"Import from OpenSSH, PuTTY, MobaXterm, WinSCP or FileZilla…";onTriggered:foreignImportDialog.open()}
        IconMenuItem {symbol:"import";text:"Import LinXTerm sessions…";onTriggered:root.importSessions("")}
        IconMenuItem {symbol:"export";text:"Export all sessions…";onTriggered:root.exportSessions("",[],"")}
        MenuSeparator {}
        IconMenu { title:"Sort all sessions"
            IconMenuItem {objectName:"sortAllName";symbol:"sessions";text:"By name, A to Z";onTriggered:root.sortSessions("","name",false)}
            IconMenuItem {symbol:"sessions";text:"By name, Z to A";onTriggered:root.sortSessions("","name",true)}
            IconMenuItem {symbol:"network";text:"By host";onTriggered:root.sortSessions("","host",false)}
        }
    }
    IconMenu {id:folderMenu
        IconMenuItem {symbol:"session";text:"New session in this folder…";onTriggered:{root.newSession("SSH");sessionFolder.text=root.selectedFolder}}
        WorkspaceSendMenu { title:"Copy this folder to workspace"; folder:root.selectedFolder }
        WorkspaceSendMenu { title:"Move this folder to workspace"; folder:root.selectedFolder; moving:true }
        IconMenu { title:"Sort this folder"
            IconMenuItem {symbol:"sessions";text:"By name, A to Z";onTriggered:root.sortSessions(root.selectedFolder,"name",false)}
            IconMenuItem {symbol:"sessions";text:"By name, Z to A";onTriggered:root.sortSessions(root.selectedFolder,"name",true)}
            IconMenuItem {symbol:"network";text:"By host";onTriggered:root.sortSessions(root.selectedFolder,"host",false)}
        }
        IconMenu { id:folderColourMenu; title:"Tab colour for this folder"
            Instantiator { model:root.tabColors
                delegate:IconMenuItem { required property var modelData; text:modelData.label; icon.source:root.colourSwatch(modelData.color); onTriggered:root.setFolderEnvironment(modelData.id) }
                onObjectAdded:function(index,object){folderColourMenu.insertItem(index,object)}
                onObjectRemoved:function(index,object){folderColourMenu.removeItem(object)}
            }
            MenuSeparator {}
            IconMenuItem { text:"None"; onTriggered:root.setFolderEnvironment("") }
            IconMenuItem { symbol:"palette"; text:"Manage tab colours…"; onTriggered:tabColorsDialog.edit() }
        }
        IconMenuItem {symbol:"font";text:"Terminal settings for this folder…";onTriggered:root.editFolderTerminal(root.selectedFolder)}
        IconMenuItem {symbol:"undo";text:"Undo: sessions back to their own terminal settings";visible:root.folderTerminalUndo.length>0 && root.folderTerminalUndoFolder===root.selectedFolder;height:visible?implicitHeight:0;onTriggered:root.undoFolderTerminal()}
        IconMenuItem {symbol:"connect";text:"Open all sessions in this folder…";enabled:root.sessions.some(s=>s.folder===root.selectedFolder || s.folder.startsWith(root.selectedFolder+root.folderSeparator));onTriggered:root.openAllSessions(root.selectedFolder)}
        MenuSeparator {}
        IconMenuItem {symbol:"export";text:"Export this folder…";enabled:root.sessions.some(s=>s.folder===root.selectedFolder || s.folder.startsWith(root.selectedFolder+root.folderSeparator));onTriggered:root.exportSessions("",[],root.selectedFolder)}
        IconMenuItem {symbol:"import";text:"Import sessions into this folder…";onTriggered:root.importSessions(root.selectedFolder)}
        MenuSeparator {}
        IconMenuItem {symbol:"folder";text:"New subfolder…";onTriggered:root.editFolder("",root.selectedFolder)}
        IconMenuItem {symbol:"folder";text:"New folder…";onTriggered:root.editFolder("")}
        IconMenuItem {symbol:"edit";text:"Edit folder / icon / color…";onTriggered:root.editFolder(root.selectedFolder)}
        IconMenuItem {symbol:"delete";text:"Remove folder…";onTriggered:removeFolderDialog.open()}
    }
    UiDialog {id:folderDialog;modal:true;anchors.centerIn:parent;width:500;title:root.folderBefore.length?"Folder edition":"New session folder";standardButtons:Dialog.NoButton
        contentItem:ColumnLayout {spacing:16
            PlainLabel {visible:root.folderParent.length>0;text:"Inside "+root.folderParent;elide:Text.ElideMiddle;Layout.fillWidth:true;color:root.muted}
            RowLayout {PlainLabel {text:"Folder name"} UiTextField {id:folderName;Layout.fillWidth:true;maximumLength:120;selectByMouse:true} FolderSymbol {width:30;height:30;iconName:root.folderIcon;folderColor:root.folderColor}}
            RowLayout {IconButton {symbol:"folder";text:"Choose icon…";onClicked:folderIconDialog.open()} PlainLabel {text:"Color"} UiTextField {text:root.folderColor;maximumLength:7;Layout.preferredWidth:100;onTextEdited:root.folderColor=text}}
            RowLayout {Repeater {model:["#D4AF57","#75A8D8","#78B86A","#A59FAE","#D67171","#B18AD8","#6CBEB6"]
                delegate:Rectangle {required property string modelData;width:30;height:25;color:modelData;border.color:root.folderColor===modelData?AppStyle.Theme.color("#ffffff"):AppStyle.Theme.color("#555555");border.width:root.folderColor===modelData?2:1;MouseArea {anchors.fill:parent;onClicked:root.folderColor=parent.modelData}}
            }}
            PlainLabel {id:folderError;text:"";Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#e4b16b")}
            RowLayout {Layout.alignment:Qt.AlignHCenter
                IconButton {id:folderAccept;symbol:"accept";text:"OK";onClicked:{const result=root.action("folder_save",{previous:root.folderBefore,name:root.folderPath(root.folderParent,folderName.text),icon:root.folderIcon,color:root.folderColor});if(result.ok)folderDialog.close();else folderError.text=result.error}}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:folderDialog.close()}
            }
        }
    }
    // A session's own icon in the sidebar, instead of its protocol's.
    property string iconSession:""
    // Several sessions chosen with Ctrl or Shift; a plain click chooses one again.
    property var selectedIds:[]
    property string selectionAnchor:""
    readonly property var chosenIds:selectedIds.length>1?selectedIds:(selectedId?[selectedId]:[])
    function sessionOrder(){return sessionRows().filter(r=>!r.folderHeader).map(r=>r.id)}
    function chooseSession(id,modifiers){
        if(modifiers & Qt.ControlModifier){const base=selectedIds.length?selectedIds:(selectedId?[selectedId]:[]);const next=base.includes(id)?base.filter(x=>x!==id):base.concat([id]);selectedIds=next;selectionAnchor=id;selectedId=next.includes(id)?id:(next.length?next[next.length-1]:"");return}
        if((modifiers & Qt.ShiftModifier) && selectionAnchor){const order=sessionOrder(),a=order.indexOf(selectionAnchor),b=order.indexOf(id);if(a>=0 && b>=0){selectedIds=order.slice(Math.min(a,b),Math.max(a,b)+1);selectedId=id;return}}
        selectedIds=[id];selectionAnchor=id;selectedId=id
    }
    function openChosen(){const ids=chosenIds.slice();for(const id of ids)connectSession(id)}
    // Sessions put in order once, by name (numbers by value) or host; dragging still changes the order.
    function sortSessions(folder,by,descending){
        const result=root.action("sort_sessions",{folder:folder,by:by,descending:descending})
        if(result.ok)manager.notice="Put "+result.value.sorted+(result.value.sorted===1?" session":" sessions")+" in order"+(folder.length?" in "+folder:"")+"."
        else manager.notice=result.error
        return result
    }
    function moveChosen(folder){return root.action("move_sessions",{ids:chosenIds,folder:folder})}
    // One session, those chosen, a folder's or all of them. Each says all three: what an export that was
    // cancelled had chosen is not part of the next one.
    function exportSessions(id,ids,folder){sessionExportDialog.sessionId=id;sessionExportDialog.ids=ids;sessionExportDialog.folder=folder;sessionExportDialog.open()}
    function importSessions(folder){sessionImportDialog.folder=folder;sessionImportDialog.open()}
    function removeChosen(){const result=root.action("remove_sessions",{ids:chosenIds});if(result.ok){selectedIds=[];selectedId=""}return result}
    function setSessionIcon(id,icon){const result=root.action("session_icon",{id:id,icon:icon});if(!result.ok)manager.notice=result.error;return result.ok}
    UiDialog {id:sessionIconDialog;objectName:"sessionIconDialog";modal:true;anchors.centerIn:parent;width:470;title:"Choose a session icon";standardButtons:Dialog.Cancel
        contentItem:Flow {spacing:AppStyle.Density.gap
            ItemDelegate {width:66;height:58;padding:4;Accessible.name:AppStyle.Typography.textsIn(contentItem);contentItem:Column {spacing:2;Image {width:32;height:32;anchors.horizontalCenter:parent.horizontalCenter;source:AppStyle.Theme.icon("session");sourceSize:Qt.size(32,32)} PlainLabel {text:"Protocol";anchors.horizontalCenter:parent.horizontalCenter;font.pixelSize:AppStyle.Typography.px(10)}}
                onClicked:{root.setSessionIcon(root.iconSession,"");sessionIconDialog.close()}}
            Repeater {model:["ssh","rdp","vnc","telnet","serial","mosh","wsl","terminal","servers","network","globe","user","key","tools","system","files","xserver","session","database","db-postgresql","db-mysql","db-sqlserver","db-oracle","db-sqlite"]
                delegate:ItemDelegate {required property string modelData;width:66;height:58;padding:4;Accessible.name:AppStyle.Typography.textsIn(contentItem)
                    contentItem:Column {spacing:2;Image {width:32;height:32;anchors.horizontalCenter:parent.horizontalCenter;source:AppStyle.Theme.icon(modelData);sourceSize:Qt.size(32,32)} PlainLabel {text:root.iconLabel(modelData);anchors.horizontalCenter:parent.horizontalCenter;font.pixelSize:AppStyle.Typography.px(10)}}
                    onClicked:{root.setSessionIcon(root.iconSession,modelData);sessionIconDialog.close()}}
            }
        }
    }
    UiDialog {id:folderIconDialog;modal:true;anchors.centerIn:parent;width:420;title:"Choose a folder icon";standardButtons:Dialog.Cancel
        contentItem:Flow {spacing:AppStyle.Density.gap
            Repeater {model:["folder","ssh","rdp","servers","terminal","network","user","globe","tools","key"]
                delegate:ItemDelegate {required property string modelData;width:66;height:58;padding:4;Accessible.name:AppStyle.Typography.textsIn(contentItem);contentItem:Column {spacing:2;FolderSymbol {width:32;height:32;anchors.horizontalCenter:parent.horizontalCenter;iconName:modelData;folderColor:root.folderColor} PlainLabel {text:root.iconLabel(modelData);anchors.horizontalCenter:parent.horizontalCenter;font.pixelSize:AppStyle.Typography.px(10)}} onClicked:{root.folderIcon=modelData;folderIconDialog.close()}}
            }
        }
    }
    FolderTerminalDialog {
        id:folderTerminalDialog
        schemes:root.sessionSchemes.slice(1);macros:root.workspaceData.macros;highlightSets:root.highlightSets;globalFontSize:root.preferences.font_size
        onSave:function(terminal,follow){root.saveFolderTerminal(folder,terminal,follow)}
    }
    UiDialog {id:removeFolderDialog;modal:true;anchors.centerIn:parent;title:"Remove session folder?";standardButtons:Dialog.Yes|Dialog.No
        PlainLabel {text:"Saved sessions and subfolders inside it move up one level. Nothing is deleted, and open connections are not affected.";wrapMode:Text.WordWrap;width:410}
        onAccepted:root.action("folder_delete",{previous:root.selectedFolder})
    }
    UiDialog {id:openAllDialog;modal:true;anchors.centerIn:parent;title:"Open all sessions?";standardButtons:Dialog.Yes|Dialog.No
        PlainLabel {text:"This connects to "+root.openAllIds.length+(root.openAllIds.length===1?" session":" sessions")+" in "+root.selectedFolder+", including its subfolders. Each one asks to sign in as usual.";wrapMode:Text.WordWrap;width:410}
        onAccepted:root.openAllIds.forEach(id=>root.connectSession(id))
    }
    UiDialog {id:moveDialog;modal:true;anchors.centerIn:parent;width:430;title:"Move session to folder";standardButtons:Dialog.Ok|Dialog.Cancel
        UiComboBox {id:moveFolder;width:parent.width;model:["User sessions (ungrouped)"].concat(root.folderNames())}
        onAccepted:{const folder=moveFolder.currentIndex>0?moveFolder.currentText:"";if(root.selectedIds.length>1)root.moveChosen(folder);else root.action("move_session",{id:root.selectedId,folder:folder})}
    }
    IconMenu { id: newTabMenu; IconMenuItem { symbol:"terminal"; text:"Local terminal"; onTriggered: root.localTerminal() } IconMenuItem { symbol:"session"; text:"New session…"; onTriggered: root.newSession("SSH") } }
    IconMenu { id:terminalMenu
        IconMenuItem { symbol:"copy"; text:"Copy selection"; enabled:terminalText.selectedText.length > 0; onTriggered:root.focusedPane.copySelection() }
        IconMenuItem { symbol:"copy"; text:"Copy visible output"; onTriggered:root.copyText(root.frame.plain || "") }
        IconMenuItem { symbol:"paste"; text:"Paste…"; onTriggered:root.pasteClipboard() }
        IconMenuItem { symbol:"find"; text:"Find in visible output…"; onTriggered: { root.findVisible=true; findText.forceActiveFocus() } }
        IconMenuItem { symbol:"save"; text:"Save terminal text…"; onTriggered:textExportDialog.open() }
        IconMenuItem { symbol:"find"; text:"Highlighting…"; onTriggered:highlightDialog.open() }
        MenuSeparator {}
        IconMenuItem { symbol:"reconnect"; text:"Back to live output"; onTriggered:manager.scroll_terminal(root.activeTab,-10000) }
        IconMenuItem { symbol:"close"; text:"Close terminal…"; onTriggered:root.requestCloseTab() }
    }
    IconMenu {
        id:groupMenu; objectName:"TabGroupMenu"
        property var group:null
        Instantiator {
            model:groupMenu.group ? groupMenu.group.members : []
            delegate:IconMenuItem {
                required property string modelData
                objectName:"TabGroupMember-"+modelData
                text:root.tabName(modelData) + (root.activityMark(modelData).length || root.wentQuiet(modelData) ? "  •" : "")
                checkable:true; checked:root.activeTab===modelData
                onTriggered:root.showMember(modelData)
            }
            onObjectAdded:function(index,object) { groupMenu.insertItem(index,object) }
            onObjectRemoved:function(index,object) { groupMenu.removeItem(object) }
        }
        MenuSeparator {}
        IconMenuItem { symbol:"rename"; text:"Rename group…"; onTriggered:groupDialog.rename(groupMenu.group) }
        IconMenuItem { symbol:"sessions"; text:"Change the group…"; onTriggered:groupDialog.openFor(groupMenu.group.shown) }
        IconMenuItem { text:"Ungroup"; onTriggered:root.ungroup(groupMenu.group.id) }
        MenuSeparator {}
        IconMenuItem { symbol:"view"; text:"Move group to a new window"; onTriggered:root.moveGroupToNewWindow(groupMenu.group) }
        IconMenuItem { symbol:"home"; text:"Move group to the main window"; visible:!root.isPrimary; height:visible?implicitHeight:0; onTriggered:root.moveGroupToMainWindow(groupMenu.group) }
    }
    UiDialog {
        id:groupDialog; objectName:"GroupTabsDialog"; modal:true; anchors.centerIn:parent
        title:renaming ? "Rename the group" : existing ? "Change the group" : "Group tabs"
        standardButtons:Dialog.Ok | Dialog.Cancel
        property var renaming:null
        property var existing:null
        property var chosen:[]
        function openFor(id) { renaming=null; existing=root.groupOf(id); chosen=existing ? existing.members.slice() : [id]; groupName.text=existing ? existing.name : ""; open() }
        function rename(group) { renaming=group; existing=null; chosen=[]; groupName.text=group.name; open() }
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            PlainLabel { text:"Name" }
            UiTextField { id:groupName; objectName:"GroupTabsName"; Layout.preferredWidth:340; maximumLength:40; placeholderText:"For example: Dev systems" }
            PlainLabel { visible:!groupDialog.renaming; text:"Tabs in the group: choose two or more" }
            Repeater {
                model:groupDialog.renaming ? [] : root.terminals.filter(t => { const g = root.groupOf(t.id); return !g || g === groupDialog.existing })
                UiCheckBox {
                    required property var modelData
                    text:modelData.name; checked:groupDialog.chosen.indexOf(modelData.id) >= 0
                    onToggled:groupDialog.chosen = checked ? groupDialog.chosen.concat([modelData.id]) : groupDialog.chosen.filter(id => id !== modelData.id)
                }
            }
        }
        onAccepted: {
            if (renaming) { root.renameGroup(renaming.id, groupName.text); return }
            if (existing) root.ungroup(existing.id)
            const made = root.groupTabs(chosen, groupName.text)
            if (made) root.showMember(made.shown)
        }
    }
    IconMenu { id:tabMenu
        IconMenuItem { symbol:"rename"; text:"Set tab title…"; onTriggered:root.prompt("rename_tab") }
        IconMenuItem {text:"Move tab left";enabled:root.activeTabIndex>0;onTriggered:workspace.shiftTab(root.activeTab,root.windowKey,-1)}
        IconMenuItem {text:"Move tab right";enabled:root.activeTabIndex>=0 && root.activeTabIndex<root.terminals.length-1;onTriggered:workspace.shiftTab(root.activeTab,root.windowKey,1)}
        IconMenuItem {symbol:"view";text:root.isPrimary ? "Detach tab to a new window" : "Move tab to another window";onTriggered:workspace.detach(root.activeTab,root)}
        IconMenuItem {symbol:"home";text:"Attach tab to main window";visible:!root.isPrimary;onTriggered:workspace.attach(root.activeTab)}
        IconMenuItem { symbol:"duplicate"; text:"Duplicate tab"; onTriggered:root.activateResult(root.action("duplicate_tab",{id:root.activeTab})) }
        IconMenuItem { symbol:"reconnect"; text:"Reconnect…"; onTriggered:reconnectDialog.open() }
        IconMenuItem { objectName:"ShareTabItem"; symbol:"link"; text:"Share this tab…"; enabled:root.shareableTab; onTriggered:root.openShareDialog() }
        MenuSeparator {}
        IconMenuItem { objectName:"GroupTabsItem"; symbol:"sessions"; text:root.groupOf(root.activeTab) ? "Change the group…" : "Group tabs…"; enabled:root.terminals.length>1; onTriggered:groupDialog.openFor(root.activeTab) }
        IconMenuItem { text:"Take out of the group"; visible:!!root.groupOf(root.activeTab); height:visible?implicitHeight:0; onTriggered:root.takeOut(root.activeTab) }
        IconMenuItem { text:"Ungroup"; visible:!!root.groupOf(root.activeTab); height:visible?implicitHeight:0; onTriggered:root.ungroup(root.groupOf(root.activeTab).id) }
        IconMenuItem { objectName:"CloseGroupItem"; symbol:"close"; text:"Close the group…"; visible:!!root.groupOf(root.activeTab); height:visible?implicitHeight:0; onTriggered:root.requestCloseGroup(root.activeTab) }
        IconMenu { id:silenceMenu; objectName:"SilenceMenu"; title:"Watch for silence"
            enabled:!!root.activity[root.activeTab]
            IconMenuItem { text:"Off"; checkable:true; checked:((root.silenceWatch[root.activeTab] || {}).seconds || 0)===0; onTriggered:root.watchSilence(root.activeTab,0) }
            IconMenuItem { text:"10 seconds of quiet"; checkable:true; checked:((root.silenceWatch[root.activeTab] || {}).seconds || 0)===10; onTriggered:root.watchSilence(root.activeTab,10) }
            IconMenuItem { text:"30 seconds of quiet"; checkable:true; checked:((root.silenceWatch[root.activeTab] || {}).seconds || 0)===30; onTriggered:root.watchSilence(root.activeTab,30) }
            IconMenuItem { text:"1 minute of quiet"; checkable:true; checked:((root.silenceWatch[root.activeTab] || {}).seconds || 0)===60; onTriggered:root.watchSilence(root.activeTab,60) }
            IconMenuItem { text:"5 minutes of quiet"; checkable:true; checked:((root.silenceWatch[root.activeTab] || {}).seconds || 0)===300; onTriggered:root.watchSilence(root.activeTab,300) }
        }
        MenuSeparator {}
        IconMenuItem { symbol:"close"; text:"Close terminal…"; onTriggered:root.requestCloseTab() }
        IconMenuItem { objectName:"CloseAllItem"; symbol:"close"; text:"Close all tabs…"; enabled:workspace.allTabs.length>1; onTriggered:root.requestCloseAll() }
    }
    IconMenu { id:macroContext
        IconMenuItem { symbol:"connect"; text:"Execute"; enabled:root.activeTab !== ""; onTriggered:root.runMacro(root.selectedMacro) }
        IconMenuItem { symbol:"edit"; text:"Edit / rename / hotkey…"; onTriggered:root.editMacro() }
        IconMenuItem { symbol:"duplicate"; text:"Duplicate"; onTriggered:root.action("macro_duplicate",{id:root.selectedMacro}) }
        IconMenuItem { symbol:"delete"; text:"Delete…"; onTriggered:deleteMacroDialog.open() }
    }

    UiDialog {
        id: sessionDialog
        anchors.centerIn: parent; width: Math.min(root.width - 50, 930); height: Math.min(root.height - 40, 700)
        modal: true; padding: 16; title: "Session settings"
        // The title bar sits inside the border, as every other dialog's does, so the border runs all round.
        header: Item {
            objectName: "sessionDialogHeader"
            implicitHeight: Math.max(29,AppStyle.Typography.lineHeight+8)
            Rectangle {
                anchors.fill: parent; anchors.topMargin: 1; anchors.leftMargin: 1; anchors.rightMargin: 1
                radius: 4; color: AppStyle.Theme.color("#202020")
                // Square lower corners against the dialog body; Qt 6.4 has no per-corner radius.
                Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.bottom: parent.bottom; height: parent.height / 2; color: parent.color }
                PlainLabel { anchors.left: parent.left; anchors.leftMargin: 8; anchors.verticalCenter: parent.verticalCenter; text: root.editingId ? "Session settings - " + sessionName.text : "Session settings"; font.pixelSize:AppStyle.Typography.px(11) }
                UiToolButton { anchors.right: parent.right; width: 30; height:AppStyle.Density.height; text: "\u00d7"; onClicked: sessionDialog.close() }
            }
        }
        contentItem: ColumnLayout {
            id: sessionContents; spacing:AppStyle.Density.gap
            UiComboBox { id: protocol; visible: false; model: ["SSH", "RDP", "Telnet", "Rlogin", "Rsh", "Serial", "Mosh", "Xdmcp", "WSL", "Shell", "FTP", "SFTP", "VNC", "Browser", "File", "Aws S3", "Database"]; onCurrentTextChanged: {port.text = root.protocolPorts[currentText];root.detect(currentText)} }
            RowLayout {
                Layout.fillWidth: true; Layout.preferredHeight: 66; Layout.minimumHeight: 66; Layout.maximumHeight: 66; Layout.fillHeight: false; spacing: 2
                Repeater {
                    model: ["SSH","Telnet","Rsh","Rlogin","Xdmcp","RDP","VNC","FTP","SFTP","Serial","File","Shell","Browser","Mosh","Aws S3","WSL","Database"]
                    delegate: UiToolButton {
                        id: protocolTile
                        required property string modelData
                        // Its words are drawn by a label of its own, which a screen reader does not hear as the button's.
                        Accessible.name: modelData + " session"
                        enabled: protocol.model.includes(modelData) && (modelData !== "WSL" || Qt.platform.os === "windows")
                        Layout.fillWidth: true; Layout.preferredWidth: 56; Layout.minimumWidth: 42; Layout.fillHeight: true
                        padding: 4
                        contentItem: Column {
                            spacing: 5
                            ProtocolSymbol { anchors.horizontalCenter: parent.horizontalCenter; kind: protocolTile.modelData; available: protocolTile.enabled }
                            PlainLabel { width: parent.width; text: protocolTile.modelData; horizontalAlignment: Text.AlignHCenter; font.pixelSize:AppStyle.Typography.px(11); color: protocolTile.enabled ? root.ink : AppStyle.Theme.color("#777777") }
                        }
                        background: Rectangle { color: protocol.currentText === protocolTile.modelData ? AppStyle.Theme.color("#303840") : protocolTile.hovered ? AppStyle.Theme.color("#252525") : "transparent"; border.color: protocol.currentText === protocolTile.modelData ? AppStyle.Theme.color("#737d84") : "transparent" }
                        onClicked: protocol.currentIndex = protocol.model.indexOf(modelData)
                    }
                }
            }
            GroupBox {
                title: "Basic " + protocol.currentText + " settings"
                label:IconLabel { symbol:root.protocolIcon(protocol.currentText.toLowerCase()); text:"Basic " + protocol.currentText + " settings" }
                Layout.fillWidth: true; Layout.preferredHeight: 83; Layout.minimumHeight: 83; Layout.maximumHeight: 83; Layout.fillHeight: false
                contentItem: RowLayout {
                    spacing: 10
                    PlainLabel { text: root.hostHeading(protocol.currentText); font.pixelSize:AppStyle.Typography.px(11) }
                    SessionField { id: host; Layout.preferredWidth: 200; Layout.minimumWidth: 110; placeholderText: root.hostHint(protocol.currentText) }
                    UiComboBox { objectName:"detectedTargets"; visible:root.detected.length>0; Layout.preferredWidth:150; model:root.detected; onActivated:host.text=currentText; ToolTip.visible:hovered; ToolTip.text:"Found on this computer" }
                    Item { Layout.fillWidth: true }
                    UiCheckBox { id: specifyUsername; visible: !root.hostlessForm && protocol.currentText !== "Xdmcp" && !root.sqliteForm; text: protocol.currentText === "Aws S3" ? "Specify access key ID" : "Specify username"; implicitHeight:AppStyle.Density.height; padding: 2; font.pixelSize:AppStyle.Typography.px(11) }
                    SessionField { id: username; visible: !root.hostlessForm && protocol.currentText !== "Xdmcp" && !root.sqliteForm; Layout.preferredWidth: 155; Layout.minimumWidth: 100; enabled: specifyUsername.checked; placeholderText:protocol.currentText === "Aws S3" ? "Access key ID" : "Username" }
                    Item { Layout.fillWidth: true }
                    PlainLabel { visible: !root.hostlessForm; text: "Port"; font.pixelSize:AppStyle.Typography.px(11) }
                    SessionField { id: port; Accessible.name: "Port"; visible: !root.hostlessForm; text: "22"; Layout.preferredWidth: 65; Layout.minimumWidth: 55; validator: IntValidator { bottom: 1; top: 65535 } }
                }
            }
            ColumnLayout {
                Layout.fillWidth: true; Layout.fillHeight: true; spacing: 0
                TabBar {
                    id: advancedTabs; Layout.fillWidth: true; Layout.preferredHeight:Math.max(29,AppStyle.Density.height+2); clip: true
                    IconTab { symbol:root.protocolIcon(protocol.currentText.toLowerCase()); text: "Advanced " + protocol.currentText + " settings"; width:Math.max(190,implicitContentWidth+30); height:Math.max(29,AppStyle.Density.height+2); implicitHeight:Math.max(29,AppStyle.Density.height+2); topPadding: 0; bottomPadding: 0; font.pixelSize:AppStyle.Typography.px(11) }
                    IconTab { symbol:"terminal"; text: "Terminal settings"; visible:protocol.currentText === "SSH"; enabled:visible; width:visible ? 150 : 0; height: 29; implicitHeight: 29; topPadding: 0; bottomPadding: 0; font.pixelSize:AppStyle.Typography.px(11) }
                    IconTab { symbol:"network"; text: "Network settings"; width: 150; height: 29; implicitHeight: 29; topPadding: 0; bottomPadding: 0; font.pixelSize:AppStyle.Typography.px(11) }
                    IconTab { objectName:"bookmarkTab"; symbol:"sessions"; text: "Bookmark settings"; width: 160; height: 29; implicitHeight: 29; topPadding: 0; bottomPadding: 0; font.pixelSize:AppStyle.Typography.px(11) }
                    IconTab { objectName:"auditTab"; symbol:"find"; text: "Audit settings"; width: 140; height: 29; implicitHeight: 29; topPadding: 0; bottomPadding: 0; font.pixelSize:AppStyle.Typography.px(11) }
                }
                Rectangle {
                    Layout.fillWidth: true; Layout.fillHeight: true; Layout.minimumHeight: 210; color: AppStyle.Theme.color("#131313"); border.color: AppStyle.Theme.color("#777777"); clip: true
                    // A page taller than the room here scrolls, rather than being cut off: the
                    // database page's notes ran under the dialog's buttons.
                    Flickable {
                        id: advancedScroll; objectName: "sessionAdvancedScroll"; anchors.fill: parent; anchors.margins: 1; clip: true
                        contentWidth: width; contentHeight: advancedStack.height + 44; boundsBehavior: Flickable.StopAtBounds
                        ScrollBar.vertical: ScrollBar { policy: advancedScroll.contentHeight > advancedScroll.height + 1 ? ScrollBar.AlwaysOn : ScrollBar.AsNeeded }
                    StackLayout {
                        id: advancedStack
                        readonly property var page: children[currentIndex] || null
                        // The page's height, measured a moment after it changes: bound directly, the page's
                        // size and this one's went round in a loop.
                        property real pageHeight: 0
                        function measure() { pageHeight = page ? page.implicitHeight : 0 }
                        onPageChanged: Qt.callLater(measure)
                        Connections { target: advancedStack.page; function onImplicitHeightChanged() { Qt.callLater(advancedStack.measure) } }
                        x: 21; y: 21; width: advancedScroll.width - 42; height: Math.max(advancedScroll.height - 42, pageHeight); currentIndex: advancedTabs.currentIndex
                        ColumnLayout {
                            spacing: 8
                            RowLayout {
                                visible: root.sshSignIn; Layout.fillWidth: true
                                UiCheckBox { id: usePrivateKey; text: "Use private key"; font.pixelSize:AppStyle.Typography.px(12) }
                                SessionField { id: identityFile; enabled: usePrivateKey.checked; Layout.fillWidth: true; placeholderText: "Path to an OpenSSH private key file" }
                                IconButton { symbol:"folder"; text:"Browse..."; enabled: usePrivateKey.checked; implicitHeight:AppStyle.Density.height; onClicked: keyFileDialog.open() }
                            }
                            RowLayout { visible:root.sshSignIn
                                UiCheckBox { id:compression; text:"Compression"; font.pixelSize:AppStyle.Typography.px(11); ToolTip.visible:hovered; ToolTip.text:"Unchecked keeps your SSH configuration value." }
                                UiCheckBox { id:forwardX11; text:root.preferences.x11_allowed?"X11 forwarding":"X11 forwarding (off in Settings, X11)"; font.pixelSize:AppStyle.Typography.px(11)
                                    ToolTip.visible:hovered && !root.preferences.x11_allowed; ToolTip.delay:600; ToolTip.text:"X11 forwarding is turned off for all sessions until it is allowed in Settings, X11." }
                                UiCheckBox { id:forwardAgent; text:"Agent forwarding"; font.pixelSize:AppStyle.Typography.px(11) }
                            }
                            RowLayout { visible:protocol.currentText === "SSH" || protocol.currentText === "Rsh"; Layout.fillWidth:true
                                IconLabel { symbol:"terminal"; text:"Execute command"; font.pixelSize:AppStyle.Typography.px(11) } SessionField { id:remoteCommand; Layout.fillWidth:true; placeholderText:"Optional command on the remote host" }
                            }
                            GridLayout { objectName:"serialSettings"; visible:protocol.currentText === "Serial"; columns:4; Layout.fillWidth:true; columnSpacing:12
                                PlainLabel {text:"Speed"} UiComboBox {id:serialBaud;editable:true;Layout.preferredWidth:120;model:["1200","2400","4800","9600","14400","19200","38400","57600","115200","230400","460800","921600"];currentIndex:3}
                                PlainLabel {text:"Data bits"} UiComboBox {id:serialData;Layout.preferredWidth:80;model:["5","6","7","8"];currentIndex:3}
                                PlainLabel {text:"Parity"} UiComboBox {id:serialParity;Layout.preferredWidth:120;model:["none","even","odd"]}
                                PlainLabel {text:"Stop bits"} UiComboBox {id:serialStop;Layout.preferredWidth:80;model:["1","2"]}
                                PlainLabel {text:"Flow control"} UiComboBox {id:serialFlow;Layout.preferredWidth:120;model:["none","hardware","software"]}
                                PlainLabel {text:"Send Enter as"} UiComboBox {id:serialEnding;model:["CR","LF","CR + LF"];ToolTip.visible:hovered;ToolTip.text:"Also applies to pasted line endings."}
                                UiCheckBox {id:serialEcho;Layout.columnSpan:4;text:"Local echo (show what you type)";ToolTip.visible:hovered;ToolTip.text:"Use when the device does not echo your input."}
                            }
                            UiCheckBox { id:browserKeep; objectName:"browserKeep"; visible:protocol.currentText === "Browser"; text:"Keep cookies and sign-ins for sites between runs (stored on this computer)" }
                            UiCheckBox { id:browserHistory; objectName:"browserHistory"; visible:protocol.currentText === "Browser" && root.browserOwn; text:"Keep history, and suggest its pages in the address bar (stored on this computer)" }
                            RowLayout { visible:protocol.currentText === "Browser"; Layout.fillWidth:true
                                IconLabel { symbol:"globe"; text:"Open in"; font.pixelSize:AppStyle.Typography.px(11) }
                                UiComboBox { id:browserOpenIn; objectName:"browserOpenIn"; Layout.fillWidth:true; model:root.browserChoiceLabels }
                            }
                            RowLayout { visible:protocol.currentText === "Browser" && root.browserOwn; Layout.fillWidth:true
                                IconLabel { symbol:"globe"; text:"Tell sites this is"; font.pixelSize:AppStyle.Typography.px(11) }
                                UiComboBox { id:browserIdentity; objectName:"browserIdentity"; Layout.fillWidth:true; model:["LinXTerm's own browser","Chrome","Firefox"] }
                            }
                            PlainLabel { visible:protocol.currentText === "Browser" && root.browserOwn && browserIdentity.currentIndex>0; Layout.fillWidth:true; wrapMode:Text.WordWrap; font.pixelSize:AppStyle.Typography.px(11)
                                text:"Sites are told this session is that browser, for ones that refuse a browser built into another app, such as Google's sign-in. It keeps its sign-ins apart from other sessions, and extensions do not run in it. A site may still refuse it." }
                            UiCheckBox { id:browserUsual; objectName:"browserUsual"; visible:protocol.currentText === "Browser" && root.browserOutside; text:"Use the browser's usual profile, with its own sign-ins and extensions" }
                            PlainLabel { objectName:"chromeTabNote"; visible:protocol.currentText === "Browser" && root.browserChoice===root.chromeTabKey; Layout.fillWidth:true; wrapMode:Text.WordWrap; font.pixelSize:AppStyle.Typography.px(11)
                                text:root.chromeMissing.length?root.chromeMissing+(manager.from_store?"":" LinXTerm's own browser shows the page here."):"Your installed Chrome, with its own tabs, address bar and extensions, in a profile LinXTerm keeps apart from your usual one. Sessions that keep sign-ins share that profile." }
                            PlainLabel { objectName:"firefoxTabNote"; visible:protocol.currentText === "Browser" && root.browserChoice===root.firefoxTabKey; Layout.fillWidth:true; wrapMode:Text.WordWrap; font.pixelSize:AppStyle.Typography.px(11)
                                text:root.firefoxMissing.length?root.firefoxMissing+(manager.from_store?"":" LinXTerm's own browser shows the page here."):"Your installed Firefox, with its own tabs, address bar and extensions, in a profile LinXTerm keeps apart from your usual one. Sessions that keep sign-ins share that profile. AI agents cannot use it: choose Chrome"+(manager.from_store?"":" or LinXTerm's own browser")+" for that." }
                            PlainLabel { visible:protocol.currentText === "Browser" && root.browserOutside; Layout.fillWidth:true; wrapMode:Text.WordWrap; font.pixelSize:AppStyle.Typography.px(11)
                                text:manager.from_store?"The page opens in a window of its own. Downloads to a connected system, the page list and agent control do not work there.":"For sites that refuse a browser built into another app, such as Google's sign-in, and for extensions. Downloads to a connected system, the page list and agent control work only in LinXTerm's own browser." }
                            UiCheckBox { id:vncClipboard; objectName:"vncClipboard"; visible:protocol.currentText === "VNC"; text:"Share clipboard text with this desktop" }
                            RowLayout { visible:protocol.currentText === "VNC"; Layout.fillWidth:true
                                PlainLabel { text:"Your pointer over the desktop" }
                                UiComboBox { id:vncPointer; objectName:"vncPointer"; Layout.fillWidth:true; model:["As in Configuration ("+configurationDialog.vncPointerText(root.preferences.vnc_pointer).toLowerCase()+")"].concat(configurationDialog.vncPointers.map(p=>p.text)) }
                            }
                            UiCheckBox { id:vncViewOnly; visible:protocol.currentText === "VNC"; text:"View only: show the desktop, and send it nothing"; font.pixelSize:AppStyle.Typography.px(11) }
                            RowLayout { visible:protocol.currentText === "FTP"; Layout.fillWidth:true
                                IconLabel { symbol:"key"; text:"Security"; font.pixelSize:AppStyle.Typography.px(11) }
                                UiComboBox { id:ftpSecurity; Layout.fillWidth:true; model:["Encrypted: FTPS, explicit (usually port 21)","Encrypted: FTPS, implicit (usually port 990)","Not encrypted"]; onActivated:{if(currentIndex===1 && port.text==="21")port.text="990";else if(currentIndex!==1 && port.text==="990")port.text="21"} }
                            }
                                UiCheckBox { id:ftpActive; objectName:"ftpActive"; visible:protocol.currentText==="FTP"; text:"Active mode: the server connects back to this computer"; Layout.fillWidth:true }
                            GridLayout { visible:protocol.currentText === "Database"; columns:2; Layout.fillWidth:true
                                IconLabel { symbol:"packages"; text:"Engine"; font.pixelSize:AppStyle.Typography.px(11) }
                                UiComboBox { id:dbEngine; objectName:"dbEngine"; Layout.fillWidth:true; model:root.dbEngines.map(e=>e.name); onActivated:{port.text=root.dbEngines[currentIndex].port;if(root.dbEngines[currentIndex].id==="sqlite" && !host.text.length)host.text="localhost"} }
                                IconLabel { symbol:"folder"; text:root.dbEngines[dbEngine.currentIndex].id==="sqlite"?"File":"Database"; font.pixelSize:AppStyle.Typography.px(11) }
                                RowLayout { Layout.fillWidth:true
                                    SessionField { id:dbDatabase; objectName:"dbDatabase"; Layout.fillWidth:true; placeholderText:root.dbEngines[dbEngine.currentIndex].id==="sqlite"?"The SQLite file on this computer":root.dbEngines[dbEngine.currentIndex].id==="oracle"?"The service name, such as FREEPDB1":"Optional: the account's own when empty" }
                                    IconButton { visible:root.dbEngines[dbEngine.currentIndex].id==="sqlite"; symbol:"folder"; text:"Browse…"; onClicked:dbFileDialog.open() }
                                }
                                IconLabel { symbol:"user"; text:"Sign in"; font.pixelSize:AppStyle.Typography.px(11); visible:root.dbEngines[dbEngine.currentIndex].id==="sqlserver" }
                                UiComboBox { id:dbAuth; objectName:"dbAuth"; Layout.fillWidth:true; visible:root.dbEngines[dbEngine.currentIndex].id==="sqlserver"; model:root.dbAuthNames }
                                IconLabel { symbol:"ssh"; text:"Reach it"; font.pixelSize:AppStyle.Typography.px(11); visible:root.dbEngines[dbEngine.currentIndex].id!=="sqlite" }
                                UiComboBox { id:dbTunnel; objectName:"dbTunnel"; Layout.fillWidth:true; visible:root.dbEngines[dbEngine.currentIndex].id!=="sqlite"; model:root.dbTunnels.map(t=>t.name) }
                                IconLabel { symbol:"key"; text:"Encryption"; font.pixelSize:AppStyle.Typography.px(11); visible:root.dbEngines[dbEngine.currentIndex].id!=="sqlite" }
                                UiComboBox { id:dbSecurity; objectName:"dbSecurity"; Layout.fillWidth:true; visible:root.dbEngines[dbEngine.currentIndex].id!=="sqlite"; model:root.dbSecurityNames }
                            }
                            UiCheckBox { id:dbReadOnly; objectName:"dbReadOnly"; visible:protocol.currentText === "Database"; text:"Read-only: queries may not change anything"; font.pixelSize:AppStyle.Typography.px(11) }
                            UiCheckBox { id:dbProduction; objectName:"dbProduction"; visible:protocol.currentText === "Database"; text:"Production: ask before anything that may change data"; font.pixelSize:AppStyle.Typography.px(11) }
                            UiCheckBox { id:dbRemember; objectName:"dbRemember"; visible:protocol.currentText === "Database" && root.dbEngines[dbEngine.currentIndex].id!=="sqlite"; text:"Remember the password in the system vault"; font.pixelSize:AppStyle.Typography.px(11) }
                            UiFileDialog { id:dbFileDialog; title:"Choose the SQLite file"; nameFilters:["SQLite databases (*.db *.sqlite *.sqlite3 *.db3)","All files (*)"]; onAccepted:dbDatabase.text=dbFileDialog.toPath(selectedFile) }
                            GridLayout { visible:protocol.currentText === "Aws S3"; columns:2; Layout.fillWidth:true
                                IconLabel { symbol:"folder"; text:"Bucket"; font.pixelSize:AppStyle.Typography.px(11) } SessionField { id:s3Bucket; objectName:"s3Bucket"; Layout.fillWidth:true; placeholderText:"Empty lists every bucket this key can see" }
                                IconLabel { symbol:"globe"; text:"Region"; font.pixelSize:AppStyle.Typography.px(11) } SessionField { id:s3Region; objectName:"s3Region"; Layout.fillWidth:true; text:"us-east-1" }
                            }
                            UiCheckBox { id:s3Remember; objectName:"s3Remember"; visible:protocol.currentText === "Aws S3"; text:"Remember the secret key in the system vault"; font.pixelSize:AppStyle.Typography.px(11) }
                            UiCheckBox { id:s3Token; objectName:"s3Token"; visible:protocol.currentText === "Aws S3"; text:"Temporary credentials: ask for a session token each time"; font.pixelSize:AppStyle.Typography.px(11) }
                            UiCheckBox { id:s3Http; objectName:"s3Http"; visible:protocol.currentText === "Aws S3"; text:"Not encrypted (HTTP), for a service on your own network"; font.pixelSize:AppStyle.Typography.px(11); onToggled:{if(checked && port.text==="443")port.text="80";else if(!checked && port.text==="80")port.text="443"} }
                            RowLayout { visible:protocol.currentText === "Shell"; Layout.fillWidth:true
                                IconLabel { symbol:"folder"; text:"Start in"; font.pixelSize:AppStyle.Typography.px(11) } SessionField { id:shellFolder; Layout.fillWidth:true; placeholderText:"Optional folder" }
                            }
                            // RDP's settings in the reference's three groups: Connection, Local resources and Display
                            // (with the console session, a start program, the certificate check, Windows
                            // key combinations, ports, every drive, a fixed size, colour depth and the experience).
                            GridLayout { visible:protocol.currentText === "RDP"; columns:2; Layout.fillWidth:true
                                PlainLabel { Layout.columnSpan:2; text:"Connection"; font.bold:true }
                                IconLabel { symbol:"user"; text:"Domain" } SessionField { id:rdpDomain; Layout.fillWidth:true; placeholderText:"Optional" }
                                IconLabel {symbol:"key";text:"Password saving"}
                                UiComboBox {id:rdpSave;Layout.fillWidth:true;model:["Application preference","Save credentials in system vault","Do not save or reuse credentials"]}
                                UiCheckBox { id:rdpAdmin; objectName:"rdpAdmin"; Layout.columnSpan:2; text:"Connect to the console session (administration)"
                                    ToolTip.visible:hovered; ToolTip.delay:1000; ToolTip.text:"The session at the computer's own screen, as mstsc /admin connects; on a server it uses no Remote Desktop licence" }
                                IconLabel {symbol:"terminal";text:"Start program"}
                                SessionField {id:rdpProgram;objectName:"rdpProgram";Layout.fillWidth:true;placeholderText:"None: the desktop";ToolTip.visible:hovered;ToolTip.delay:1000;ToolTip.text:"Started in place of the desktop, where the computer's policy allows a start program"}
                                IconLabel {symbol:"folder";text:"Start in";enabled:rdpProgram.text.trim().length>0}
                                SessionField {id:rdpProgramFolder;objectName:"rdpProgramFolder";Layout.fillWidth:true;enabled:rdpProgram.text.trim().length>0;placeholderText:"The program's own folder"}
                                IconLabel {symbol:"key";text:"Certificate"}
                                UiComboBox {id:rdpServerCheck;objectName:"rdpServerCheck";Layout.fillWidth:true;model:["Ask when it cannot be checked","Do not connect when it cannot be checked"]}
                                IconLabel {symbol:"keyboard";text:"Windows key combinations"}
                                UiComboBox {id:rdpKeys;objectName:"rdpKeys";Layout.fillWidth:true;model:["To the remote computer in full screen","Always to the remote computer","To this computer"]
                                    ToolTip.visible:hovered;ToolTip.delay:1000;ToolTip.text:Qt.platform.os==="windows"?"Where Alt+Tab, the Windows key and the like go":"On Linux, the desktop keeps the key combinations it uses itself"}
                                PlainLabel { Layout.columnSpan:2; Layout.topMargin:6; text:"Local resources"; font.bold:true }
                                UiCheckBox { id:rdpClipboard; text:"Redirect clipboard"; checked:true }
                                Item { width:1; height:1 }
                                // What the remote computer may use of this one; only sound, by default.
                                IconLabel {symbol:"system";text:"Remote sound"}
                                UiComboBox {id:rdpSound;objectName:"rdpSound";Layout.fillWidth:true;model:["Play on this computer","Leave on the remote computer","Off"]}
                                Flow {Layout.columnSpan:2;Layout.fillWidth:true;spacing:8
                                    UiCheckBox {id:rdpMicrophone;objectName:"rdpMicrophone";text:"Microphone"}
                                    UiCheckBox {id:rdpPrinters;objectName:"rdpPrinters";text:"Printers"}
                                    UiCheckBox {id:rdpCards;objectName:"rdpCards";text:"Smart cards"}
                                    UiCheckBox {id:rdpPorts;objectName:"rdpPorts";text:"Serial ports";ToolTip.visible:hovered;ToolTip.delay:1000;ToolTip.text:"This computer's serial ports, and on Windows its parallel ports, as COM ports over there"}
                                    UiCheckBox {id:rdpDrives;objectName:"rdpDrives";text:"Every drive";ToolTip.visible:hovered;ToolTip.delay:1000;ToolTip.text:"The remote computer can read, change and delete files on every drive of this computer while connected"}
                                }
                                IconLabel {symbol:"folder";text:"Shared folder"}
                                RowLayout {Layout.fillWidth:true
                                    SessionField {id:rdpShare;Layout.fillWidth:true;placeholderText:"None: nothing on this computer is shared"}
                                    IconButton {symbol:"folder";text:"Browse…";onClicked:rdpShareDialog.open()}
                                }
                                UiCheckBox {id:rdpFiles;Layout.columnSpan:2;text:"File panel (Windows remote computers): the LinXTerm file helper, or the computer's OpenSSH Server"}
                                PlainLabel {Layout.columnSpan:2;Layout.fillWidth:true;wrapMode:Text.WordWrap;visible:rdpFiles.checked;color:root.muted;font.pixelSize:AppStyle.Typography.px(11)
                                    text:"Each connection shares a fresh copy of LinXTerm's small file helper and opens a private channel for it. Start the helper over there when you want the file panel; it runs as the signed-in user and installs nothing."}
                                PlainLabel {Layout.columnSpan:2;Layout.fillWidth:true;wrapMode:Text.WordWrap;visible:rdpShare.text.trim().length>0;color:root.muted;font.pixelSize:AppStyle.Typography.px(11)
                                    text:(rdpDrives.checked?"While connected, the remote computer can read, change and delete files on every drive of this computer, this folder too":"While connected, the remote computer can read, change and delete files in this folder, and only this folder")+". It appears in the remote This PC as a drive of this computer"+(Qt.platform.os==="windows"?". Here it gets a temporary drive letter while the tab is open.":".")}
                                PlainLabel { Layout.columnSpan:2; Layout.topMargin:6; text:"Display"; font.bold:true }
                                UiCheckBox { id:rdpDynamic; text:"Dynamic resolution: follow the tab's size"; checked:true; Layout.columnSpan:2 }
                                IconLabel {symbol:"view";text:"Size";enabled:!rdpDynamic.checked}
                                UiComboBox {id:rdpSize;objectName:"rdpSize";Layout.fillWidth:true;enabled:!rdpDynamic.checked;model:root.rdpSizes.map(s=>s.length?s[0]+" × "+s[1]:"The tab's size when connecting")}
                                IconLabel {symbol:"palette";text:"Colours"}
                                UiComboBox {id:rdpDepth;objectName:"rdpDepth";Layout.fillWidth:true;model:root.rdpDepths.map(d=>d+" bits"+(d===32?" (true colour)":""))}
                                UiCheckBox { id:rdpScreens; objectName:"rdpScreens"; Layout.columnSpan:2; text:"Open on every screen of this computer, where it has more than one"; enabled:rdpDynamic.checked || Qt.platform.os === "windows"
                                    ToolTip.visible:hovered; ToolTip.delay:1000; ToolTip.text:"Once connected, the remote desktop goes onto every screen, each one a screen of the remote computer's; the bar at the top of the screen brings it back to its tab" }
                                // How large things are drawn over there, and which keyboard it is told.
                                IconLabel {symbol:"zoom-in";text:"Remote scale"}
                                UiComboBox {id:rdpScale;objectName:"rdpScale";Layout.fillWidth:true;model:root.rdpScales.map(s=>s?s+" %":"As this display")}
                                IconLabel {symbol:"keyboard";text:"Keyboard layout"}
                                UiComboBox {id:rdpKeyboard;objectName:"rdpKeyboard";Layout.fillWidth:true;model:root.rdpLayouts.map(l=>l.name)}
                                // The desktop experience: everything a fast network allows unless turned off.
                                PlainLabel { Layout.columnSpan:2; text:"Show over there"; color:root.muted; font.pixelSize:AppStyle.Typography.px(11) }
                                Flow {Layout.columnSpan:2;Layout.fillWidth:true;spacing:8
                                    UiCheckBox {id:rdpWallpaper;objectName:"rdpWallpaper";text:"Desktop background";checked:true}
                                    UiCheckBox {id:rdpSmoothing;objectName:"rdpSmoothing";text:"Font smoothing";checked:true}
                                    UiCheckBox {id:rdpStyles;objectName:"rdpStyles";text:"Visual styles";checked:true}
                                    UiCheckBox {id:rdpDrag;objectName:"rdpDrag";text:"Window contents while dragging";checked:true}
                                    UiCheckBox {id:rdpAnimations;objectName:"rdpAnimations";text:"Menu and window animations";checked:true}
                                    UiCheckBox {id:rdpComposition;objectName:"rdpComposition";text:"Desktop composition";checked:false;enabled:Qt.platform.os!=="windows";ToolTip.visible:hovered;ToolTip.delay:1000;ToolTip.text:Qt.platform.os==="windows"?"Not with Windows' RDP control, which then makes LinXTerm crash on quitting":"Transparency and window animations drawn by the remote computer"}
                                }
                            }
                            PlainLabel { visible: text.length > 0; text: root.protocolNote(protocol.currentText); color: root.muted; wrapMode: Text.WordWrap; Layout.fillWidth: true; font.pixelSize:AppStyle.Typography.px(11) }
                            Item { Layout.fillHeight: true }
                            RowLayout { Layout.fillWidth: true; Item { Layout.fillWidth: true } PlainLabel { text: ({Browser:"Web page in a tab",SSH:"Secure Shell (SSH) session",RDP:"Remote Desktop (RDP) session",SFTP:"Secure file transfer (SFTP) session",Telnet:"Telnet session",Rlogin:"Remote login (Rlogin) session",Rsh:"Remote shell (Rsh) session",Xdmcp:"X display (XDMCP) session",Serial:"Serial port session",Mosh:"Mobile shell (Mosh) session",WSL:"Windows Subsystem for Linux session",Shell:"Shell session",FTP:"File transfer (FTP) session",VNC:"Virtual desktop (VNC) session",File:"This computer's files","Aws S3":"Amazon S3 storage session",Database:"Database session: queries and the database's objects"})[protocol.currentText]; color: root.muted } ProtocolSymbol { kind: protocol.currentText; Layout.leftMargin: 16 } }
                        }
                        ColumnLayout {
                            spacing:AppStyle.Density.gap
                            UiCheckBox { id:inheritSessionFont; objectName:"inheritSessionFont"; text:root.sessionSources.font_size ? "Use the folder's font size ("+root.sessionSources.font_size[0]+": "+root.sessionSources.font_size[1]+" px)" : "Use global font size ("+root.preferences.font_size+" px)"; enabled:protocol.currentText!=="RDP" }
                            RowLayout { IconLabel { symbol:"font"; text:"Session font size" } UiSpinBox { id: sessionFont; from: 9; to: 28; value: 14; enabled:inheritSessionFont.enabled && !inheritSessionFont.checked } PlainLabel { text: "pixels"; color: root.muted } }
                            // This session's colours; the first choice follows Settings.
                            RowLayout { IconLabel { symbol:"palette"; text:"Terminal colours" } UiComboBox { id: sessionScheme; objectName: "sessionScheme"; Layout.preferredWidth: 200; enabled: protocol.currentText !== "RDP"; model: root.sessionSchemes.map((s, i) => i === 0 && root.sessionSources.color_scheme ? "As in the folder (" + root.sessionSources.color_scheme[0] + ")" : s.name) } }
                            // This session's highlighting: as Settings switches the sets on, or sets of its own.
                            RowLayout { IconLabel { symbol:"find"; text:"Highlighting" } UiComboBox { id: sessionHighlight; objectName: "sessionHighlight"; Layout.preferredWidth: 200; enabled: protocol.currentText !== "RDP" && protocol.currentText !== "VNC"; model: [root.sessionSources.highlight_sets ? "As in the folder (" + root.sessionSources.highlight_sets[0] + ")" : "As in Settings", "These sets"] } }
                            Flow {
                                visible: sessionHighlight.currentIndex === 1 && sessionHighlight.enabled; Layout.fillWidth: true; Layout.leftMargin: 24; spacing: 8
                                Repeater {
                                    model: root.highlightSets
                                    UiCheckBox { required property var modelData; objectName: "sessionHighlightSet-" + modelData.id; text: modelData.name; checked: root.sessionHighlightChosen.indexOf(modelData.id) >= 0; onToggled: root.chooseSessionHighlight(modelData.id, checked) }
                                }
                            }
                            // A saved macro run once this session is connected and signed in.
                            RowLayout { IconLabel { symbol:"macro"; text:"Run a macro after connecting" } UiComboBox { id: sessionStartup; objectName: "sessionStartup"; Layout.preferredWidth: 200; enabled: protocol.currentText !== "RDP" && protocol.currentText !== "VNC" && protocol.currentText !== "FTP" && protocol.currentText !== "SFTP"; model: [root.sessionSources.startup_macro ? "As in the folder (" + root.sessionSources.startup_macro[0] + ")" : "None"].concat(root.workspaceData.macros.map(m => m.name)) } }
                            IconButton { symbol:"palette"; text:"Global font and color settings…"; onClicked:root.configure(1) }
                            Rectangle { Layout.fillWidth: true; Layout.preferredHeight: 64; color: AppStyle.Theme.color("#202020"); border.color: AppStyle.Theme.color("#444444"); PlainLabel { anchors.fill: parent; anchors.margins: 15; text: "user@host:~$  echo LinXTerm"; font.family: terminalText.font.family; font.pixelSize: inheritSessionFont.checked ? root.preferences.font_size : sessionFont.value; color: AppStyle.Theme.color("#b1d79d") } }
                            PlainLabel { text: protocol.currentText !== "RDP" ? "Choose a session font size to keep it fixed when the global size changes." : "Use this session's RDP options to change the remote display."; color: root.muted; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                            Item { Layout.fillHeight: true }
                        }
                        ColumnLayout {
                            spacing: 9
                            UiCheckBox {id:autoReconnect;visible:!root.directForm;text:"Automatically reconnect after a connection drops";checked:true}
                            RowLayout {visible:!root.directForm;PlainLabel {text:"Retry delay"} UiSpinBox {id:retryDelay;from:2;to:300;value:5;enabled:autoReconnect.checked} PlainLabel {text:"seconds; attempts"} UiSpinBox {id:retryLimit;from:0;to:100;value:0;enabled:autoReconnect.checked}}
                            PlainLabel {visible:!root.directForm;text:"0 attempts means until stopped. Retries back off to at least a minute, never start before a successful connection, and stop on rejected credentials. Disconnect, clean SSH exit and Stop cancel attempts.";Layout.fillWidth:true;wrapMode:Text.WordWrap;color:root.muted;font.pixelSize:AppStyle.Typography.px(11)}
                            GridLayout {
                                visible:root.sshSignIn;columns:3;columnSpacing:12
                                IconLabel { symbol:"clock"; text:"Connection timeout" }
                                UiSpinBox { id: connectTimeout; from: 0; to: 600; value: 0; enabled: root.sshSignIn }
                                PlainLabel { text: "seconds"; color: root.muted }
                                UiCheckBox { id:keepaliveOn; objectName:"sessionKeepaliveOn"; text:"Keep the connection alive every"; checked:true; enabled:root.sshSignIn; ToolTip.visible:hovered; ToolTip.text:"Firewalls and VPNs forget connections that are quiet for long. A lost connection is noticed after about four of these intervals." }
                                UiSpinBox { id: keepalive; from: 1; to: 3600; value: 15; enabled: root.sshSignIn && keepaliveOn.checked }
                                PlainLabel { text: "seconds"; color: root.muted }
                            }
                            RowLayout { visible:root.sshSignIn; Layout.fillWidth:true
                                IconLabel { symbol:"user"; text:"Saved identity"; font.pixelSize:AppStyle.Typography.px(11) }
                                UiComboBox { id:sessionIdentity; objectName:"sessionIdentity"; Layout.fillWidth:true; model:["None"].concat(root.identities.map(i=>i.name)); ToolTip.visible:hovered; ToolTip.text:"The login and key follow this identity, also when it changes later."
                                    onActivated:{ if(currentIndex>0){ const i=root.identities[currentIndex-1]; username.text=i.username; specifyUsername.checked=i.username.length>0; identityFile.text=i.identity_file || ""; usePrivateKey.checked=identityFile.text.length>0 } } }
                                IconButton { symbol:"edit"; text:"Manage…"; onClicked:identitiesDialog.open() }
                            }
                            RowLayout { visible:root.networkForm; Layout.fillWidth:true
                                IconLabel { symbol:"network"; text:"Proxy"; font.pixelSize:AppStyle.Typography.px(11) }
                                UiComboBox { id:proxyKind; objectName:"proxyKind"; Layout.preferredWidth:110; model:["None","SOCKS5","SOCKS4","HTTP"] }
                                SessionField { id:proxyHost; objectName:"proxyHost"; enabled:proxyKind.currentIndex>0; Layout.fillWidth:true; placeholderText:"Proxy host" }
                                SessionField { id:proxyPort; objectName:"proxyPort"; enabled:proxyKind.currentIndex>0; Layout.preferredWidth:64; placeholderText:"Port" }
                                SessionField { id:proxyUser; objectName:"proxyUser"; enabled:proxyKind.currentIndex>0 && proxyKind.currentIndex!==2; Layout.preferredWidth:110; placeholderText:"User (optional)" }
                            }
                            // LinXTerm's own browser reaches a session's proxy through its router.
                            PlainLabel { objectName:"browserProxyNote"; visible:protocol.currentText === "Browser" && root.browserOwn && proxyKind.currentIndex>0; Layout.fillWidth:true; wrapMode:Text.WordWrap; font.pixelSize:AppStyle.Typography.px(11)
                                text:manager.from_store?"The browser is told to use this proxy. Without a user name: pages have no one to ask for a password.":"In LinXTerm's own browser the proxy carries this session's site and the names below it; other sites follow Settings › Misc › Built-in browser. Without a user name: pages have no one to ask for a password. The first proxy takes effect once LinXTerm starts again." }
                            // A saved VPN the session goes through, started from the VPN window when the session opens.
                            RowLayout { visible:root.networkForm; Layout.fillWidth:true
                                IconLabel { symbol:"vpn"; text:"Through VPN"; font.pixelSize:AppStyle.Typography.px(11) }
                                UiComboBox { id:sessionVpn; objectName:"sessionVpn"; Layout.fillWidth:true; model:["None"].concat(root.vpnChoices.map(v=>v.name)); ToolTip.visible:hovered; ToolTip.text:"The session goes through this VPN, which is connected first if it is not. Not with a proxy or a jump host." }
                                IconButton { symbol:"edit"; text:"VPNs…"; onClicked:vpnDialog.open() }
                            }
                            RowLayout { visible:root.sshSignIn; Layout.fillWidth:true
                                IconLabel { symbol:"tunnel"; text:"SSH gateway (jump host)"; font.pixelSize:AppStyle.Typography.px(11) }
                                SessionField { id:jumpHost; Layout.fillWidth:true; placeholderText:"user@gateway.example:22" }
                            }
                            // RDP through a saved SSH session, or a Remote Desktop Gateway.
                            RowLayout { visible:protocol.currentText === "RDP"; Layout.fillWidth:true
                                IconLabel { symbol:"tunnel"; text:"SSH gateway"; font.pixelSize:AppStyle.Typography.px(11) }
                                UiComboBox { id:rdpSshGateway; objectName:"rdpSshGateway"; Layout.fillWidth:true; model:["None"].concat(root.sshGatewayChoices.map(s=>s.name+(s.host?" ("+s.host+")":"")))
                                    ToolTip.visible:hovered; ToolTip.text:"A saved SSH session the connection goes through: LinXTerm signs in to it, asking any question in Tunnels, and carries the remote desktop over it" }
                            }
                            RowLayout { visible:protocol.currentText === "RDP"; Layout.fillWidth:true
                                IconLabel { symbol:"globe"; text:"Remote Desktop Gateway"; font.pixelSize:AppStyle.Typography.px(11) }
                                SessionField { id:rdpGateway; objectName:"rdpGateway"; Layout.fillWidth:true; placeholderText:"None, or gateway.example.com[:443]"
                                    ToolTip.visible:hovered; ToolTip.text:"Signed in to with this session's account" }
                            }
                            PlainLabel { visible:!root.networkSettings; text:"Nothing on this page applies to "+protocol.currentText+" sessions."; color: root.muted; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                            PlainLabel { visible:!root.directForm; text: protocol.currentText === "SSH" ? "Zero keeps your SSH timing defaults. Jump-host sign-in is handled by OpenSSH. Leave the gateway blank for a direct connection." : "RDP reaches the computer one way: directly, or through a proxy, an SSH gateway, a Remote Desktop Gateway or a VPN."+(Qt.platform.os==="windows"?" Through a proxy or an SSH gateway, Windows' RDP control checks the certificate under 127.0.0.1, so it asks about the name.":""); color: root.muted; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                            Item { Layout.fillHeight: true }
                        }
                        ColumnLayout {
                            spacing:AppStyle.Density.gap
                            GridLayout {
                                columns: 2; Layout.fillWidth: true; columnSpacing: 14; rowSpacing: 14
                                IconLabel { symbol:"rename"; text:"Session name" }
                                SessionField { id: sessionName; Layout.fillWidth: true; placeholderText: "Use the remote host name when blank" }
                                IconLabel { symbol:"folder"; text:"Folder" }
                                SessionField { id: sessionFolder; Layout.fillWidth: true; placeholderText: "Optional, for example Work or Work / Lab" }
                            }
                            PlainLabel { text: "Folders group your bookmarks in the sessions pane. These settings contain connection details, not passwords."; color: root.muted; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                            Item { Layout.fillHeight: true }
                        }
                        // What this session's record keeps.
                        ColumnLayout {
                            spacing: 8
                            PlainLabel { text: "Audit: keep a record of what this session does, for the days chosen."; font.bold: true }
                            UiCheckBox { id: auditConnections; objectName: "auditConnections"; text: "Connections: when a tab opened, reconnected, ended and closed, where to and for how long" }
                            UiCheckBox { id: auditTranscript; objectName: "auditTranscript"; text: "The terminal's transcript: what it showed. Passwords typed at prompts are not shown, so they are not kept" }
                            UiCheckBox { id: auditFiles; objectName: "auditFiles"; text: "File transfers: each upload, download, move and deletion in the file panel, and how it ended" }
                            UiCheckBox { id: auditAgents; objectName: "auditAgents"; text: "Agents' actions: each operation an AI agent asked of this session's tab, done or refused" }
                            RowLayout { PlainLabel { text: "Keep the record for" } UiSpinBox { id: auditDays; objectName: "auditDays"; from: 1; to: 3650; value: 30; editable: true } PlainLabel { text: "days" } }
                            PlainLabel { text: "The record is kept in this workspace's data folder, a file a day, each line linked to the one before so that a change afterwards shows. Older days are removed."; wrapMode: Text.WordWrap; Layout.fillWidth: true; color: root.muted; font.pixelSize:AppStyle.Typography.px(11) }
                            IconButton { symbol: "find"; text: "View the record…"; enabled: root.editingId.length > 0; onClicked: auditDialog.show(root.editingId) }
                            Item { Layout.fillHeight: true }
                        }
                    }
                    }
                }
            }
            PlainLabel { visible: root.formError.length > 0; text: root.formError; color: AppStyle.Theme.color("#e0b26d"); wrapMode: Text.WordWrap; Layout.fillWidth: true; font.pixelSize:AppStyle.Typography.px(11) }
            RowLayout {
                Layout.alignment: Qt.AlignHCenter; spacing: 28
                IconButton { id: saveButton; symbol:"accept"; text:"OK"; implicitWidth: 90; implicitHeight:AppStyle.Density.height; onClicked: root.saveConnection(false) }
                IconButton { id: sessionCancel; symbol:"cancel"; text:"Cancel"; implicitWidth: 90; implicitHeight:AppStyle.Density.height; onClicked: sessionDialog.close() }
                IconButton { visible: !root.editingId; symbol:"connect"; text:"Connect"; implicitWidth: 90; implicitHeight:AppStyle.Density.height; onClicked: root.saveConnection(true) }
            }
        }
    }
    UiDialog { id: removeDialog; anchors.centerIn: parent; modal: true; title: "Remove saved session?"; standardButtons: Dialog.Yes | Dialog.No; PlainLabel { text: "Only the saved connection settings will be removed." } onAccepted: { manager.remove_session(root.selectedId); root.selectedId = "" } }
    UiDialog { id: closeTerminalDialog; anchors.centerIn: parent; modal: true; title: root.closeQuestionTitle; standardButtons: Dialog.Yes | Dialog.No
        onAboutToShow: closeDontAsk.checked=false
        ColumnLayout { spacing:AppStyle.Density.gap
            PlainLabel { id: closeTerminalText; text: root.closeQuestionText }
            // The question can be turned off here; Configuration turns it back on.
            UiCheckBox { id: closeDontAsk; objectName:"CloseDontAsk"; text: "Don't ask again" }
        }
        onAccepted: {
            if(closeDontAsk.checked) root.action("preferences",Object.assign({},root.preferences,{confirm_tab_close:false}))
            if(root.closeTargets.length) root.closeTabs(root.closeTargets); else root.closeTab(root.closeTarget)
            root.closeTargets=[]
        }
        onRejected: root.closeTargets=[]
    }
    UiDialog {
        id: pasteDialog; property string target: ""; anchors.centerIn: parent; modal: true; width: 520; title: "Paste into terminal?"; standardButtons: Dialog.Ok | Dialog.Cancel
        ColumnLayout { width: parent.width; PlainLabel { text: (workspace.multiExecReaches(pasteDialog.target) ? "MultiExec is on: this goes to "+workspace.multiExecTargets.length+" terminals. " : "") + "Pasted lines can run commands. Review the text before continuing."; wrapMode: Text.WordWrap; Layout.fillWidth: true } ScrollView { Layout.fillWidth: true; Layout.preferredHeight: 160; TextArea { text: pasteBuffer.text; readOnly: true; wrapMode: TextEdit.Wrap; font.family: terminalText.font.family; textFormat: TextEdit.PlainText } } }
        // The terminal it was asked for: another can be in front by now, as when that one's program ended.
        onAccepted: {
            if (workspace.allTabs.some(t => t.id === target)) workspace.sendInput(target, pasteBuffer.text, true)
            else manager.notice = "Nothing was pasted: that terminal has closed."
            pasteBuffer.clear(); terminalText.forceActiveFocus()
        }
        onRejected: pasteBuffer.clear()
    }
    UiFileDialog { id:configurationExportDialog; title:"Export LinXTerm configuration"; fileMode:NativeDialogs.FileDialog.SaveFile; defaultSuffix:"json"; nameFilters:["LinXTerm configuration (*.json)"]; onAccepted:root.action("export_configuration",{path:manager.local_file_path(selectedFile.toString())}) }
    UiFileDialog { id:configurationImportDialog; title:"Import LinXTerm configuration for review"; fileMode:NativeDialogs.FileDialog.OpenFile; nameFilters:["LinXTerm configuration (*.json)"]; onAccepted: {
        const result=root.action("read_configuration",{path:manager.local_file_path(selectedFile.toString())})
        if(result.ok) {
            root.configure(0)
            configurationDialog.edit(result.value,0,"Reviewing imported preferences. OK applies them to LinXTerm.")
        } else if(configurationDialog.visible) configurationDialog.error=result.error
    } }
    ThemeBuilder {
        id:themeBuilder
        act:function(name,payload){return root.action(name,payload)}
        localPath:function(url){return manager.local_file_path(url)}
        useTheme:function(id){root.action("preferences",Object.assign({},root.preferences,{theme:id}))}
        themeInUse:function(){return root.preferences.theme || ""}
        // The theme in use was edited: drawn afresh without asking whether to keep it, under its new
        // id when it was renamed.
        redrawTheme:function(id){
            root.appliedTheme=id
            if((root.preferences.theme || "")!==id)root.action("preferences",Object.assign({},root.preferences,{theme:id}))
            const r=root.action("theme_resolve",{id:id})
            AppStyle.Theme.custom=r.ok?r.value.theme:null
            root.action("theme_terminal",{terminal:AppStyle.Theme.custom?AppStyle.Theme.custom.terminal || null:null})
        }
    }
    ConfigurationDialog { id:configurationDialog
        act:function(name,payload){return root.action(name,payload)}
        proxyStatus:function(){return JSON.parse(manager.browser_action("proxy_status","{}"))}
        copyText:function(text){root.copyText(text)}
        onThemeBuilderRequested:function(fromId,edit){configurationDialog.close();themeBuilder.start(fromId,edit)}
        rdpScales:root.rdpScales; rdpLayouts:root.rdpLayouts
        schemes:root.action("color_schemes",{}).value
        previousPreferences:root.workspaceData.previous_preferences || null
        localPath:function(url){return manager.local_file_path(url)}
        onExportRequested:configurationExportDialog.open()
        onImportRequested:configurationImportDialog.open()
        onPasswordsRequested:passwordsDialog.open()
        onIdentitiesRequested:identitiesDialog.open()
        onSaveRequested:function(settings) { const result=root.action("apply_configuration",settings); if (result.ok) close(); else error=result.error }
        onLockRequested:root.lockLinXTerm()
        onApplyRequested:function(settings) { const result=root.action("preferences",settings); if (result.ok) { preferences=root.preferences; themeFailed=false; themeMessage="Applied. OK keeps the rest of the changes here." } else error=result.error }
    }
    WorkspacesDialog {id:workspacesDialog;act:function(name,payload){return root.action(name,payload)};onChanged:root.refreshWorkspaces();onOpenRequested:function(id){root.openWorkspace(id)}}
    AuditDialog {id:auditDialog;act:function(name,payload){return root.action(name,payload)}}
    LayoutsDialog {id:layoutsDialog;workspace:root.workspace;anchors.centerIn:parent;width:Math.min(640,root.width-40);height:Math.min(520,root.height-40)}
    ShareTabDialog {id:shareTabDialog;manager:root.sessionManager;anchors.centerIn:parent;width:Math.min(720,root.width-40);height:Math.min(560,root.height-40);onCopyRequested:function(text){root.copyText(text)}}
    UpdatesDialog {id:updatesDialog;manager:root.sessionManager;anchors.centerIn:parent;width:Math.min(640,root.width-40);onConfigureRequested:root.configure(6)}
    TraceDialog {id:traceDialog;manager:root.sessionManager;anchors.centerIn:parent;width:Math.min(720,root.width-40);onRecordingChanged:recording=>workspace.setTracing(recording)}
    PackagesDialog {id:packagesDialog;manager:root.sessionManager;anchors.centerIn:parent;width:Math.min(820,root.width-40);onTabOpened:function(id){root.activateTab(id)}}
    JoinTabDialog {id:joinTabDialog;manager:root.sessionManager;anchors.centerIn:parent;width:Math.min(640,root.width-40);onJoined:function(id){root.activateTab(id)}}
    // A guest asking to join a shared tab is said in the status bar, and its tab's sharing window
    // opens, whatever the person is doing.
    Timer { id:shareWatch; interval:1000; repeat:true; running:root.isPrimary
        property var told:({})
        property string guest:""
        property bool updateTold:false
        onTriggered:{
            if(!updateTold && (root.preferences.updates || {}).check_at_start){const u=root.action("update_status",{});if(u.ok && u.value.job.phase==="checked"){updateTold=true;if(u.value.job.offer.newer)manager.notice="LinXTerm "+u.value.job.offer.version+" is available: Help, Check for updates."}}
            const r=root.action("share_list",{});if(!r.ok)return
            if(JSON.stringify(r.value)!==JSON.stringify(root.sharedTabs))root.sharedTabs=r.value
            for(const t of r.value){
                if(t.waiting>0 && !told[t.id]){manager.notice=t.name+": a guest asks to join this shared tab.";if(!shareTabDialog.visible)shareTabDialog.openFor(t.id,t.name)}
                told[t.id]=t.waiting>0
            }
        }
    }
    VpnDialog {id:vpnDialog;manager:root.sessionManager;onClosed:if(sessionDialog.visible)root.refreshVpnChoices();anchors.centerIn:parent;width:Math.min(880,root.width-40);height:Math.min(680,root.height-40);onCopyRequested:function(text){root.copyText(text)}}
    TunnelManager {id:tunnelManager;manager:root.sessionManager;anchors.centerIn:parent;width:Math.min(760,root.width-40);height:Math.min(620,root.height-40);tabTunnels:(root.terminals.find(t=>t.id===root.activeTab) || {}).protocol==="ssh";onTabTunnelsRequested:{tunnelManager.close();tunnelDialog.open()}}
    TunnelDialog {id:tunnelDialog;manager:root.manager;anchors.centerIn:parent;width:Math.min(720,root.width-40);height:Math.min(600,root.height-40);target:root.activeTab;sshSelected:(root.terminals.find(t=>t.id===root.activeTab) || {}).protocol==="ssh";onConnectRequested:{root.showPane("files");sftpPanel.connectFiles()}}
    MacroEditor { id:macroEditor
        onSaveRequested:function(item) { const result=root.action("macro_save",item); if (result.ok) { root.showPane("macros"); close() } else error=result.error }
    }
    UiDialog { id:deleteMacroDialog; anchors.centerIn:parent; modal:true; title:"Delete saved macro?"; standardButtons:Dialog.Yes | Dialog.No
        PlainLabel { text:"The saved macro and its hotkey will be removed." }
        onAccepted: { root.action("macro_delete",{id:root.selectedMacro}); root.selectedMacro="" }
    }
    UiDialog { id:reconnectDialog; anchors.centerIn:parent; modal:true; title:"Reconnect this terminal?"; standardButtons:Dialog.Yes | Dialog.No
        PlainLabel { text:"The current terminal will end and a new connection will open." }
        onAccepted:root.activateResult(root.action("reconnect_tab",{id:root.activeTab}))
    }
    UiDialog { id:textPrompt; anchors.centerIn:parent; width:390; modal:true; standardButtons:Dialog.Ok | Dialog.Cancel
        property string actionName:""; property string target:""
        UiTextField { id:promptValue; width:parent.width; selectByMouse:true; maximumLength:120; onAccepted:textPrompt.accept() }
        onAccepted: { const result=root.action(actionName,{id:target,name:promptValue.text,username:promptValue.text}); if (actionName === "connect_as") root.activateResult(result) }
    }
    UiFileDialog { id:sessionExportDialog; property string sessionId:""; property var ids:[]; property string folder:""; title:sessionId.length ? "Save session settings" : folder.length ? "Export the folder "+folder : ids.length ? "Export "+ids.length+" sessions" : "Export all LinXTerm sessions"; fileMode:NativeDialogs.FileDialog.SaveFile; defaultSuffix:"json"; nameFilters:["LinXTerm sessions (*.json)"]; onAccepted:{root.action("export_sessions",Object.assign({id:sessionId,path:manager.local_file_path(selectedFile.toString())},ids.length?{ids:ids}:{},folder.length?{folder:folder}:{}));ids=[];folder=""} }
    UiFileDialog { id:macroExportDialog; title:"Export macros"; fileMode:NativeDialogs.FileDialog.SaveFile; defaultSuffix:"json"; nameFilters:["LinXTerm macros (*.json)"]; onAccepted:{ const r=root.action("macro_export",{path:manager.local_file_path(selectedFile.toString())}); if(!r.ok) manager.notice=r.error } }
    UiFileDialog { id:macroImportDialog; title:"Import macros"; fileMode:NativeDialogs.FileDialog.OpenFile; nameFilters:["LinXTerm macros (*.json)","All files (*)"]; onAccepted:{ const r=root.action("macro_import",{path:manager.local_file_path(selectedFile.toString())}); if(r.ok) root.showPane("macros"); else manager.notice=r.error } }
    // MobaXterm's exported passwords, and saved sessions that are the same connection.
    UiFileDialog { id:passwordFileDialog; title:"MobaXterm's exported passwords"; fileMode:NativeDialogs.FileDialog.OpenFile; nameFilters:["Text files (*.txt)","All files (*)"]; onAccepted:passwordImport.openFor(manager.local_file_path(selectedFile.toString())) }
    PasswordImport { id:passwordImport; controller:root }
    DuplicateSessions { id:duplicateSessions; controller:root }
    // Saving a session the same as one already saved asks first.
    property bool pendingConnectNow:false
    property string duplicateId:""
    property string duplicateName:""
    UiDialog {
        id:duplicateQuestion;objectName:"DuplicateQuestion";anchors.centerIn:parent;modal:true;title:"Already saved";standardButtons:Dialog.NoButton
        width:Math.min(520,parent.width-40)
        contentItem:ColumnLayout {
            spacing:10
            UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText
                text:"The saved session \u201c"+root.duplicateName+"\u201d already connects to the same address as the same user. Save this one as well?"}
            RowLayout {
                Layout.fillWidth:true
                Item {Layout.fillWidth:true}
                UiButton {objectName:"DuplicateShowSaved";text:"Show the saved one";onClicked:{duplicateQuestion.close();sessionDialog.close();root.selectedId=root.duplicateId}}
                UiButton {objectName:"DuplicateSaveAnyway";text:"Save anyway";onClicked:{duplicateQuestion.close();root.saveConnection(root.pendingConnectNow,true)}}
                UiButton {text:"Cancel";onClicked:duplicateQuestion.close()}
            }
        }
    }
    UiFileDialog { id:foreignImportDialog; title:"Import sessions from another client"; fileMode:NativeDialogs.FileDialog.OpenFile; nameFilters:["All files (*)","MobaXterm sessions (*.mxtsessions)","PuTTY registry export (*.reg)","WinSCP settings (WinSCP.ini *.ini)","FileZilla sites (sitemanager.xml *.xml)"]; onAccepted:importSessionsDialog.openFor(manager.local_file_path(selectedFile.toString())) }
    ImportSessionsDialog {id:importSessionsDialog;workspaceRoot:root;anchors.centerIn:parent;width:Math.min(680,root.width-40);height:Math.min(560,root.height-40)}
    UiFileDialog { id:sessionImportDialog; property string folder:""; title:folder.length ? "Import LinXTerm sessions into "+folder : "Import LinXTerm sessions"; fileMode:NativeDialogs.FileDialog.OpenFile; nameFilters:["LinXTerm sessions (*.json)"]; onAccepted:{root.action("import_sessions",{path:manager.local_file_path(selectedFile.toString()),folder:folder});folder=""} }
    // A log can stop by itself, on a full disk for example.
    Timer { interval:2000; repeat:true; running:root.activeLog!==null && !root.activeLog.problem; onTriggered:root.action("log_state",{id:root.activeTab}) }
    UiFolderDialog { id:rdpShareDialog; title:"Choose a folder to share with the remote computer"; onAccepted:rdpShare.text=manager.local_file_path(selectedFolder.toString()) }
    UiFolderDialog { id:logFolderDialog; title:"Choose a folder for this terminal's log"; onAccepted:root.startLog(manager.local_file_path(selectedFolder.toString())) }
    UiFileDialog { id:textExportDialog; title:"Save terminal text and available scrollback"; fileMode:NativeDialogs.FileDialog.SaveFile; defaultSuffix:"txt"; nameFilters:["Text files (*.txt)","All files (*)"]; onAccepted:root.action("export_terminal",{id:root.activeTab,path:manager.local_file_path(selectedFile.toString())}) }
    UiDialog { id:asciiDialog; anchors.centerIn:parent; width:Math.min(root.width-40,740); height:Math.min(root.height-40,650); modal:true; title:"ASCII table"; standardButtons:Dialog.Close
        ScrollView { anchors.fill:parent; contentWidth:availableWidth; clip:true
            GridLayout { width:parent.width; columns:4; columnSpacing:18; rowSpacing:2
                Repeater { model:128
                    delegate:PlainLabel { required property int index; Layout.fillWidth:true; font.family:root.preferences.font_family; text:index.toString().padStart(3," ") + "  0x" + index.toString(16).toUpperCase().padStart(2,"0") + "  " + (index < 32 ? ["NUL","SOH","STX","ETX","EOT","ENQ","ACK","BEL","BS","TAB","LF","VT","FF","CR","SO","SI","DLE","DC1","DC2","DC3","DC4","NAK","SYN","ETB","CAN","EM","SUB","ESC","FS","GS","RS","US"][index] : index === 127 ? "DEL" : index === 32 ? "SPACE" : String.fromCharCode(index)); font.pixelSize:AppStyle.Typography.px(12) }
                }
            }
        }
    }
    UiDialog {
        id: aboutDialog; anchors.centerIn: parent; modal: true; width: 500; title: "About LinXTerm"; standardButtons: Dialog.Close
        ColumnLayout { width: parent.width; spacing: 14; PlainLabel { text: Qt.platform.os==="osx" ? "A familiar workspace for the Mac, Windows and Linux" : "A familiar workspace for Windows and Linux"; font.bold: true; wrapMode: Text.WordWrap; Layout.fillWidth: true } PlainLabel { objectName: "aboutVersion"; text: manager.app_version === "development build" ? "Development build" : "Version " + manager.app_version; textFormat: Text.PlainText; Layout.fillWidth: true } PlainLabel { objectName: "aboutAuthor"; text: "LinXTerm Project · created by Xantor Amnobius
Copyright © 2026 Xantor Amnobius. Free software under the MIT License."; textFormat: Text.PlainText; wrapMode: Text.WordWrap; Layout.fillWidth: true } PlainLabel { text: "Saved sessions with terminals for local shells, SSH, Telnet, Rlogin, Rsh, serial, Mosh and WSL; file panels over SFTP, FTP, S3 and RDP and two-pane file tabs; RDP and VNC desktops, databases and browser pages inside tabs; tunnels, VPN connections, monitoring, macros, MultiExec and split panes. AI agents get only the access granted to them, through LinXTerm's MCP server.\n\nLinXTerm is working towards the full feature set; the roadmap shows what is available and what remains.\n\nTarget systems: Windows 11; Ubuntu and Kubuntu 24.04 / 26.04"+(Qt.platform.os==="osx"?"; Macs with Apple silicon":"")+"."; wrapMode: Text.WordWrap; Layout.fillWidth: true; color: root.muted } IconButton { symbol:"view"; text:"Full feature roadmap"; onClicked: roadmapDialog.open() } }
    }
    UiDialog {
        id: xServerDialog; objectName:"XServerDialog"; anchors.centerIn: parent; width: Math.min(root.width - 80, 560); modal: true; title: "X server"; standardButtons: Dialog.Close
        contentItem: ColumnLayout {
            spacing: 8
            PlainLabel { visible:root.xServerProblem.length>0; text:root.xServerProblem; color:AppStyle.Theme.color("#f08a7a"); wrapMode:Text.WordWrap; Layout.fillWidth:true }
            PlainLabel { Layout.fillWidth:true; wrapMode:Text.WordWrap
                text: root.xServer.running ? root.xServer.running.name+" is running"+(root.xServer.running.server_display!==null && root.xServer.running.server_display!==undefined?" on display :"+root.xServer.running.server_display:"")+". SSH sessions with X11 forwarding send their programs to "+root.xServer.running.display+"."+(root.xServer.running.connections?" "+root.xServer.running.connections+" X11 connections so far.":"")
                     : root.xServer.found.length ? "Found: "+root.xServer.found.map(f=>f.name).join(", ")+". Start it from the X server menu or the toolbar." : (Qt.platform.os==="windows" ? "No X server is installed." : "This desktop has no X display.") }
            PlainLabel { Layout.fillWidth:true; wrapMode:Text.WordWrap; color:AppStyle.Theme.color("#9a9a9a"); font.pixelSize:AppStyle.Typography.px(10)
                text: Qt.platform.os==="windows"
                    ? "LinXTerm bundles no X server. It starts VcXsrv, Xming or Cygwin/X when installed, in their own windows, with a cookie of its own so that nothing else may use them; X410 you start yourself. SSH sessions with X11 forwarding then reach it through a display on this computer's loopback address, which any program on this computer may use while the X server runs."
                    : "On Linux LinXTerm uses the desktop's own display; SSH sessions with X11 forwarding reach it with the system's xauth." }
        }
    }
    UiDialog {
        id: roadmapDialog; anchors.centerIn: parent; width: Math.min(root.width - 80, 740); height: Math.min(root.height - 90, 620); modal: true; title: "Full feature roadmap"; standardButtons: Dialog.Close
        ScrollView { anchors.fill: parent; clip: true; contentWidth: availableWidth; ColumnLayout { width: parent.width; spacing: 8; Repeater { model: root.featureList; delegate: ColumnLayout { required property var modelData; Layout.fillWidth: true; RowLayout { Layout.fillWidth: true; spacing: 8; PlainLabel { text: modelData.name; font.bold: true; Layout.fillWidth: true; wrapMode: Text.WordWrap } PlainLabel { objectName: "RoadmapState"; text: modelData.state; font.pixelSize: AppStyle.Typography.px(11); color: modelData.state === "Planned" ? root.muted : AppStyle.Theme.color(modelData.state === "Available" ? "#8fd18f" : "#e6d7b0") } } PlainLabel { text: modelData.status; color: root.muted; Layout.fillWidth: true; wrapMode: Text.WordWrap } Rectangle { Layout.fillWidth: true; height: 1; color: AppStyle.Theme.color("#404040") } } } } }
    }
    Timer { interval:10; repeat:true; running:root.isPrimary && manager.playing_target.length > 0; onTriggered:manager.macro_tick() }
    Timer { id:layoutSave; interval:400; onTriggered:root.persistLayout() }
    Shortcut { sequence:"Ctrl+Space"; enabled:terminalText.activeFocus; onActivated:savedMacrosMenu.popup() }
    Shortcut { sequence:"Ctrl+Shift+PgUp"; enabled:root.activeTab!==""; onActivated:workspace.shiftTab(root.activeTab,root.windowKey,-1) }
    Shortcut { sequence:"Ctrl+Shift+PgDown"; enabled:root.activeTab!==""; onActivated:workspace.shiftTab(root.activeTab,root.windowKey,1) }
    Shortcut { sequence:"Alt+Shift+Right"; enabled:root.paneCount>1 && terminalArea.visible; onActivated:root.focusAdjacentPane(1) }
    Shortcut { sequence:"Alt+Shift+Left"; enabled:root.paneCount>1 && terminalArea.visible; onActivated:root.focusAdjacentPane(-1) }
    IconAction {id:splitSingle;symbol:"split";text:"Single terminal";checkable:true;checked:root.paneLayout==="single";onTriggered:{root.setPaneLayout("single");checked=Qt.binding(()=>root.paneLayout==="single")}}
    IconAction {id:splitSide;symbol:"split";text:"2 terminals, side by side";checkable:true;checked:root.paneLayout==="side";onTriggered:{root.setPaneLayout("side");checked=Qt.binding(()=>root.paneLayout==="side")}}
    IconAction {id:splitStacked;symbol:"split";text:"2 terminals, stacked";checkable:true;checked:root.paneLayout==="stacked";onTriggered:{root.setPaneLayout("stacked");checked=Qt.binding(()=>root.paneLayout==="stacked")}}
    IconAction {id:splitGrid;symbol:"split";text:"4 terminals";checkable:true;checked:root.paneLayout==="grid";onTriggered:{root.setPaneLayout("grid");checked=Qt.binding(()=>root.paneLayout==="grid")}}
    // The Workspaces toolbar button's menu: each workspace, then managing them.
    IconMenu {
        id:workspacesPopup
        objectName:"workspacesPopup"
        Instantiator { model:root.workspaceList
            delegate:IconMenuItem { required property var modelData; text:root.workspaceLabel(modelData)+(modelData.hotkey?"   "+modelData.hotkey:""); icon.source:root.colourSwatch(modelData.colour); enabled:!modelData.current; onTriggered:root.switchWorkspace(modelData.id) }
            onObjectAdded:function(index,object){workspacesPopup.insertItem(index,object)}
            onObjectRemoved:function(index,object){workspacesPopup.removeItem(object)} }
        MenuSeparator {}
        IconMenu { id:workspacesPopupWindowMenu; title:"Open in a new window"; enabled:root.workspaceList.length>1
            Instantiator { model:root.workspaceList.filter(w=>!w.current)
                delegate:IconMenuItem { required property var modelData; text:root.workspaceLabel(modelData); icon.source:root.colourSwatch(modelData.colour); onTriggered:root.openWorkspace(modelData.id) }
                onObjectAdded:function(index,object){workspacesPopupWindowMenu.insertItem(index,object)}
                onObjectRemoved:function(index,object){workspacesPopupWindowMenu.removeItem(object)} } }
        IconMenuItem { symbol:"add"; text:"New workspace…"; onTriggered:workspacesDialog.show(true) }
        IconMenuItem { symbol:"settings"; text:"Manage workspaces…"; onTriggered:workspacesDialog.show(false) }
    }
    IconMenu {
        id:splitMenu
        IconMenuItem {action:splitSingle}
        IconMenuItem {action:splitSide}
        IconMenuItem {action:splitStacked}
        IconMenuItem {action:splitGrid}
    }
    Timer {interval:150;repeat:true;running:root.terminals.some(t=>t.protocol==="ssh") || passwordsDialog.visible
        onTriggered:{
            const result=root.sshCall("poll")
            if(!result.ok)return
            root.credentialStatus=result.value.credential_notice || ((result.value.connections.find(c=>c.status.notice.length>0) || {}).status || {}).notice || ""
            if(sshSignIn.visible || sftpPanel.authenticationVisible)return
            const pending=result.value.connections.find(c=>root.terminals.some(t=>t.id===c.id) && c.status.challenge && c.id+":"+c.status.challenge.id!==root.sshHandled)
            if(pending){root.sshPromptTarget=pending.id;root.sshPrompt=pending.status.challenge;root.sshAnswered=false;sshResponse.clear();rememberPassword.checked=false;sshSignIn.open();if(root.sshPrompt.kind!=="host_key")sshResponse.forceActiveFocus()}
        }
    }
    UiDialog {id:sshSignIn;modal:true;anchors.centerIn:parent;width:Math.min(620,parent.width-40);height:Math.min(430,parent.height-40);title:root.sshPrompt.kind==="host_key"?"Verify SSH host key":"SSH sign-in";standardButtons:Dialog.NoButton
        // It comes up while a person types in a terminal: Enter must not trust a computer for them.
        enterAccepts:root.sshPrompt.kind!=="host_key"
        onClosed:{sshResponse.clear();root.sshHandled=root.sshPromptTarget+":"+root.sshPrompt.id;if(!root.sshAnswered)root.sshCall("reject",{id:root.sshPromptTarget,request_id:root.sshPrompt.id})}
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            PlainLabel {text:root.sshPrompt.target || "";font.bold:true;Layout.fillWidth:true}
            ScrollView {Layout.fillWidth:true;Layout.fillHeight:true;clip:true;contentWidth:availableWidth
                PlainLabel {text:root.sshPrompt.text || "";wrapMode:Text.Wrap;width:parent.width}
            }
            UiTextField {id:sshResponse;visible:root.sshPrompt.kind!=="host_key";Layout.fillWidth:true;echoMode:TextInput.Password;maximumLength:8192;onAccepted:root.answerSsh(text)}
            PlainLabel {visible:root.sshPrompt.kind==="keyboard_password";text:"Interactive authentication: this response is kept only for the current connection.";wrapMode:Text.WordWrap;Layout.fillWidth:true;color:root.muted}
            UiCheckBox {id:rememberPassword;visible:root.sshPrompt.kind==="password" && root.sshPrompt.policy==="ask";text:"Remember password in the system credential manager"}
            PlainLabel {visible:root.sshPrompt.kind==="password" && root.sshPrompt.policy!=="ask";text:root.sshPrompt.policy==="always"?"Password saving: Always (after successful authentication).":"Password saving: Never (this connection only).";Layout.fillWidth:true;wrapMode:Text.WordWrap;color:root.muted}
            RowLayout {Layout.alignment:Qt.AlignHCenter
                IconButton {symbol:root.sshPrompt.kind==="host_key"?"key":"accept";text:root.sshPrompt.kind==="host_key"?"Trust and save host key":"Continue";onClicked:root.answerSsh(root.sshPrompt.kind==="host_key"?"yes":sshResponse.text)}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:sshSignIn.close()}
            }
        }
    }
    IdentitiesDialog {id:identitiesDialog;host:root;anchors.centerIn:parent;width:Math.min(640,parent.width-40);height:Math.min(460,parent.height-40);onClosed:root.refreshIdentities()}
    PasswordsDialog {id:passwordsDialog;host:root;anchors.centerIn:parent;width:Math.min(860,parent.width-40);height:Math.min(520,parent.height-40)}
    // A key assigned to a macro belongs to the macro, however it arrives, and is not also typed into the terminal.
    function macroOwnsKey(event){
        if(!(event.modifiers&Qt.ControlModifier) || !(event.modifiers&Qt.ShiftModifier) || event.key<Qt.Key_F1 || event.key>Qt.Key_F12)return false
        const name="Ctrl+Shift+F"+(event.key-Qt.Key_F1+1)
        return workspaceData.macros.some(m=>m.hotkey===name)
    }
    Instantiator { model:root.workspaceData.macros
        delegate:Shortcut { required property var modelData; sequence:modelData.hotkey; enabled:modelData.hotkey.length > 0 && terminalText.activeFocus && !manager.recording_target.length && !manager.playing_target.length; onActivated:root.runMacro(modelData.id) }
    }
    onClosing:function(close){if(!root.isPrimary){workspace.closing(root);return}const unsaved=workspace.unsavedEditor();if(unsaved){close.accepted=false;unsaved.raiseUnsaved();return}root.persistLayout();windowPlacement.persist();const hidden=root.exitConfirmed?[]:root.hiddenWorkspaces(),hiddenTabs=hidden.reduce((n,w)=>n+w.tabs,0);if(workspace.allTabs.length+hiddenTabs && !root.exitConfirmed && root.preferences.confirm_exit){close.accepted=false;root.exitHidden=hidden;exitDialog.open()}else workspace.shutdown()}
    // The workspaces hidden in this window close with it.
    property var exitHidden:[]
    function hiddenWorkspaces(){const r=root.action("workspaces_hidden",{});return r.ok?r.value.hidden:[]}
    UiDialog { id: exitDialog; anchors.centerIn: parent; modal: true; title: "Close LinXTerm?"; standardButtons: Dialog.Yes | Dialog.No
        ColumnLayout { spacing:6
            PlainLabel { text: "All open terminal connections will end." }
            PlainLabel { id:exitHiddenLabel; objectName:"exitHiddenText"; visible:root.exitHidden.length>0; text:root.exitHidden.map(w=>w.name+" ("+w.tabs+(w.tabs===1?" tab":" tabs")+")").join(", ")+(root.exitHidden.length===1?" is":" are")+" hidden in this window and will close too." } }
        onAccepted: root.confirmExit() }
}
