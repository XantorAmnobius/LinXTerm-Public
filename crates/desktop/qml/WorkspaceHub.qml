import QtQuick
import QtQuick.Window
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

Item {
    id: hub
    required property var manager
    property var windows: ({})
    property var assignments: ({})
    property var reconnects: ({})
    property var agentState:({})
    property bool shuttingDown: false
    property int nextWindow: 0
    property string draggingId: ""
    property var pendingDrop: null
    readonly property string dragToken: Date.now().toString(36)+Math.random().toString(36)
    readonly property var allTabs: JSON.parse(manager.terminals_json)
    property var primaryWindow: null
    Component { id: windowFactory; WorkspaceWindow {} }
    Component { id: editorFactory; RemoteEditor {} }
    // MultiExec spans all windows. A new tab is never added by itself: it must be ticked.
    property bool multiExecOn: false
    property var multiExecTargets: []
    readonly property var multiExecEligible: allTabs.filter(t=>t.protocol.indexOf("rdp")!==0 && t.protocol!=="vnc" && t.protocol!=="ftp" && t.protocol!=="file" && t.protocol!=="s3" && t.protocol!=="browser")
    onAllTabsChanged: {
        for(const id of Object.keys(databaseTabs))if(!allTabs.some(t=>t.id===id))delete databaseTabs[id]
        if(!multiExecOn)return
        const alive=multiExecTargets.filter(id=>allTabs.some(t=>t.id===id))
        if(alive.length!==multiExecTargets.length)multiExecTargets=alive
    }
    // ---- The browser. Its engine loads only when a browser tab first needs it.
    property var browserEngine:null
    property int browserExtensionTick:0
    property string browserEngineError:""
    property string browserEngineWarning:""
    property var browserDownloads:[]
    property var browserTargets:[]
    property var browserPrompt:null
    property var browserPromptWindow:null
    property var browserJobs:({})
    property var browserInterrupted:({})
    property string browserLast:""
    function browserCall(command,payload){return JSON.parse(manager.browser_action(command,JSON.stringify(payload||{})))}
    function activate(id){const w=windows[assignments[id]||"main"];if(w)w.activateTab(id)}
    function browserProfiles(){
        if(browserEngine||browserEngineError.length)return browserEngine
        const component=Qt.createComponent("qrc:/linxterm/BrowserProfiles.qml")
        if(component.status!==Component.Ready){browserEngineError=component.errorString().trim();console.warn("The browser engine is not available: "+browserEngineError);return null}
        const info=browserCall("info",{})
        browserEngineWarning=info.value.engine_warning||""
        const kept=browserCall("extensions",{})
        const made=component.createObject(hub,{storagePath:info.value.profile,extensionsOn:kept.ok?kept.value.on:[],remember:function(id,on){browserCall("extension_set",{id:id,on:on})}})
        if(!made){browserEngineError=component.errorString().trim();return null}
        made.downloadRequested.connect(browserDownload)
        // Agents are told which extensions run in the pages they read.
        made.extensionsChanged.connect(function(){browserExtensionTick++;browserCall("extensions_state",{names:made.extensions().filter(e=>e.on).map(e=>e.name)});blockerSoon.restart()})
        browserEngine=made
        return made
    }
    // The engine must have its answer before this returns, so a download starts here, into a
    // private folder, and stops almost at once until someone says where it goes.
    function browserDownload(download){
        const host=(String(download.url).match(/^[a-z]+:\/\/([^/?#]*)/i)||[,""])[1]
        const started=browserCall("begin",{name:download.downloadFileName,source:host})
        if(!started.ok){download.cancel();console.warn("Download refused: "+started.error);return}
        download.downloadDirectory=started.value.directory
        download.downloadFileName=started.value.name
        download.accept()
        Qt.callLater(function(){if(!download.isFinished)download.pause()})
        const jobs=browserJobs;jobs[started.value.download]=download;browserJobs=jobs
        browserTick()
    }
    function browserChoose(id,place){
        const answer=browserCall("choose",{download:id,place:place})
        if(answer.ok){const job=browserJobs[id];if(job && !job.isFinished)job.resume();browserTick()}
        return answer
    }
    // The system fetches it itself, so this computer's download stops here.
    function browserFetchThere(id,target,folder,name){
        const job=browserJobs[id]
        if(!job)return {ok:false,error:"That download has gone."}
        const answer=browserCall("remote_fetch",{id:target.tab,url:job.url.toString(),folder:folder,name:name})
        if(answer.ok)browserDiscard(id)
        return answer
    }
    function browserDiscard(id){
        const job=browserJobs[id];if(job && !job.isFinished && job.state!==4)job.cancel()
        const answer=browserCall("discard",{download:id});browserTick();return answer
    }
    function browserTick(){
        const jobs=browserJobs
        Object.keys(jobs).forEach(id=>{
            const job=jobs[id],number=parseInt(id)
            browserCall("progress",{download:number,received:Math.max(0,job.receivedBytes),total:Math.max(0,job.totalBytes)})
            // An interrupted download the site could still resume never counts as finished, so
            // the engine's own retries get a moment, and then it is given up on.
            const interrupted=job.state===4
            if(!interrupted)delete browserInterrupted[id]
            else if(!browserInterrupted[id])browserInterrupted[id]=Date.now()
            // Qt 6.10 ends the whole program if its interruption reason is read in this state.
            const givenUp=interrupted && Date.now()-browserInterrupted[id]>6000
            if(job.isFinished || givenUp){
                const complete=job.state===2
                browserCall("fetched",{download:number,ok:complete,message:complete?"":"The download was interrupted."})
                delete jobs[id];delete browserInterrupted[id]
            }
        })
        const text=manager.browser_action("status","{}")
        const status=JSON.parse(text)
        if(!status.ok)return
        // Qt 6.4 can ignore a pause this early, so it is repeated until it has taken.
        status.value.downloads.forEach(d=>{const job=jobs[d.id];if(d.stage==="choosing" && job && !job.isFinished && !job.isPaused)job.pause()})
        if(text===browserLast)return
        browserLast=text
        browserDownloads=status.value.downloads
        browserTargets=status.value.targets
        const choosing=status.value.downloads.find(d=>d.stage==="choosing")||null
        if(!!choosing!==!!browserPrompt || (choosing&&browserPrompt&&(choosing.id!==browserPrompt.id||choosing.received!==browserPrompt.received||choosing.total!==browserPrompt.total))){
            if(choosing && !browserPrompt){
                const open=Object.keys(windows).map(k=>windows[k]).find(w=>w.browserTab && w.active)||Object.keys(windows).map(k=>windows[k]).find(w=>w.browserTab)
                browserPromptWindow=open||primaryWindow
            }
            browserPrompt=choosing
        }
    }
    Timer {interval:250;repeat:true;running:hub.browserDownloads.length>0 && !hub.shuttingDown;onTriggered:hub.browserTick()}
    // Extension updates on the schedule a person chose (never, unless chosen): a minute after the
    // start, then hourly, the store is asked when it is due, without loading the browser engine.
    // What it names waits for a person, shown in the status bar; nothing is fetched or changed.
    property var extensionSchedule:({days:0,last_checked:0,waiting:{}})
    readonly property int extensionUpdatesWaiting:Object.keys(extensionSchedule.waiting || {}).length
    property int extensionScheduleJob:0
    // Extensions' blocking rules, which the engine does not apply: LinXTerm applies those of the
    // extensions switched on, through the browser hook, and counts what they block.
    property var blockerStatus:({rules:0,loaded:[],stats:{blocked:0,redirected:0,checked:0,by_site:{},recent:[]},unblocked:[]})
    property int blockerJob:0
    property bool blockerAgain:false
    function blockerRules(){
        if(!browserEngine || !browserEngine.keptModern)return
        if(blockerJob){blockerAgain=true;return}
        const list=browserEngine.extensions().filter(e=>e.on && (e.problem||"").length===0).map(e=>({id:e.id,name:e.name,path:e.path}))
        const r=browserCall("blocker_rules",{extensions:list})
        if(r.ok){blockerJob=r.value.job;blockerWait.start()}
    }
    function blockerSite(url,blocking){const r=browserCall("blocker_site",{url:url,blocking:blocking});if(r.ok)blockerStatus=r.value;return r}
    Timer {id:blockerSoon;interval:400;onTriggered:hub.blockerRules()}
    Timer {
        id:blockerWait;interval:150;repeat:true
        onTriggered:{
            const r=hub.browserCall("extension_job",{job:hub.blockerJob})
            if(r.ok && !r.value.done)return
            stop();hub.blockerJob=0
            if(r.ok && r.value.result)hub.blockerStatus=r.value.result
            if(hub.blockerAgain){hub.blockerAgain=false;hub.blockerRules()}
        }
    }
    Timer {interval:1500;repeat:true;running:!!hub.browserEngine && !hub.shuttingDown && hub.blockerStatus.rules>0
        onTriggered:{const r=hub.browserCall("blocker_status",{});if(r.ok && JSON.stringify(r.value.stats)!==JSON.stringify(hub.blockerStatus.stats))hub.blockerStatus=r.value}
    }
    // The VPNs connected or connecting, for the status bar.
    property var vpnSummary:[]
    Timer {interval:1000;repeat:true;running:!!hub.primaryWindow && !hub.shuttingDown
        onTriggered:{const r=JSON.parse(hub.manager.action("vpn_summary","{}"));if(r.ok && JSON.stringify(r.value.vpns)!==JSON.stringify(hub.vpnSummary))hub.vpnSummary=r.value.vpns}
    }
    function extensionScheduleTick(){
        if(extensionScheduleJob || shuttingDown)return false
        const r=browserCall("extension_schedule",{chrome:browserEngine?browserEngine.chromeVersion():""})
        if(!r.ok)return false
        if(!r.value.due){extensionSchedule=r.value.schedule;return false}
        extensionScheduleJob=r.value.job;extensionScheduleWait.start();return true
    }
    Timer {
        id:extensionScheduleWait;interval:500;repeat:true
        onTriggered:{
            const r=hub.browserCall("extension_job",{job:hub.extensionScheduleJob})
            if(r.ok && !r.value.done)return
            stop();hub.extensionScheduleJob=0
            if(r.ok && r.value.result && r.value.result.schedule)hub.extensionSchedule=r.value.result.schedule
        }
    }
    Timer {interval:60000;running:!!hub.primaryWindow;onTriggered:hub.extensionScheduleTick()}
    Timer {interval:3600000;repeat:true;running:!!hub.primaryWindow && !hub.shuttingDown;onTriggered:hub.extensionScheduleTick()}
    Component.onCompleted:{const r=browserCall("extensions",{});if(r.ok && r.value.schedule)extensionSchedule=r.value.schedule}
    function browserCommand(command){
        const owner=windows[assignments[command.tab_id] || "main"]
        const tab=owner?owner.browserPaneItem.view(command.tab_id):null
        if(tab && tab.chrome)return owner.browserPaneItem.chromeAgent(owner,tab,command)
        if(!tab||!tab.page)return {ok:false,error:"That browser tab has no page open."}
        const page=tab.page
        switch(command.action){
        case "browser_navigate":return tab.open(command.url)?{ok:true}:{ok:false,error:tab.status}
        case "browser_new_page":return tab.newPage(command.url).length?{ok:true}:{ok:false,error:tab.status}
        case "browser_select_page":if(!tab.order.includes(command.page_id))return {ok:false,error:"No such page."};tab.selectPage(command.page_id);return {ok:true}
        case "browser_close_page":return tab.closePage(command.page_id)?{ok:true}:{ok:false,error:"That is the only page, or there is no such page."}
        case "browser_back":page.goBack();return {ok:true}
        case "browser_forward":page.goForward();return {ok:true}
        case "browser_reload":page.reload();return {ok:true}
        case "browser_read_text":
            page.runJavaScript("document.body?document.body.innerText:''",function(text){
                manager.agent_action("command_done",JSON.stringify({id:command.id,ok:true,text:String(text||""),url:String(page.url),title:page.title}))
            })
            return {pending:true}
        case "browser_screenshot":case "browser_read_controls":return owner.browserPaneItem.agentShot(owner,tab,command)
        case "browser_click":case "browser_double_click":case "browser_move":case "browser_scroll":case "browser_type":case "browser_key":return owner.browserPaneItem.agentInput(owner,tab,command)
        }
        return {ok:false,error:"Unknown browser command."}
    }
    function setMultiExec(on){multiExecTargets=on?multiExecEligible.map(t=>t.id):[];multiExecOn=on}
    function includeInMultiExec(id,included){multiExecTargets=included?multiExecTargets.concat([id]):multiExecTargets.filter(t=>t!==id)}
    function multiExecReaches(id){return multiExecOn && multiExecTargets.includes(id)}
    // Typing in a tab that was unticked stays in that tab, which the banner states.
    function sendInput(id,text,paste){
        if(!multiExecReaches(id)){manager.terminal_input(id,text,paste);return 1}
        return JSON.parse(manager.terminal_broadcast(JSON.stringify(multiExecTargets),text,paste)).sent
    }
    property var editors: []
    // What each Database tab holds in its window: its query, and the rows being changed (DatabaseView).
    property var databaseTabs:({})
    // ---- Locking LinXTerm while it runs: every window hides, its connections go on,
    // agents are answered by nothing, and the sign-in brings it all back as it was.
    property bool locked:false
    property var lockWindow:null
    property var hiddenWindows:[]
    property int idleMinutes:0
    property bool lockConfigured:false
    Component { id:lockWindowFactory; AppLockWindow {} }
    function refreshLock(){const r=JSON.parse(manager.action("lock_state","{}"));if(r.ok){idleMinutes=r.value.state.idle_minutes || 0;lockConfigured=!!r.value.state.configured}}
    function lockNow(){
        if(locked)return {ok:true}
        // A window about to change places does so first; the time unused is looked at again soon.
        if(pendingSwitch)return {ok:false,error:"LinXTerm is switching workspaces. Lock it in a moment."}
        const r=JSON.parse(manager.action("lock_now","{}"))
        if(!r.ok)return r
        locked=true
        // Hidden behind another workspace it locks as well, and asks for the sign-in when it is
        // switched back to.
        if(away)return r
        hiddenWindows=hideWindows()
        showLock(r.value.state)
        return r
    }
    /// Hides every window that shows. Returns them with how each showed.
    function hideWindows(){
        const all=Object.keys(windows).map(k=>windows[k]).concat(editorWindows),shown=[]
        for(let i=0;i<all.length;i++){
            const w=all[i];if(!w || !w.visible)continue
            // A remote desktop on every screen comes back to its tab first.
            if(w.rdpOnAllScreens)w.rdpAllScreens(false)
            shown.push({window:w,visibility:w.visibility})
            w.hide()
        }
        return shown
    }
    function showLock(state){
        // Made beside the manager: a window inside an item without a window of its own never shows.
        lockWindow=lockWindowFactory.createObject(manager,{manager:manager,state:state,reason:"locked"})
        lockWindow.unlocked.connect(unlockedAgain)
    }
    // Switching workspaces in one window. switchIn: asked at the start to take the
    // window of the workspace being left. away: switched away from, hidden with its tabs kept.
    property var switchIn:null
    property bool away:false
    property var awayWindows:[]
    property var pendingSwitch:null
    property bool systemAnimations:true
    function goAway(id){
        awayWindows=hideWindows();away=true
        manager.action("workspaces_presence",JSON.stringify({hidden_for:id,tabs:allTabs.length}))
    }
    function comeBack(sw){
        if(!away && !sw)return
        away=false
        const shown=awayWindows;awayWindows=[]
        manager.action("workspaces_presence",JSON.stringify({hidden_for:"",tabs:allTabs.length}))
        // Locked while it was hidden: the sign-in shows, and its windows after it.
        if(locked){
            hiddenWindows=sw?shown.filter(e=>e.window!==primaryWindow):shown
            if(sw)primaryWindow.switchedInLocked(sw)
            showLock(JSON.parse(manager.action("lock_state","{}")).value.state)
            return
        }
        for(let i=0;i<shown.length;i++){const e=shown[i];if(e.window!==primaryWindow)e.window.visibility=e.visibility===Window.Hidden?Window.Windowed:e.visibility}
        if(sw)primaryWindow.switchedIn(sw);else{primaryWindow.reveal();primaryWindow.raise()}
    }
    // Hidden for a workspace that is closing: closes without asking, as that one asked.
    function closeAway(){
        if(primaryWindow)primaryWindow.exitConfirmed=true
        shutdown();Qt.quit()
    }
    function handoverTick(){
        const r=JSON.parse(manager.action("workspaces_handover",JSON.stringify({nonce:pendingSwitch?pendingSwitch.nonce:""})))
        if(!r.ok)return
        systemAnimations=r.value.animate!==false
        if(r.value.refused)manager.notice=r.value.refused
        if(r.value.close && away){closeAway();return}
        if(r.value.switch_in){pendingSwitch=null;comeBack(r.value.switch_in);return}
        if(r.value.switched && pendingSwitch){const id=pendingSwitch.id;pendingSwitch=null;goAway(id);return}
        if(pendingSwitch && Date.now()-pendingSwitch.started>20000){manager.notice=pendingSwitch.name+" did not open in time.";pendingSwitch=null}
        if(r.value.orphaned && away && !pendingSwitch){comeBack(null);manager.notice="The workspace this one was hidden in has closed, so this one shows again."}
    }
    Timer {interval:hub.away || hub.pendingSwitch?250:1000;repeat:true;running:!!hub.primaryWindow && !hub.shuttingDown;onTriggered:hub.handoverTick()}
    function unlockedAgain(){
        const w=lockWindow;lockWindow=null
        if(w){w.hide();w.destroy()}
        locked=false
        const shown=hiddenWindows;hiddenWindows=[]
        for(let i=0;i<shown.length;i++){const e=shown[i];e.window.visibility=e.visibility===Window.Hidden?Window.Windowed:e.visibility}
        if(primaryWindow){if(!primaryWindow.visible)primaryWindow.reveal();primaryWindow.raise();primaryWindow.requestActivate()}
    }
    // Another workspace's LinXTerm asked this one to come to the front.
    Timer {
        interval:1500;repeat:true;running:!hub.shuttingDown
        onTriggered:{const r=JSON.parse(hub.manager.action("workspaces_poll","{}"));if(r.ok && r.value.arrived>0)hub.manager.notice=r.value.arrived+(r.value.arrived===1?" session":" sessions")+" arrived from "+r.value.from.join(" and ")+".";if(r.ok && r.value.raise){if(hub.away){hub.comeBack(null);return}const w=hub.locked?hub.lockWindow:hub.primaryWindow;if(w===hub.primaryWindow){w.reveal();w.raise()}else if(w){if(w.visibility===Window.Minimized)w.showNormal();w.show();w.raise();w.requestActivate()}}}
    }
    Timer {
        interval:5000;repeat:true;running:!hub.shuttingDown
        onTriggered:{hub.refreshLock();if(!hub.locked && hub.lockConfigured && hub.idleMinutes>0 && hub.manager.idle_seconds()>=hub.idleMinutes*60)hub.lockNow()}
    }
    // Owned here, not by a file panel, so closing a detached window cannot lose unsaved text.
    /// Editor windows: each is made with its first file and closed with its last. New files open
    /// in editorWindow, the one used last; a tab can move to another window or a new one.
    property var editorWindows:[]
    property var editorWindow:null
    function newEditorWindow() {
        const created=editorFactory.createObject(hub,{manager:hub.manager,hub:hub,startMaximized:!!(primaryWindow && primaryWindow.preferences && primaryWindow.preferences.editor_maximized)})
        if(!created)return null
        created.placementChosen.connect(hub.rememberEditorPlacement)
        created.emptied.connect(function(){
            editorWindows=editorWindows.filter(w=>w!==created)
            if(hub.editorWindow===created)hub.editorWindow=editorWindows.length?editorWindows[editorWindows.length-1]:null
            created.visible=false;Qt.callLater(function(){created.destroy()})
        })
        created.activeChanged.connect(function(){if(created.active)hub.editorWindow=created})
        editorWindows=editorWindows.concat([created])
        return created
    }
    /// Remembers whether the editor was last maximized, for the next editor window to open that way.
    function rememberEditorPlacement(maximized){
        const preferences=primaryWindow?primaryWindow.preferences:null
        if(!preferences || !!preferences.editor_maximized===maximized)return
        primaryWindow.action("preferences",Object.assign({},preferences,{editor_maximized:maximized}))
    }
    /// Where a file panel's files come from, as an editor tab names it.
    function sourceName(target){
        const id=String(target),local=id.endsWith("#local"),tab=allTabs.find(t=>t.id===id.split("#")[0])
        if(local || (tab && tab.protocol==="file"))return "This computer"
        return tab?tab.name:""
    }
    /// Moves a file's tab to another editor window, or to a new one when `to` is null.
    function moveEditor(document,to) {
        const from=document.host
        if(!from || to===from)return false
        if(!to){to=newEditorWindow();if(!to)return false;to.x=from.x+40;to.y=from.y+40}
        to.adopt(document)
        from.release(document)
        editorWindow=to
        return true
    }
    function openEditor(target,path) {
        const found=editors.find(e=>e.target===target && (e.path===path || e.requestedPath===path))
        if(found){found.host.show(found);return found}
        if(!editorWindow){
            editorWindow=newEditorWindow()
            if(!editorWindow)return null
        }
        const editor=editorWindow.open(target,path)
        if(!editor)return null
        editor.finished.connect(function(){editors=editors.filter(e=>e!==editor)})
        editors=editors.concat([editor])
        return editor
    }
    function unsavedEditor(){return editors.find(e=>e.dirty)}
    function initialize() {
        refreshLock()
        // Opened by a switch from another workspace: takes that window's place.
        if(Qt.application.arguments.indexOf("--switch-in")>=0){const r=JSON.parse(manager.action("workspaces_handover","{}"));if(r.ok){systemAnimations=r.value.animate!==false;if(r.value.switch_in)switchIn=r.value.switch_in}}
        primaryWindow=windowFactory.createObject(hub,{workspace:hub,manager:hub.manager,windowKey:"main",isPrimary:true})
        if(!primaryWindow) {console.error("Cannot create the workspace window");Qt.exit(1);return}
        windows={main:primaryWindow}
        traceAtStart()
        loadLayout()
        // Only tunnels someone has set to start with LinXTerm, a choice they confirmed.
        Qt.callLater(function(){layoutCall("tunnels_autostart")})
    }
    // The last workspace. Nothing here connects: only pressing Reopen does, and until then what was saved stays as it is.
    property var layoutOffer: null
    property int layoutSkipped: 0
    property string savedLayoutText: ""
    property bool layoutFinished: false
    function layoutCall(name,payload){return JSON.parse(manager.action(name,JSON.stringify(payload || {})))}
    function loadLayout() {
        const loaded=layoutCall("layout_load")
        if(!loaded.ok || !loaded.value.layout)return
        primaryWindow.applyPaneSettings(loaded.value.layout.windows[0])
        // Turned off in Settings, nothing is offered, and the workspace is recorded as it changes from here.
        if(primaryWindow.preferences.reopen_offer===false)return
        if(loaded.value.layout.windows.some(w=>w.tabs.length)){layoutOffer=loaded.value.layout;layoutSkipped=loaded.value.skipped}
    }
    function layoutSnapshot() {
        const keys=Object.keys(windows).filter(k=>k!=="main")
        const states=[primaryWindow.layoutState()].concat(keys.map(k=>windows[k].layoutState()).filter(w=>w.tabs.length))
        return {version:1,windows:states}
    }
    function saveLayout() {
        if(layoutOffer || layoutFinished || shuttingDown || !primaryWindow)return
        const snapshot=layoutSnapshot(),text=JSON.stringify(snapshot)
        if(text===savedLayoutText)return
        savedLayoutText=text;layoutCall("layout_save",snapshot)
    }
    function finishLayout(){saveLayout();layoutFinished=true}
    function dismissLayout(){layoutOffer=null;layoutSkipped=0}
    /// Layouts saved by name. Saving records what is open; opening opens it, and only then connects.
    function namedLayouts(){const r=layoutCall("layouts_list");return r.ok?r.value.layouts:[]}
    function saveNamedLayout(name){return layoutCall("layouts_save",{name:name,layout:layoutSnapshot()})}
    function renameNamedLayout(name,newName){return layoutCall("layouts_rename",{name:name,new_name:newName})}
    function deleteNamedLayout(name){return layoutCall("layouts_delete",{name:name})}
    function openNamedLayout(name){
        const r=layoutCall("layouts_open",{name:name})
        if(!r.ok)return r
        layoutOffer=r.value.layout;layoutSkipped=r.value.skipped
        reopenLayout()
        return {ok:true,value:{skipped:r.value.skipped}}
    }
    function reopenLayout() {
        const plan=layoutOffer
        if(!plan)return
        dismissLayout()
        const placed=plan.windows.map((state,index)=>{
            const key=index===0?"main":openWindow(reopenGeometry(state.geometry))
            if(!key)return null
            const ids=state.tabs.map(tab=>{
                const id=manager.open_terminal(tab.session_id || "")
                if(!id.length)return ""
                if(allTabs.find(t=>t.id===id).name!==tab.title)layoutCall("rename_tab",{id:id,name:tab.title})
                if(key!=="main"){const map=Object.assign({},assignments);map[id]=key;assignments=map}
                return id
            })
            return {key:key,ids:ids,state:state}
        }).filter(entry=>entry)
        placed.forEach(entry=>windows[entry.key].restoreLayoutState(entry.state,entry.ids))
        // The detached windows just raised themselves; typing should still start in the main one.
        primaryWindow.reveal()
        Qt.callLater(closeEmptyWindows)
    }
    // A saved position may be on a screen that has since gone, so it must land on one that exists.
    function reopenGeometry(saved) {
        const source=primaryWindow,fallback={x:source.x+60,y:source.y+50,width:Math.max(900,source.width-100),height:Math.max(600,source.height-80)}
        if(!saved)return fallback
        const middleX=saved.x+saved.width/2,middleY=saved.y+saved.height/2
        const screen=Array.from(Qt.application.screens).find(s=>middleX>=s.virtualX && middleX<s.virtualX+s.width && middleY>=s.virtualY && middleY<s.virtualY+s.height)
        return screen?{x:saved.x,y:saved.y,width:Math.min(saved.width,screen.width),height:Math.min(saved.height,screen.height)}:fallback
    }
    function openWindow(geometry) {
        const key="window-"+(++nextWindow)
        const window=windowFactory.createObject(hub,Object.assign({workspace:hub,manager:hub.manager,windowKey:key,isPrimary:false},geometry))
        if(!window)return ""
        const copy=Object.assign({},windows);copy[key]=window;windows=copy
        return key
    }
    // Tabs that were never moved keep the order they opened in, after any that were.
    property var tabOrder: []
    function orderedTabIds(){const ids=allTabs.map(t=>t.id);return tabOrder.filter(id=>ids.includes(id)).concat(ids.filter(id=>!tabOrder.includes(id)))}
    function tabsFor(key) {
        const order=orderedTabIds()
        return allTabs.filter(t=>(assignments[t.id] || "main")===key).sort((a,b)=>order.indexOf(a.id)-order.indexOf(b.id))
    }
    function placeTab(id,target,after) {
        if(id===target || !allTabs.some(t=>t.id===id) || !allTabs.some(t=>t.id===target))return false
        const order=orderedTabIds().filter(other=>other!==id)
        order.splice(order.indexOf(target)+(after?1:0),0,id);tabOrder=order;return true
    }
    function shiftTab(id,key,step) {
        const tabs=tabsFor(key),neighbor=tabs[tabs.findIndex(t=>t.id===id)+step]
        return !!neighbor && placeTab(id,neighbor.id,step>0)
    }
    function move(id,key) {
        const tab=allTabs.find(t=>t.id===id),target=windows[key]
        if(!tab || !target || shuttingDown) return false
        const oldKey=assignments[id] || "main",source=windows[oldKey]
        if(source && source.activeTab===id && source.embeddedRdp)source.rdpSurface.releaseInput()
        if(oldKey!==key) {const map=Object.assign({},assignments);map[id]=key;assignments=map}
        target.activateTab(id);target.reveal()
        if(source && oldKey!==key && !source.isPrimary && tabsFor(oldKey).length===0) Qt.callLater(hub.closeEmptyWindows)
        return true
    }
    function detach(id,source) {
        if(!allTabs.some(t=>t.id===id) || shuttingDown) return null
        const key=openWindow({x:source.x+60,y:source.y+50,width:Math.max(900,source.width-100),height:Math.max(600,source.height-80)})
        if(!key) return null
        move(id,key);return windows[key]
    }
    function attach(id) { return move(id,"main") }
    /// A group's tab went to another window: the rest of the group follows it there, and is a group
    /// again in that window.
    function carryGroup(group,leadId) {
        const key=assignments[leadId] || "main",target=windows[key]
        if(!target || shuttingDown) return false
        const others=group.members.filter(id=>id!==leadId && allTabs.some(t=>t.id===id))
        if(others.every(id=>(assignments[id] || "main")===key)) return false
        for(const id of others) move(id,key)
        target.adoptGroup(group)
        return true
    }
    function acceptDrop(drop,key,target) {
        try {
            const value=JSON.parse(drop.getDataAsString("application/x-linxterm-tab"))
            if(value.token!==dragToken || !allTabs.some(t=>t.id===value.id) || !windows[key]) return false
            if(draggingId===value.id)pendingDrop={id:value.id,key:key,target:target}
            else if(!move(value.id,key))return false
            else if(target)placeTab(value.id,target.id,target.after)
            drop.acceptProposedAction();return true
        } catch(e) {return false}
    }
    function finishDrag(id,source,action) {
        draggingId=""
        const pending=pendingDrop;pendingDrop=null
        if(pending && pending.id===id && action===Qt.MoveAction){move(id,pending.key);if(pending.target)placeTab(id,pending.target.id,pending.target.after);Qt.callLater(hub.closeEmptyWindows);return}
        Qt.callLater(hub.closeEmptyWindows)
        if(action!==Qt.IgnoreAction || shuttingDown) return
        const pointer=JSON.parse(manager.window_info(source.objectName))
        // Escape/cancel inside the source window keeps its tab there.
        if(pointer.ok && pointer.mouse_x>=0 && pointer.mouse_y>=0 && pointer.mouse_x<source.width && pointer.mouse_y<source.height) return
        const window=detach(id,source)
        if(window && pointer.ok){window.x=source.x+pointer.mouse_x-120;window.y=source.y+pointer.mouse_y-15}
    }
    /// The windows, their tabs, panes and tab groups, and MultiExec, as agents read them with
    /// read_gui_workspace. Told to LinXTerm whenever it changes.
    function arrangement(){
        const keys=["main"].concat(Object.keys(windows).filter(k=>k!=="main")).filter(k=>!!windows[k])
        const shown=keys.map(k=>{
            const w=windows[k]
            const panes={layout:w.paneLayout,focused:w.focusedSlot}
            panes.tabs=w.paneTabs.slice()
            const groups=w.tabGroups.map(g=>{const group={name:g.name,shown:g.shown};group.tab_ids=g.members.slice();return group})
            const tabs=tabsFor(k).map(t=>{const tab={tab_id:t.id,name:t.name};tab.protocol=t.protocol;return tab})
            const entry={window:k,primary:w.isPrimary,active:w.activeTab || ""}
            entry.tabs=tabs;entry.panes=panes;entry.groups=groups
            return entry
        })
        const multi={on:multiExecOn}
        multi.tab_ids=multiExecOn?multiExecTargets.slice():[]
        const value={windows:shown}
        value.multi_exec=multi
        return value
    }
    property string arrangementText:""
    function reportArrangement(){
        if(shuttingDown || !primaryWindow)return
        const text=JSON.stringify(arrangement())
        if(text===arrangementText)return
        arrangementText=text;manager.agent_action("arrangement",text)
    }
    /// What an agent asked for and a person allowed. Results go back through the manager.
    function runAgentCommand(command){
        const windowOf=id=>windows[assignments[id] || "main"]
        switch(command.action){
        case "open_session":{
            const id=manager.open_terminal(command.session_id)
            if(!id.length)return {ok:false,error:manager.notice}
            primaryWindow.activateTab(id);return {ok:true,tab_id:id}
        }
        case "close_tab":{
            const owner=windowOf(command.tab_id)
            if(!owner)return {ok:false,error:"That tab has closed."}
            owner.closeTab(command.tab_id);return {ok:true}
        }
        case "reconnect_tab":{
            const result=layoutCall("reconnect_tab",{id:command.tab_id})
            return result.ok?{ok:true,tab_id:result.value}:{ok:false,error:result.error}
        }
        case "open_layout":{
            const result=openNamedLayout(command.name)
            return result.ok?{ok:true,message:"Skipped "+result.value.skipped+" removed sessions."}:{ok:false,error:result.error}
        }
        case "save_layout":{const result=saveNamedLayout(command.name);return result.ok?{ok:true}:{ok:false,error:result.error}}
        case "delete_layout":{const result=deleteNamedLayout(command.name);return result.ok?{ok:true}:{ok:false,error:result.error}}
        case "browser_new_page":case "browser_select_page":case "browser_close_page":
        case "browser_navigate":case "browser_back":case "browser_forward":case "browser_reload":case "browser_read_text":case "browser_read_controls":case "browser_screenshot":case "browser_click":case "browser_double_click":case "browser_move":case "browser_scroll":case "browser_type":case "browser_key":return browserCommand(command)
        case "run_macro":{
            const result=layoutCall("macro_run",{id:command.macro_id,terminal:command.tab_id})
            return result.ok?{ok:true,tab_id:command.tab_id}:{ok:false,error:result.error}
        }
        case "stop_macro":{const result=layoutCall("macro_cancel",{});return result.ok?{ok:true}:{ok:false,error:result.error}}
        // A person agreed to the request, which said whether other computers could use the tunnel.
        case "start_tunnel":{const result=layoutCall("tunnels_start",{session:command.session_id,name:command.name,confirmed:true});return result.ok?{ok:true}:{ok:false,error:result.error}}
        case "stop_tunnel":{const result=layoutCall("tunnels_stop",{session:command.session_id,name:command.name});return result.ok?{ok:true}:{ok:false,error:result.error}}
        case "run_report":{const result=layoutCall("reports_run",{id:command.report_id,for_seconds:command.for_seconds || 0});return result.ok?{ok:true}:{ok:false,error:result.error}}
        case "stop_report":{const result=layoutCall("reports_stop",{id:command.report_id});return result.ok?{ok:true}:{ok:false,error:result.error}}
        // Ping and trace route run in a tab of their own, as from the Tools panel.
        case "ping":case "trace_route":{
            const result=layoutCall(command.action==="ping"?"localtool_ping":"localtool_trace",{host:command.host})
            if(!result.ok)return {ok:false,error:result.error}
            primaryWindow.activateTab(result.value);return {ok:true,tab_id:result.value}
        }
        case "wake_on_lan":{
            const result=layoutCall("localtool_wake",{mac:command.mac,target:command.target || "",port:command.port || 9})
            return result.ok?{ok:true,message:result.value.said}:{ok:false,error:result.error}
        }
        // The VPN window opens on the VPN, where a person types the password: agents never give it.
        case "vpn_connect":{
            if(!primaryWindow.openVpnFor(command.vpn_id))return {ok:false,error:"That VPN is connected or connecting already."}
            return {ok:true,message:"The VPN window is open on it for a person to type the password; follow it with list_gui_vpns."}
        }
        case "vpn_disconnect":case "vpn_unforward":{
            const result=JSON.parse(manager.action(command.action,JSON.stringify({id:command.vpn_id,port:command.port || 0})))
            return result.ok?{ok:true}:{ok:false,error:result.error}
        }
        case "vpn_forward":{
            const result=JSON.parse(manager.action("vpn_forward",JSON.stringify({id:command.vpn_id,port:command.port || 0,target:command.target,target_port:command.target_port})))
            return result.ok?{ok:true,message:"Forwarded 127.0.0.1:"+result.value.forwarded+" to "+command.target+":"+command.target_port+"."}:{ok:false,error:result.error}
        }
        // The window's arrangement, as a person arranges it with the mouse.
        case "arrange_panes":{
            const owner=windowOf(command.tab_id)
            if(!owner)return {ok:false,error:"That tab has closed."}
            owner.setPaneLayout(command.layout);owner.activateTab(command.tab_id);return {ok:true}
        }
        case "select_tab":{
            const owner=windowOf(command.tab_id)
            if(!owner)return {ok:false,error:"That tab has closed."}
            if(owner.groupOf(command.tab_id))owner.showMember(command.tab_id);else owner.activateTab(command.tab_id)
            owner.reveal();return {ok:true}
        }
        case "move_tab":{
            if(!allTabs.some(t=>t.id===command.tab_id))return {ok:false,error:"That tab has closed."}
            const moved=command.window==="new"?!!detach(command.tab_id,windowOf(command.tab_id)):move(command.tab_id,command.window)
            return moved?{ok:true,message:"The tab is in window "+(assignments[command.tab_id] || "main")+"."}:{ok:false,error:"The tab could not move there."}
        }
        case "name_tab":{const result=layoutCall("rename_tab",{id:command.tab_id,name:command.name});return result.ok?{ok:true,tab_id:command.tab_id}:{ok:false,error:result.error}}
        case "group_tabs":{
            const owners=command.tab_ids.map(windowOf)
            if(owners.some(o=>!o))return {ok:false,error:"A tab has closed."}
            if(owners.some(o=>o!==owners[0]))return {ok:false,error:"Put the tabs in one window first, with move_tab."}
            const made=owners[0].groupTabs(command.tab_ids,command.name || "")
            return made?{ok:true,message:"Grouped as "+made.name+"."}:{ok:false,error:"These tabs could not be grouped."}
        }
        case "ungroup_tabs":{
            const owner=windowOf(command.tab_id),group=owner?owner.groupOf(command.tab_id):null
            if(!group)return {ok:false,error:"That tab is in no tab group."}
            owner.ungroup(group.id);return {ok:true}
        }
        // Only servers that need no account; what is shared is read-only.
        case "start_server":{
            const result=layoutCall("localtool_server_start",{kind:command.server,folder:command.folder,port:command.port,everyone:command.everyone===true,allow_write:false})
            return result.ok?{ok:true,message:"The server listens on port "+result.value.port+"."}:{ok:false,error:result.error}
        }
        case "stop_server":{const result=layoutCall("localtool_server_stop",{kind:command.server});return result.ok?{ok:true}:{ok:false,error:result.error}}
        // Traces for a problem report: the file stays here for the person to send.
        case "start_trace":{const r=layoutCall("trace_start",{keep_after_restart:false});if(r.ok)setTracing(true);return r.ok?{ok:true,message:"A trace is recording."}:{ok:false,error:r.error}}
        case "stop_trace":{const r=layoutCall("trace_stop",{});if(r.ok)tracing=false;return r.ok?{ok:true,message:"The trace was saved as "+r.value.name+", in LinXTerm's traces folder."}:{ok:false,error:r.error}}
        case "start_x_server":case "stop_x_server":{
            const result=layoutCall(command.action==="start_x_server"?"x11_start":"x11_stop",{kind:""})
            primaryWindow.refreshXServer()
            return result.ok?{ok:true}:{ok:false,error:result.error}
        }
        case "browser_send_download":{
            const result=browserChoose(command.download_id,{kind:"remote",tab:command.tab_id,folder:command.folder})
            return result.ok?{ok:true}:{ok:false,error:result.error}
        }
        }
        return {ok:false,error:"Unknown workspace command."}
    }
    function runAgentCommands(){
        const taken=JSON.parse(manager.agent_action("commands_take","{}"))
        if(!taken.ok)return
        taken.value.commands.forEach(command=>{
            let outcome
            try{outcome=runAgentCommand(command)}catch(problem){outcome={ok:false,error:String(problem)}}
            if(outcome.pending)return
            manager.agent_action("command_done",JSON.stringify({id:command.id,ok:outcome.ok===true,message:outcome.error || outcome.message || "",tab_id:outcome.tab_id || ""}))
        })
    }
    function closeEmptyWindows(){if(draggingId.length || shuttingDown)return;const keys=Object.keys(windows);for(let i=0;i<keys.length;i++){const w=windows[keys[i]];if(!w.isPrimary && tabsFor(keys[i]).length===0)w.close()}}
    function closing(window) {
        if(shuttingDown || window.isPrimary) return
        const tabs=tabsFor(window.windowKey)
        for(let i=0;i<tabs.length;i++)move(tabs[i].id,"main")
        // A question about a download asked there is asked in the main window instead.
        if(browserPromptWindow===window)browserPromptWindow=primaryWindow
        const copy=Object.assign({},windows);delete copy[window.windowKey];windows=copy
        Qt.callLater(function(){window.destroy()})
    }
    function shutdown() {
        if(shuttingDown)return
        finishLayout();shuttingDown=true
        // The workspaces hidden in this window close with it.
        manager.action("workspaces_close_hidden","{}")
        Object.keys(browserJobs).forEach(id=>{if(!browserJobs[id].isFinished && browserJobs[id].state!==4)browserJobs[id].cancel()})
        browserCall("shutdown",{})
        manager.close_all_terminals()
        const open=editors.slice();for(let i=0;i<open.length;i++){open[i].discard=true;open[i].close()}
        const list=Object.keys(windows).filter(k=>k!=="main").map(k=>windows[k])
        for(let i=0;i<list.length;i++)list[i].close()
    }
    Timer { interval:70;repeat:true;running:!!hub.primaryWindow && !hub.shuttingDown
        onTriggered:{const visible=Object.keys(hub.windows).map(k=>hub.windows[k]).filter(w=>w.visible && w.visibility!==Window.Minimized).map(w=>w.activeTab).filter(id=>id.length);hub.reconnects=JSON.parse(hub.manager.workspace_tick(JSON.stringify(visible)))}
    }
    Timer {interval:1000;repeat:true;running:!!hub.primaryWindow && !hub.shuttingDown;onTriggered:hub.saveLayout()}
    // Traces: while one records, Qt's messages, pauses of the window and the tabs'
    // states go into it four times a second, and each notice as it shows.
    property bool tracing:false
    property real traceLast:0
    function setTracing(on){tracing=on;traceLast=Date.now()}
    onTracingChanged:AppStyle.Tracer.on=tracing
    Connections {target:AppStyle.Tracer;function onNoted(category,event,fields){hub.traceNote(category,event,fields)}}
    function traceNote(category,event,fields){if(tracing)manager.action("trace_note",JSON.stringify({category:category,event:event,fields:fields||{}}))}
    Timer {interval:250;repeat:true;running:hub.tracing && !hub.shuttingDown
        onTriggered:{const now=Date.now(),gap=now-hub.traceLast;hub.traceLast=now;const r=JSON.parse(hub.manager.action("trace_tick",JSON.stringify({gap_ms:Math.round(gap)})));if(r.ok && !r.value.recording)hub.tracing=false}
    }
    Connections {target:hub.manager;function onNoticeChanged(){if(hub.tracing && hub.manager.notice.length)hub.traceNote("notice","shown",{text:hub.manager.notice})}}
    // A trace this run joined, or started with --trace, and one saved as LinXTerm last closed.
    function traceAtStart(){
        const note=layoutCall("trace_start_note"),status=layoutCall("trace_status")
        if(status.ok && status.value.here){setTracing(true);layoutCall("trace_resumed")}
        if(!note.ok)return
        if(note.value.resumed)manager.notice=note.value.resumed.unclean>0?"LinXTerm did not close normally last time, and the trace goes on recording: Help, Record a trace stops and saves it.":"A trace is recording, kept after LinXTerm restarts: Help, Record a trace stops and saves it."
        else if(note.value.saved_at_exit)manager.notice="The trace recording as LinXTerm closed was saved as "+note.value.saved_at_exit+": Help, Record a trace."
    }
    Timer {interval:500;repeat:true;running:!!hub.primaryWindow && !hub.shuttingDown
        onTriggered:{const result=JSON.parse(hub.manager.agent_action("status","{}"));if(result.ok)hub.agentState=result.value;hub.runAgentCommands();hub.reportArrangement()}
    }
}
