import QtQuick
import QtQuick.Window
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Dialogs as NativeDialogs
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Every browser tab in one window. Each keeps its own page, so a list that only grows and shrinks
// holds them: rebuilding it whenever the tabs change would reload every page.
Item {
    id:pane
    objectName:"BrowserPane"
    property var manager
    property var hub
    property var controller
    /// The address to sign in to Google at in the installed browser when the page is Google's refusal to sign in
    /// here, or "" when it is not. Only Google's own sign-in address is opened; Google checks where it continues to.
    function googleRefused(address){
        const m=/^https:\/\/accounts\.google\.com\/(?:v3\/)?signin\/rejected(?:[?#](.*))?$/.exec(String(address))
        if(!m)return ""
        const next=/(?:^|&)continue=([^&#]*)/.exec(m[1]||"")
        let target="https://www.google.com/"
        try{const d=next?decodeURIComponent(next[1]):"";if(/^https:\/\/[^\s]+$/.test(d))target=d}catch(e){}
        return "https://accounts.google.com/ServiceLogin?continue="+encodeURIComponent(target)
    }
    property var tabs:[]
    property string activeId:""
    /// Pages whose certificate a person is asked about, one at a time.
    property var certificates:[]
    readonly property var certificate:certificates.length?certificates[0]:null
    function askCertificate(error){certificates=certificates.concat([error]);certificateDialog.open()}
    function answerCertificate(accept){
        const error=certificate;if(!error)return
        if(accept)error.acceptCertificate();else error.rejectCertificate()
        certificates=certificates.slice(1)
        if(!certificates.length)certificateDialog.close()
    }
    readonly property var activeTab:{
        for(let i=0;i<views.count;i++){const item=views.itemAt(i);if(item && item.tabId===activeId)return item}
        return null
    }
    readonly property string statusText:activeTab?activeTab.status:""
    // For the window's checks.
    readonly property var extensionsDialogItem:extensionsDialog
    readonly property bool oldEngine:hub && hub.browserEngine!==null && hub.browserEngineWarning.length>0
    readonly property string engineWarning:hub?hub.browserEngineWarning:""
    readonly property var prompt:hub && hub.browserPromptWindow===controller?hub.browserPrompt:null
    function call(command,payload){return hub.browserCall(command,payload)}
    /// A page's site as blocking is kept off for it: its host, without www.
    function siteOf(url){const m=/^[a-z][a-z0-9+.-]*:\/\/(?:[^/?#@]*@)?([^/?#:]+)/i.exec(url);return m?m[1].toLowerCase().replace(/^www\./,""):""}
    function takeFocus(){if(activeTab)activeTab.takeFocus()}
    function sync(){
        const wanted=tabs.filter(t=>t.protocol==="browser").map(t=>t.id)
        for(let i=rows.count-1;i>=0;i--)if(!wanted.includes(rows.get(i).tabId)){
            // Before this window may close, as it does when its last tab leaves.
            const leaving=views.itemAt(i);if(leaving && leaving.chrome)call("chrome_park",{id:leaving.tabId})
            rows.remove(i)
        }
        wanted.forEach(id=>{
            for(let i=0;i<rows.count;i++)if(rows.get(i).tabId===id)return
            rows.append({tabId:id})
        })
    }
    onTabsChanged:sync()
    Component.onCompleted:sync()
    ListModel {id:rows}
    // The right-click menu's rows, as compact as the session menu's. A row that does not apply to
    // what was clicked takes no room.
    component PageMenuItem: MenuItem {
        property string symbol:""
        property bool shown:true
        property bool ok:true
        visible:shown;enabled:shown && ok;opacity:enabled ? 1 : 0.4
        icon.source:symbol.length ? AppStyle.Theme.icon(symbol) : ""
        icon.color:"transparent";icon.width:16;icon.height:16
        implicitHeight:shown ? AppStyle.Density.rowHeight : 0;height:implicitHeight
        topPadding:3;bottomPadding:3;leftPadding:8;rightPadding:10
        font.pixelSize:AppStyle.Typography.px(11)
    }
    component PageMenuSeparator: MenuSeparator {
        property bool shown:true
        visible:shown;implicitHeight:shown ? 7 : 0;height:implicitHeight
    }
    function view(id){for(let i=0;i<views.count;i++){const item=views.itemAt(i);if(item && item.tabId===id)return item}return null}
    // A modal dialog dims the window with an item of its own, beside the popups in the overlay.
    function modalOpen(){
        const overlay=Controls.Overlay.overlay
        if(!overlay)return false
        for(let i=0;i<overlay.children.length;i++){
            const item=overlay.children[i]
            if(item.visible && item.opacity>0 && String(item).indexOf("PopupItem")<0)return true
        }
        return false
    }
    function agentBlocked(owner,tab){
        if(!owner.visible || owner.visibility===Window.Minimized)return "The window is minimized."
        if(!tab.visible)return "Select this browser tab in the window first."
        if(modalOpen())return "A dialog is open in the window. A person has to answer it first."
        return ""
    }
    function pageView(page){return {url:String(page.url),width:Math.round(page.width),height:Math.round(page.height),scroll_x:Math.round(page.scrollPosition.x),scroll_y:Math.round(page.scrollPosition.y),loads:page.loads}}
    // LinXTerm's script on the page, which finds what can be clicked by name (browser_controls.js), in
    // a script world of its own. A page that is busy may not answer, so `done` is told null after `wait`.
    readonly property int agentWorld:77
    property string agentScript:""
    function agentAsk(page,expression,wait,done){
        if(!agentScript.length){const r=call("page_script",{});agentScript=r.ok?r.value.script:""}
        let answered=false
        function once(value){if(!answered){answered=true;done(value)}}
        page.runJavaScript(agentScript+"\n;JSON.stringify("+expression+")",agentWorld,function(text){let value=null;try{value=JSON.parse(text)}catch(e){}once(value)})
        agentLater(Date.now()+wait,function(){once(null)})
    }
    // ---- The installed Chrome or Firefox in tabs (chrome_bridge.rs): asked every tenth of a second, as the RDP view is.
    property var overlayBlocked:function(){return false}
    property var overlayRects:function(){return []}
    property bool chromeCovered:false
    property string chromeFocus:""
    // A Chrome that is ending after its last tab has closed.
    property bool chromeBusy:false
    /// Chrome has the keyboard: Windows then calls its window the active one, and not LinXTerm's around it.
    property bool chromeKeys:false
    function chromeTabs(){const all=[];for(let i=0;i<views.count;i++){const item=views.itemAt(i);if(item && item.chrome)all.push(item)}return all}
    function chromeTick(){
        const all=chromeTabs()
        if(!all.length)chromeKeys=false
        if(!all.length && !chromeBusy || !controller)return
        const front=activeTab && activeTab.chrome?activeTab:null,area=front?front.chromeView.area:pane
        const at=area.mapToItem(null,0,0),shown=!!front && pane.visible && controller.visible && controller.visibility!==Window.Minimized
        chromeCovered=overlayBlocked()
        const focus=!!front && chromeFocus===front.tabId && ["open","behind"].includes(front.chromeView.told.stage)
        const r=call("chrome_tick",{tabs:all.map(t=>t.tabId),active:front?front.tabId:"",place:{in:controller.objectName,scale:pane.Screen.devicePixelRatio,x:at.x,y:at.y,width:area.width,height:area.height,visible:shown,overlaid:shown && chromeCovered,holes:shown?overlayRects():[],glass:AppStyle.Theme.glass,focus:focus}})
        if(!r.ok)return
        chromeBusy=r.value.busy===true
        chromeKeys=Qt.platform.os==="windows" && !!front && !!r.value.tabs[front.tabId] && r.value.tabs[front.tabId].focus===true
        if(focus)chromeFocus=""
        if(r.value.arrived>0)hub.browserTick()
        all.forEach(t=>{
            const told=r.value.tabs[t.tabId];if(!told)return
            if(told.stage==="closed"){controller.closeTab(t.tabId);return}
            t.chromeView.told=told
            if(t===front)glassFor(t,told)
            t.status=told.stage==="open"?(told.asking?"Chrome asks where to save a download. Press Save there, in the folder it offers, and LinXTerm takes it from there.":told.coming>0?"Downloading…":told.title||""):told.message||""
        })
    }
    // While a dialog is dragged over the page, only the place of its hole, as often as it moves.
    function chromePlace(places){
        const front=activeTab && activeTab.chrome?activeTab:null
        if(!front || !controller || front.chromeView.told.stage!=="open")return
        const area=front.chromeView.area,at=area.mapToItem(null,0,0),shown=pane.visible && controller.visible && controller.visibility!==Window.Minimized
        if(!shown)return
        const r=call("chrome_place",{active:front.tabId,place:{in:controller.objectName,scale:pane.Screen.devicePixelRatio,x:at.x,y:at.y,width:area.width,height:area.height,visible:true,overlaid:overlayBlocked(),holes:places || overlayRects(),glass:AppStyle.Theme.glass,focus:false}})
        if(r.ok)glassFor(front,r.value)
    }
    // The picture of the page behind a see-through menu or dialog (native_glass.h). A new one is drawn before the
    // hole is cut, which waits for that.
    function glassFor(tab,told){tab.chromeView.glassPicture=told.picture || 0;if(told.again>0){glassDrawn.interval=told.again;glassDrawn.restart()}}
    Timer {id:glassDrawn;onTriggered:pane.chromePlace()}
    Timer {interval:100;repeat:true;running:(rows.count>0 || pane.chromeBusy) && !!pane.hub && !pane.hub.shuttingDown;onTriggered:pane.chromeTick()}
    // An agent's command in Chrome. Control comes on first, for which Chrome starts again with its pages.
    function chromeAgent(owner,tab,command){
        const seen=!["browser_navigate","browser_new_page","browser_select_page","browser_close_page","browser_back","browser_forward","browser_reload","browser_read_text"].includes(command.action)
        function problem(){return tab.chromeView.told.stage==="ended"?tab.chromeView.told.message:seen?agentBlocked(owner,tab):""}
        const blocked=problem()
        if(blocked.length)return {ok:false,error:blocked}
        const end=Date.now()+45000
        function ready(){
            const gone=problem()
            if(gone.length){agentDone(command,{error:gone});return}
            if(!tab.chromeView.open || !tab.chromeView.control){
                if(Date.now()>end)agentDone(command,{error:"Chrome did not start again with control in time. Look at the tab in the window."})
                else agentLater(Date.now()+100,ready)
                return
            }
            const asked=call("chrome_agent",{id:tab.tabId,command:command,scale:tab.Screen.devicePixelRatio})
            if(!asked.ok){agentDone(command,{error:asked.error});return}
            function wait(){
                const r=call("chrome_job",{id:tab.tabId,job:asked.value.job})
                if(!r.ok){agentDone(command,{error:r.error});return}
                if(!r.value.done){agentLater(Date.now()+40,wait);return}
                const answer=r.value.answer
                if(answer.pointed)tab.chromeView.arrow(answer.pointed)
                delete answer.pointed;delete answer.pages
                if(answer.image_data!==undefined)answer.window_active=JSON.parse(manager.window_info(owner.objectName)).native_active===true
                agentDone(command,answer)
            }
            wait()
        }
        const on=tab.chromeView.control?{ok:true}:call("chrome_control",{id:tab.tabId,on:true})
        if(!on.ok)return {ok:false,error:on.error}
        ready();return {pending:true}
    }
    function agentDone(command,answer){manager.agent_action("command_done",JSON.stringify(Object.assign({id:command.id,message:answer.error||""},answer,{ok:answer.ok===true})))}
    function agentLabel(found){return !found || !found.kind?"":found.name?found.kind+(found.kind==="nothing to click"?": ":" ")+"\""+found.name+"\"":found.kind==="nothing to click"?found.kind:found.kind+" without a name"}
    // A screenshot, whole or a part of an earlier one enlarged, or the page's controls alone.
    function agentShot(owner,tab,command){
        const blocked=agentBlocked(owner,tab)
        if(blocked.length)return {ok:false,error:blocked}
        const page=tab.page,reading=command.action==="browser_read_controls"
        let region=null
        if(!reading && command.width){
            const part=call("frame_part",{id:tab.tabId,view:pageView(page),frame_id:command.frame_id||"",x:command.x,y:command.y,width:command.width,height:command.height})
            if(!part.ok)return {ok:false,error:part.error}
            region=part.value.region
        }
        if(!reading && command.overlay!=="marks")return agentPicture(owner,tab,command,region,null)
        function read(tries){
            const before=JSON.stringify(pageView(page))
            agentAsk(page,"linxtermPage.read("+Math.round(page.width)+")",8000,function(found){
                if(tab.page!==page){agentDone(command,{error:"The page has gone."});return}
                if(!found || !found.controls){agentDone(command,{error:"The page did not answer. It may be busy: try again, or take a screenshot without numbers."});return}
                // Numbers belong where the page was when they were read.
                if(JSON.stringify(pageView(page))!==before){
                    if(tries>0)read(tries-1);else agentDone(command,{error:"The page kept moving while its controls were read. Try again."})
                    return
                }
                if(!reading){const answer=agentPicture(owner,tab,command,region,found);if(!answer.pending)agentDone(command,answer);return}
                const frame=call("frame_issue",{id:tab.tabId,view:pageView(page),image_width:Math.round(page.width),image_height:Math.round(page.height),controls:found.controls,reading:found.reading})
                if(!frame.ok){agentDone(command,{error:frame.error});return}
                agentDone(command,{ok:true,url:String(page.url),title:page.title,frame_id:frame.value.frame_id,controls:frame.value.controls,clipped:found.clipped,other_sites:found.other_sites})
            })
        }
        read(3);return {pending:true}
    }
    function agentPicture(owner,tab,command,region,found){
        const blocked=agentBlocked(owner,tab)
        if(blocked.length)return {ok:false,error:blocked}
        const page=tab.page,whole={x:0,y:0,width:page.width,height:page.height}
        const pointer=tab.agentPoint && tab.agentPoint.page===page?{x:tab.agentPoint.x,y:tab.agentPoint.y}:null
        const marks=[]
        if(found)found.controls.forEach(function(c,i){if(c.seen)marks.push({n:i+1,x:c.x,y:c.y,width:c.width,height:c.height})})
        const notes={region:region||whole,grid:command.overlay==="grid",marks:marks,cursor:pointer && command.cursor!==false?[pointer.x,pointer.y]:null}
        // The arrow people see is left out: the picture has its own, where the agent last pointed. So is the address
        // bar's list, which is the person's history and not the page.
        tab.agentCursor.covered=true;tab.addressBar.covered=true
        const shot=JSON.parse(manager.browser_page(owner.objectName,JSON.stringify({op:"capture",max_width:command.max_width||1280,max_height:command.max_height||800,notes:notes})))
        tab.agentCursor.covered=false;tab.addressBar.covered=false
        if(!shot.ok)return {ok:false,error:shot.error}
        const asked={id:tab.tabId,view:pageView(page),image_width:shot.image_width,image_height:shot.image_height,region:region||whole,part:!!region,pointer:pointer}
        if(found){asked.controls=found.controls;asked.reading=found.reading}
        const frame=call("frame_issue",asked)
        if(!frame.ok)return {ok:false,error:frame.error}
        const answer={ok:true,url:String(page.url),title:page.title,frame_id:frame.value.frame_id,image_data:shot.image_data,image_width:shot.image_width,image_height:shot.image_height,page_width:Math.round(page.width),page_height:Math.round(page.height),window_active:shot.window_active,pointer:frame.value.pointer}
        if(found){answer.controls=frame.value.controls;answer.clipped=found.clipped;answer.other_sites=found.other_sites}
        agentDone(command,answer)
        return {pending:true}
    }
    function agentInput(owner,tab,command){
        const blocked=agentBlocked(owner,tab)
        if(blocked.length)return {ok:false,error:blocked}
        const page=tab.page
        const op=({browser_click:"click",browser_double_click:"double_click",browser_move:"move",browser_scroll:"scroll"})[command.action]||""
        function send(request){
            page.forceActiveFocus();page.agentUntil=Date.now()+5000
            if(request.op!=="text" && request.op!=="key"){
                page.agentPointed=Date.now();tab.agentPoint={page:page,x:request.x,y:request.y}
                const at=page.mapToItem(tab,request.x,request.y)
                tab.agentCursor.show(at.x,at.y,request.op==="click" || request.op==="double_click")
            }
            const sent=JSON.parse(manager.browser_page(owner.objectName,JSON.stringify(request)))
            return sent.ok?{ok:true}:{ok:false,error:sent.error}
        }
        // What was seen is what is there: asked again after the page has answered.
        function still(){return tab.page!==page?"The page has gone.":agentBlocked(owner,tab)}
        if(op.length && command.control){
            const aim=function(tries){
                const known=call("frame_control",{id:tab.tabId,frame_id:command.frame_id,view:pageView(page),control:command.control})
                if(!known.ok)return known.error
                page.agentPointed=Date.now()
                agentAsk(page,"linxtermPage.aim("+JSON.stringify(known.value.reading)+","+command.control+","+Math.round(page.width)+")",8000,function(at){
                    const gone=still()
                    if(gone.length){agentDone(command,{error:gone});return}
                    if(!at){agentDone(command,{error:"The page did not answer, so nothing was clicked. It may be busy: try again."});return}
                    if(at.error){agentDone(command,{error:at.error+" ("+agentLabel(at)+")"});return}
                    // Scrolled to: the page is given a moment to settle, and asked where it is then.
                    if(at.scrolled && tries>0){agentLater(Date.now()+250,function(){const gone=still()||aim(tries-1);if(gone)agentDone(command,{error:gone})});return}
                    const sent=send({op:op,x:at.x,y:at.y})
                    agentDone(command,sent.ok?{ok:true,hit:agentLabel(at)}:sent)
                })
                return ""
            }
            const problem=aim(3)
            return problem?{ok:false,error:problem}:{pending:true}
        }
        const seen={id:tab.tabId,frame_id:command.frame_id,view:pageView(page)}
        if(op.length){seen.x=command.x;seen.y=command.y}
        const at=call("frame_check",seen)
        if(!at.ok)return {ok:false,error:at.error}
        if(op==="scroll")return send({op:"scroll",x:at.value.x,y:at.value.y,ticks:command.ticks})
        if(op.length){
            // What is there is asked first, because a click can take it away. A page too busy to say is clicked all the same.
            page.agentPointed=Date.now()
            agentAsk(page,"linxtermPage.at("+at.value.x+","+at.value.y+","+Math.round(page.width)+")",1500,function(found){
                const gone=still()
                if(gone.length){agentDone(command,{error:gone});return}
                seen.view=pageView(page)
                const again=call("frame_check",seen)
                if(!again.ok){agentDone(command,{error:again.error});return}
                const sent=send({op:op,x:at.value.x,y:at.value.y})
                agentDone(command,sent.ok?{ok:true,hit:agentLabel(found)||"unknown: the page did not say"}:sent)
            })
            return {pending:true}
        }
        if(command.action==="browser_key" && command.key!=="Space")return send({op:"key",key:command.key})
        // Anything that would put characters in a field: a password stays for a person to enter.
        // A click's focus lands a moment after it is sent, so this waits for it, and while the
        // text goes in the page drops whatever reaches a password field after the check.
        agentLater(page.agentPointed+600,function(){
            if(!tab.page){agentDone(command,{error:"The page has gone."});return}
            agentAsk(page,"linxtermPage.typing(3000)",8000,function(where){
                const gone=still(),may=gone.length?{ok:false,error:gone}:call("may_type",{where:where})
                agentDone(command,!may.ok?{error:may.error}:send(command.action==="browser_type"?{op:"text",text:command.text}:{op:"key",key:command.key}))
            })
        })
        return {pending:true}
    }
    property var typing:[]
    // Soonest first, and in the order asked where two are due together.
    function agentLater(due,run){
        const list=typing.slice();let at=list.length
        while(at>0 && list[at-1].due>due)at--
        list.splice(at,0,{due:due,run:run});typing=list
    }
    Timer {
        interval:40;repeat:true;running:pane.typing.length>0
        onTriggered:{
            const now=Date.now()
            while(pane.typing.length && pane.typing[0].due<=now){const next=pane.typing[0];pane.typing=pane.typing.slice(1);next.run()}
        }
    }
    onPromptChanged:{
        // Another download may be waiting behind the one just answered.
        if(prompt && (!downloadDialog.visible || downloadDialog.asking!==prompt.id))downloadDialog.begin()
        if(!prompt && downloadDialog.visible)downloadDialog.close()
    }
    ColumnLayout {
        anchors.fill:parent;spacing:0
        Item {
            id:stack;Layout.fillWidth:true;Layout.fillHeight:true
            Rectangle {anchors.fill:parent;color:AppStyle.Theme.color("#101010")}
            Repeater {
                id:views;model:rows
                delegate:Item {
                    id:tab
                    required property string tabId
                    anchors.fill:parent;visible:tabId===pane.activeId
                    property string status:""
                    property string engineProblem:""
                    // A tab holds several pages. Each keeps its own engine view, added and removed but
                    // never rebuilt; `order` is only how the left panel lists them.
                    property var pageViews:({})
                    property var order:[]
                    property string currentPage:""
                    property int nextPage:1
                    property var tabProfile:null
                    property string tabIdentity:""
                    // A button beside the address bar for each extension switched on, where this tab's
                    // session runs extensions.
                    property var extensionButtons:[]
                    function extensionsWithout(){return tabIdentity.length?"identity":pane.hub.browserEngine && tabProfile===pane.hub.browserEngine.privateProfile?"private":""}
                    function refreshExtensionButtons(){
                        const engine=pane.hub?pane.hub.browserEngine:null
                        if(!engine || !tabProfile || extensionsWithout().length || !engine.keptModern || tabProfile!==engine.keptProfile){extensionButtons=[];return}
                        extensionButtons=engine.extensions().filter(e=>e.on).map(e=>Object.assign({},e,{icon:pane.hub.browserCall("extension_icon",{path:e.path}).value.icon || ""}))
                    }
                    onTabProfileChanged:refreshExtensionButtons()
                    Connections {target:pane.hub;ignoreUnknownSignals:true;function onBrowserExtensionTickChanged(){tab.refreshExtensionButtons()}}
                    property string startAddress:""
                    readonly property var page:pageViews[currentPage]||null
                    // Where an agent last pointed on which page, and the arrow that shows it.
                    property var agentPoint:null
                    readonly property alias agentCursor:agentArrow
                    readonly property alias addressBar:address
                    property bool keepsHistory:false
                    property bool chrome:false
                    // Why LinXTerm's own browser shows the page of a session that uses Chrome or Firefox.
                    property string instead:""
                    readonly property alias chromeView:chromeArea
                    function openChrome(){
                        const opened=pane.call("chrome_open",{id:tabId,scale:tab.Screen.devicePixelRatio})
                        const name=opened.ok?opened.value.browser:chromeArea.browser
                        chromeArea.told=opened.ok?{stage:"opening",message:"Opening "+name+"…",browser:name}:{stage:"ended",message:opened.error,browser:name}
                    }
                    ChromeTab {
                        id:chromeArea;objectName:"ChromeTab";anchors.fill:parent;visible:tab.chrome;z:5;tabId:tab.tabId
                        shown:tab.chrome && tab.visible && pane.visible;covered:pane.chromeCovered
                        manager:pane.manager;copyText:pane.controller?pane.controller.copyText:null;readClipboard:pane.controller?pane.controller.clipboardText:null
                        onAgain:tab.openChrome()
                        onFront:pane.chromeFocus=tab.tabId
                        onEndControl:pane.call("chrome_control",{id:tab.tabId,on:false})
                    }
                    onPageChanged:agentArrow.hide()
                    AgentCursor {id:agentArrow}
                    readonly property var pageMenu:menuForPage
                    function takeFocus(){if(chrome){pane.chromeFocus=tabId;chromeArea.takeFocus()}else if(page)page.forceActiveFocus();else address.forceActiveFocus()}
                    function newPage(url,behind){
                        if(order.length>=64){status="This tab has as many pages as it can hold.";return ""}
                        const id="page"+(nextPage++)
                        order=order.concat([id]);engines.append({pageId:id,startUrl:url})
                        if(!behind || !currentPage.length){currentPage=id;publish()}
                        return id
                    }
                    function selectPage(id){if(order.includes(id)){currentPage=id;publish()}}
                    function closePage(id){
                        const at=order.indexOf(id)
                        if(at<0 || order.length<2)return false
                        const left=order.filter(p=>p!==id)
                        if(currentPage===id)currentPage=left[Math.min(at,left.length-1)]
                        order=left
                        const views=Object.assign({},pageViews);delete views[id];pageViews=views
                        for(let i=0;i<engines.count;i++)if(engines.get(i).pageId===id){engines.remove(i);break}
                        publish();return true
                    }
                    function movePage(from,to){const next=order.slice();next.splice(to,0,next.splice(from,1)[0]);order=next;publish()}
                    function pagesNow(){return order.map(id=>{const p=pageViews[id];return {page_id:id,url:p?String(p.url):"",title:p?p.title:"",muted:p?p.audioMuted:false,current:id===currentPage}})}
                    readonly property bool favorite:{favoriteTick;return !!page && pane.call("favorite_state",{url:String(page.url)}).value===true}
                    property int favoriteTick:0
                    function toggleFavorite(){if(!page)return;const answer=pane.call("favorite_toggle",{url:String(page.url),title:page.title});if(!answer.ok)status=answer.error;favoriteTick++}
                    ListModel {id:engines}
                    // What the page was right-clicked on decides the rows: a link, an image or other
                    // media, a selection, a field being edited, or the page itself.
                    IconMenu {
                        id:menuForPage;objectName:"BrowserPageMenu"
                        property var info:({})
                        property var target:null
                        readonly property bool onLink:String(info.link||"").length>0
                        readonly property bool onImage:info.mediaType===1
                        readonly property bool onMedia:info.mediaType===2 || info.mediaType===3
                        readonly property bool editing:info.editable===true
                        readonly property bool selecting:!editing && String(info.selected||"").length>0
                        readonly property bool onPage:!onLink && !onImage && !onMedia && !editing && !selecting
                        function can(flag){return ((info.edit||0)&flag)!==0}
                        function run(name){if(target)target.act(name)}
                        function opens(url){return !!target && target.allowed(url,true)}
                        function show(view,data){info=data;target=view;popup(view,data.x,data.y)}
                        PageMenuItem {symbol:"add";text:"Open link in a new page";shown:menuForPage.onLink;ok:menuForPage.opens(menuForPage.info.link);onTriggered:tab.newPage(menuForPage.info.link)}
                        PageMenuItem {symbol:"link";text:"Copy link address";shown:menuForPage.onLink;onTriggered:menuForPage.run("copyLink")}
                        PageMenuItem {symbol:"download";text:"Save link…";shown:menuForPage.onLink;onTriggered:menuForPage.run("saveLink")}
                        PageMenuSeparator {shown:menuForPage.onLink && (menuForPage.onImage || menuForPage.onMedia || menuForPage.selecting)}
                        PageMenuItem {symbol:"image";text:"Open image in a new page";shown:menuForPage.onImage;ok:menuForPage.opens(menuForPage.info.media);onTriggered:tab.newPage(menuForPage.info.media)}
                        PageMenuItem {symbol:"copy";text:"Copy image";shown:menuForPage.onImage;onTriggered:menuForPage.run("copyImage")}
                        PageMenuItem {symbol:"link";text:"Copy image address";shown:menuForPage.onImage;onTriggered:menuForPage.run("copyMedia")}
                        PageMenuItem {symbol:"download";text:"Save image…";shown:menuForPage.onImage;onTriggered:menuForPage.run("saveImage")}
                        PageMenuItem {symbol:"link";text:"Copy media address";shown:menuForPage.onMedia;onTriggered:menuForPage.run("copyMedia")}
                        PageMenuItem {symbol:"download";text:"Save media…";shown:menuForPage.onMedia;onTriggered:menuForPage.run("saveMedia")}
                        PageMenuSeparator {shown:(menuForPage.onImage || menuForPage.onMedia) && menuForPage.selecting}
                        PageMenuItem {symbol:"copy";text:"Copy";shown:menuForPage.selecting;onTriggered:menuForPage.run("copy")}
                        PageMenuItem {symbol:"undo";text:"Undo";shown:menuForPage.editing;ok:menuForPage.can(0x1);onTriggered:menuForPage.run("undo")}
                        PageMenuItem {symbol:"redo";text:"Redo";shown:menuForPage.editing;ok:menuForPage.can(0x2);onTriggered:menuForPage.run("redo")}
                        PageMenuSeparator {shown:menuForPage.editing}
                        PageMenuItem {symbol:"cut";text:"Cut";shown:menuForPage.editing;ok:menuForPage.can(0x4);onTriggered:menuForPage.run("cut")}
                        PageMenuItem {symbol:"copy";text:"Copy";shown:menuForPage.editing;ok:menuForPage.can(0x8);onTriggered:menuForPage.run("copy")}
                        PageMenuItem {symbol:"paste";text:"Paste";shown:menuForPage.editing;ok:menuForPage.can(0x10);onTriggered:menuForPage.run("paste")}
                        PageMenuItem {symbol:"paste";text:"Paste as plain text";shown:menuForPage.editing;ok:menuForPage.can(0x10);onTriggered:menuForPage.run("pastePlain")}
                        PageMenuItem {symbol:"select-all";text:"Select all";shown:menuForPage.editing;ok:menuForPage.can(0x40);onTriggered:menuForPage.run("selectAll")}
                        PageMenuItem {symbol:"back";text:"Back";shown:menuForPage.onPage;ok:!!menuForPage.target && menuForPage.target.canGoBack;onTriggered:menuForPage.run("back")}
                        PageMenuItem {symbol:"forward";text:"Forward";shown:menuForPage.onPage;ok:!!menuForPage.target && menuForPage.target.canGoForward;onTriggered:menuForPage.run("forward")}
                        PageMenuItem {symbol:"refresh";text:"Reload";shown:menuForPage.onPage;onTriggered:menuForPage.run("reload")}
                        PageMenuSeparator {shown:menuForPage.onPage}
                        PageMenuItem {symbol:"select-all";text:"Select all";shown:menuForPage.onPage;onTriggered:menuForPage.run("selectAll")}
                        PageMenuItem {symbol:"sessions";text:tab.favorite?"Remove from favorites":"Add to favorites";shown:menuForPage.onPage;onTriggered:tab.toggleFavorite()}
                    }
                    function open(text){
                        const answer=pane.call("check_address",{text:text})
                        if(!answer.ok){status=answer.error;return false}
                        if(page){page.url=answer.value.url;address.text=answer.value.url;status=""}
                        return answer.ok
                    }
                    function publish(){
                        if(!page)return
                        pane.call("tab_state",{id:tabId,url:String(page.url),title:page.title,loading:page.loading,pages:pagesNow()})
                        favoriteTick++
                        if(!address.activeFocus)address.text=String(page.url)
                    }
                    Component.onCompleted:{
                        const opening=pane.call("tab_open",{id:tabId})
                        if(!opening.ok){status=opening.error;return}
                        // Chrome in the tab needs no engine of LinXTerm's own.
                        if(opening.value.chrome===true){chrome=true;openChrome();return}
                        const profiles=pane.hub.browserProfiles()
                        if(!profiles){engineProblem=(opening.value.instead?opening.value.instead+" ":"")+pane.hub.browserEngineError;return}
                        instead=opening.value.instead?opening.value.instead+" LinXTerm's own browser shows the page.":""
                        tabIdentity=opening.value.identity || "";keepsHistory=opening.value.keeps_history===true
                        tabProfile=profiles.profile(opening.value.keep_signins,tabIdentity);startAddress=opening.value.url
                        newPage(opening.value.url)
                    }
                    // Not only covered in a Chrome or Firefox tab: a button under it still felt the pointer, and its tooltip
                    // stayed once Chrome's window lay over it.
                    Rectangle {
                        id:toolbar;objectName:"BrowserToolbar";visible:!tab.chrome;anchors.left:parent.left;anchors.right:parent.right;anchors.top:parent.top;height:bar.implicitHeight+8;color:AppStyle.Theme.color("#202020")
                        RowLayout {
                            id:bar;anchors.left:parent.left;anchors.right:parent.right;anchors.verticalCenter:parent.verticalCenter;anchors.margins:4;spacing:AppStyle.Density.gap
                            IconButton {objectName:"BrowserBack";symbol:"back";display:AbstractButton.IconOnly;enabled:!!tab.page && tab.page.canGoBack;ToolTip.visible:hovered;ToolTip.text:"Back";onClicked:tab.page.goBack()}
                            IconButton {objectName:"BrowserForward";symbol:"forward";display:AbstractButton.IconOnly;enabled:!!tab.page && tab.page.canGoForward;ToolTip.visible:hovered;ToolTip.text:"Forward";onClicked:tab.page.goForward()}
                            IconButton {objectName:"BrowserReload";symbol:!!tab.page && tab.page.loading?"stop":"refresh";display:AbstractButton.IconOnly;enabled:!!tab.page;ToolTip.visible:hovered;ToolTip.text:!!tab.page && tab.page.loading?"Stop":"Reload";onClicked:tab.page.loading?tab.page.stop():tab.page.reload()}
                            BrowserAddress {
                                id:address;objectName:"BrowserAddress";Layout.fillWidth:true;enabled:!!tab.page;over:tab;shownAddress:tab.page?String(tab.page.url):""
                                suggest:function(text){const answer=pane.call("suggest",{id:tab.tabId,text:text});return answer.ok?answer.value:{items:[],completion:null}}
                                forget:function(url){pane.call("history_remove",{url:url})}
                                onChosenAddress:function(to){if(tab.open(to))tab.takeFocus()}
                            }
                            IconButton {objectName:"BrowserGo";symbol:"connect";text:"Go";enabled:!!tab.page;onClicked:address.commit()}
                            Repeater {
                                model:tab.extensionButtons
                                IconButton {
                                    required property var modelData
                                    objectName:"BrowserExtensionButton-"+modelData.id;display:AbstractButton.IconOnly
                                    symbol:modelData.icon.length?"":"packages";icon.source:modelData.icon.length?modelData.icon:AppStyle.Theme.icon("packages")
                                    ToolTip.visible:hovered;ToolTip.text:modelData.name+(modelData.popup.length?"":" (it has no page of its own)")
                                    onClicked:{if(modelData.popup.length)extensionsDialog.openPopup(modelData);else extensionsDialog.show(tab.extensionsWithout())}
                                }
                            }
                            // Extensions' blocking rules, applied by LinXTerm: what they blocked on
                            // this site, and a switch to keep the site out of them.
                            IconButton {
                                objectName:"BrowserBlocking"
                                readonly property var status:pane.hub?pane.hub.blockerStatus:null
                                readonly property string site:pane.siteOf(tab.page?String(tab.page.url):"")
                                readonly property bool blocking:!!status && !status.unblocked.some(u=>site===u || site.endsWith("."+u))
                                readonly property int count:status && status.stats.by_site[site] || 0
                                visible:!!tab.page && !!status && status.rules>0 && tab.extensionsWithout()==="" && site.length>0
                                symbol:"blocking";checkable:true;checked:blocking
                                text:blocking?(count>0?count+" blocked":"Blocking"):"Not blocking"
                                ToolTip.visible:hovered
                                ToolTip.text:blocking?"Extensions' blocking rules apply here: "+count+" blocked or replaced on "+site+" since LinXTerm started. Click to stop blocking on "+site+"; the page loads again.":"Extensions' blocking rules are off for "+site+". Click to block here again; the page loads again."
                                onClicked:{const r=pane.hub.blockerSite(String(tab.page.url),!blocking);if(r.ok)tab.page.reload()}
                            }
                            IconButton {objectName:"BrowserFavorite";symbol:"sessions";display:AbstractButton.IconOnly;checkable:true;checked:tab.favorite;enabled:!!tab.page;ToolTip.visible:hovered;ToolTip.text:tab.favorite?"Remove from favorites":"Add to favorites";onClicked:tab.toggleFavorite()}
                            IconButton {objectName:"BrowserExtensions";symbol:"packages";display:AbstractButton.IconOnly;enabled:!!tab.page;ToolTip.visible:hovered;ToolTip.text:"Extensions";onClicked:extensionsDialog.show(tab.extensionsWithout())}
                        }
                    }
                    Rectangle {
                        id:warning;objectName:"BrowserOldEngine";visible:pane.oldEngine && !!tab.page;anchors.left:parent.left;anchors.right:parent.right;anchors.top:toolbar.bottom;height:visible?AppStyle.Density.height:0;color:AppStyle.Theme.color("#4a3a16")
                        UiLabel {id:oldText;anchors.left:parent.left;anchors.right:parent.right;anchors.verticalCenter:parent.verticalCenter;anchors.margins:7;textFormat:Text.PlainText;elide:Text.ElideRight;color:AppStyle.Theme.color("#ffe2a0");text:pane.engineWarning}
                    }
                    // Google refuses to sign in inside a browser built into another program, whatever it is called
                        //: the sign-in is offered in the installed browser instead.
                    Rectangle {
                        id:googleBar;objectName:"BrowserGoogleRefused";visible:!!tab.page && pane.googleRefused(String(tab.page.url)).length>0
                        anchors.left:parent.left;anchors.right:parent.right;anchors.top:warning.bottom;height:visible?AppStyle.Density.height+8:0;color:AppStyle.Theme.color("#1f3346")
                        RowLayout {anchors.fill:parent;anchors.leftMargin:8;anchors.rightMargin:6;spacing:8
                            UiLabel {Layout.fillWidth:true;textFormat:Text.PlainText;elide:Text.ElideRight;color:AppStyle.Theme.color("#d6e8f8")
                                text:"Google does not allow signing in inside a browser that is part of another program. Sign in with your installed browser instead."}
                            IconButton {objectName:"BrowserGoogleOpen";symbol:"globe";text:"Open in installed browser";onClicked:Qt.openUrlExternally(pane.googleRefused(String(tab.page.url)))}
                        }
                    }
                    Repeater {
                        model:engines
                        delegate:WebPlace {
                            id:engine
                            required property string pageId
                            required property string startUrl
                            objectName:"BrowserLoader";x:0;y:googleBar.y+googleBar.height;width:tab.width;height:tab.height-y;visible:pageId===tab.currentPage
                            property bool wasLoading:false
                            Component.onCompleted:{
                                if(!open("BrowserEngine.qml",{profile:tab.tabProfile,url:startUrl,agentGuard:function(url){const answer=pane.call("may_open",{url:url});return answer.ok?"":answer.error}}))
                                    tab.engineProblem="The browser view could not be created."
                            }
                            onLoaded:{const views=Object.assign({},tab.pageViews);views[pageId]=item;tab.pageViews=views;tab.publish()}
                            Connections {
                                target:engine.item;ignoreUnknownSignals:true
                                function onStateChanged(){
                                    const page=engine.item
                                    if(engine.wasLoading && !page.loading)pane.call("page_visited",{id:tab.tabId,url:String(page.url),title:page.title})
                                    engine.wasLoading=page.loading
                                    if(engine.pageId!==tab.currentPage)return
                                    tab.publish();if(page.loading)tab.status="Loading…";else if(tab.status==="Loading…")tab.status=tab.instead
                                }
                                function onProblem(text){if(engine.pageId===tab.currentPage)tab.status=text}
                                function onCertificateQuestion(error){pane.askCertificate(error)}
                                function onNewPageRequested(url){tab.newPage(url)}
                                function onMenuWanted(info){tab.pageMenu.show(engine.item,info)}
                            }
                        }
                    }
                    ColumnLayout {
                        objectName:"BrowserMissing";visible:tab.engineProblem.length>0;anchors.centerIn:parent;width:Math.min(parent.width-48,620);spacing:AppStyle.Density.gap
                        IconLabel {symbol:"globe";text:pane.manager.from_store?"No browser to show this page in":"The browser component is not installed";font.bold:true}
                        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#cccccc");text:pane.manager.from_store?"LinXTerm from the Microsoft Store shows web pages in a browser installed on this computer. Install Google Chrome or Firefox and open this tab again, or edit the session and choose another browser under Open in.":Qt.platform.os==="windows"?"It is a separate download because of its size. Run Install-LinXTerm-Browser.ps1 from the LinXTerm Browser package, then open this tab again.":"Install it from your system's packages, then open this tab again:\n\nsudo apt install qml6-module-qtwebengine qml6-module-qtwebchannel qml6-module-qtpositioning"}
                        UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#888888");font.pixelSize:AppStyle.Typography.px(10);visible:!pane.manager.from_store;text:tab.engineProblem}
                    }
                }
            }
        }
        Rectangle {
            objectName:"BrowserDownloads";visible:pane.hub && pane.hub.browserDownloads.length>0 && pane.visible;Layout.fillWidth:true;color:AppStyle.Theme.color("#202020")
            implicitHeight:visible?list.implicitHeight+8:0
            ColumnLayout {
                id:list;anchors.left:parent.left;anchors.right:parent.right;anchors.top:parent.top;anchors.margins:4;spacing:2
                Repeater {
                    model:pane.hub?pane.hub.browserDownloads.slice(-4):[]
                    delegate:RowLayout {
                        required property var modelData
                        Layout.fillWidth:true;spacing:AppStyle.Density.gap
                        IconLabel {symbol:"download";text:modelData.name;Layout.preferredWidth:240;elide:Text.ElideMiddle}
                        UiProgressBar {Layout.preferredWidth:140;visible:modelData.stage==="fetching"||modelData.stage==="choosing";from:0;to:modelData.total||1;value:modelData.total?modelData.received:0;indeterminate:!modelData.total}
                        UiLabel {Layout.fillWidth:true;textFormat:Text.PlainText;elide:Text.ElideRight;color:AppStyle.Theme.color("#cccccc");text:pane.describe(modelData)}
                        IconButton {visible:modelData.stage==="failed"&&modelData.fetched;symbol:"transfer";text:"Choose again…";onClicked:pane.call("choose_again",{download:modelData.id})}
                        IconButton {visible:modelData.stage==="sending"&&modelData.place.kind==="remote"&&modelData.message.length>0;symbol:"view";text:"Show tab";onClicked:pane.hub.activate(modelData.place.tab)}
                        IconButton {visible:modelData.stage==="fetching"||modelData.stage==="failed";symbol:"cancel";text:"Discard";onClicked:pane.hub.browserDiscard(modelData.id)}
                    }
                }
                RowLayout {
                    visible:pane.hub && pane.hub.browserDownloads.some(d=>d.stage==="done")
                    Item {Layout.fillWidth:true}
                    IconButton {objectName:"BrowserClearDownloads";symbol:"delete";text:"Clear finished";onClicked:pane.call("clear",{})}
                }
            }
        }
    }
    function describe(d){
        const to=d.place.kind==="remote"?d.place.label+":"+d.place.folder:d.place.folder||""
        if(d.message.length)return d.message
        switch(d.stage){
        case "choosing":return "Waiting for you to choose where it goes."
        case "fetching":return "Downloading, then to "+to
        case "sending":return "Sending to "+to
        default:return ""
        }
    }
    Timer {
        id:folderTimer;interval:80;repeat:true
        onTriggered:{
            const dialog=downloadDialog,answer=pane.call("folder_status",{id:dialog.folderTab,job:dialog.folderJob})
            if(!answer.ok){stop();dialog.problem=answer.error;return}
            if(answer.value.pending)return
            stop();dialog.folderPath=answer.value.path;dialog.folders=answer.value.folders;dialog.remoteFolderField.text=answer.value.path
        }
    }
    UiFolderDialog {id:folderPicker;title:"Save downloads to";onAccepted:hereFolder.text=pane.manager.local_file_path(selectedFolder.toString())}
    UiDialog {
        id:downloadDialog;objectName:"BrowserDownloadDialog"
        parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;closePolicy:Popup.NoAutoClose;width:Math.min(560,parent?parent.width-40:560);title:"Where should this download go?"
        property string problem:""
        /// The download being asked about.
        property int asking:0
        readonly property var targets:pane.hub?pane.hub.browserTargets:[]
        // Choosing a folder on the connected system, without moving that tab's own file panel.
        property bool browsing:false
        property var folders:[]
        property string folderPath:""
        property string folderTab:""
        property int folderJob:0
        readonly property bool folderBusy:folderTimer.running
        function loadFolder(path){
            const target=targets[targetBox.currentIndex]
            if(!target || folderTimer.running)return
            problem=""
            const answer=pane.call("folder_list",{id:target.tab,path:path})
            if(!answer.ok){problem=answer.error;return}
            folderTab=target.tab;folderJob=answer.value.job;folderTimer.start()
        }
        function browse(){const target=targets[targetBox.currentIndex];if(!target)return;browsing=true;loadFolder(remoteFolder.text.length?remoteFolder.text:target.folder)}
        function openFolder(name){loadFolder(folderPath==="/"?"/"+name:folderPath+"/"+name)}
        function folderUp(){const cut=folderPath.lastIndexOf("/");loadFolder(cut>0?folderPath.substring(0,cut):"/")}
        function begin(){
            asking=pane.prompt.id;folderTimer.stop()
            problem="";browsing=false;folders=[];folderPath="";fetchThere.checked=false
            const list=targets
            remoteChoice.checked=list.length>0;hereChoice.checked=list.length===0
            targetBox.currentIndex=0
            remoteFolder.text=list.length?list[0].folder:""
            if(!hereFolder.text.length){const info=pane.call("info",{});if(info.ok)hereFolder.text=info.value.downloads}
            open()
        }
        function send(){
            const id=asking
            const target=targets[targetBox.currentIndex]
            if(remoteChoice.checked && target && fetchThere.checked && target.can_fetch){
                const fetching=pane.hub.browserFetchThere(id,target,remoteFolder.text,pane.prompt.name)
                if(!fetching.ok)problem=fetching.error;else if(asking===id)close()
                return
            }
            const place=remoteChoice.checked?{kind:"remote",tab:target?target.tab:"",folder:remoteFolder.text}:{kind:"here",folder:hereFolder.text}
            const answer=pane.hub.browserChoose(id,place)
            if(!answer.ok)problem=answer.error;else if(asking===id)close()
        }
        function cancelDownload(){const id=asking;pane.hub.browserDiscard(id);if(asking===id)close()}
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            UiLabel {objectName:"BrowserDownloadName";Layout.fillWidth:true;wrapMode:Text.WrapAnywhere;textFormat:Text.PlainText;font.bold:true;text:pane.prompt?pane.prompt.name:""}
            UiLabel {Layout.fillWidth:true;textFormat:Text.PlainText;color:AppStyle.Theme.color("#aaaaaa");elide:Text.ElideRight;text:pane.prompt?"From "+pane.prompt.source:""}
            UiRadioButton {id:remoteChoice;objectName:"BrowserToRemote";text:"A connected system";enabled:downloadDialog.targets.length>0}
            RowLayout {
                objectName:"BrowserRemoteRow";enabled:remoteChoice.checked;Layout.fillWidth:true;Layout.leftMargin:22;spacing:AppStyle.Density.gap
                UiComboBox {id:targetBox;objectName:"BrowserTargets";Layout.preferredWidth:190;Layout.minimumWidth:120;model:downloadDialog.targets.map(t=>t.name+(t.as_root?" (root)":""));onActivated:if(downloadDialog.targets[currentIndex]){remoteFolder.text=downloadDialog.targets[currentIndex].folder;downloadDialog.browsing=false}}
                UiTextField {id:remoteFolder;objectName:"BrowserRemoteFolder";Layout.fillWidth:true;Layout.minimumWidth:80;selectByMouse:true;placeholderText:"/home/user"}
                IconButton {objectName:"BrowserBrowseFolders";symbol:"folder";text:"Browse…";enabled:downloadDialog.targets.length>0 && !downloadDialog.folderBusy;onClicked:downloadDialog.browse()}
            }
            ColumnLayout {
                objectName:"BrowserFolderBrowser";visible:downloadDialog.browsing;enabled:remoteChoice.checked;Layout.fillWidth:true;Layout.leftMargin:22;spacing:2
                RowLayout {
                    Layout.fillWidth:true;spacing:AppStyle.Density.gap
                    IconButton {objectName:"BrowserFolderUp";symbol:"back";text:"Up";enabled:!downloadDialog.folderBusy && downloadDialog.folderPath!=="/" && downloadDialog.folderPath.length>0;onClicked:downloadDialog.folderUp()}
                    UiLabel {Layout.fillWidth:true;textFormat:Text.PlainText;elide:Text.ElideMiddle;color:AppStyle.Theme.color("#cccccc");text:downloadDialog.folderBusy?"Reading…":downloadDialog.folderPath}
                }
                Rectangle {
                    Layout.fillWidth:true;Layout.preferredHeight:190;color:AppStyle.Theme.color("#181818");border.color:AppStyle.Theme.color("#3a3a3a")
                    ListView {
                        objectName:"BrowserFolderList";anchors.fill:parent;anchors.margins:2;clip:true;model:downloadDialog.folders;boundsBehavior:Flickable.StopAtBounds
                        delegate:ItemDelegate {
                            required property string modelData
                            width:ListView.view.width;height:AppStyle.Density.height;enabled:!downloadDialog.folderBusy;Accessible.name:AppStyle.Typography.textsIn(contentItem)
                            contentItem:IconLabel {symbol:"folder";text:parent.modelData;elide:Text.ElideRight}
                            onClicked:downloadDialog.openFolder(modelData)
                        }
                    }
                    UiLabel {visible:!downloadDialog.folderBusy && downloadDialog.folders.length===0;anchors.centerIn:parent;textFormat:Text.PlainText;color:AppStyle.Theme.color("#888888");text:"No folders here"}
                }
            }
            UiCheckBox {
                id:fetchThere;objectName:"BrowserFetchThere";Layout.leftMargin:22;enabled:remoteChoice.checked
                visible:!!downloadDialog.targets[targetBox.currentIndex] && downloadDialog.targets[targetBox.currentIndex].can_fetch===true
                text:"Have that system fetch it itself (curl or wget)"
            }
            UiLabel {
                objectName:"BrowserFetchThereNote";visible:fetchThere.visible;enabled:remoteChoice.checked;Layout.fillWidth:true;Layout.leftMargin:48
                wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#888888");font.pixelSize:AppStyle.Typography.px(10)
                text:"Best for large public files. Sign-ins here are not passed on."
            }
            UiLabel {visible:downloadDialog.targets.length===0;Layout.fillWidth:true;Layout.leftMargin:22;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(10);text:"Connect an SSH, SFTP or FTP tab, or an RDP tab's file panel, to send downloads to it."}
            UiRadioButton {id:hereChoice;objectName:"BrowserToHere";text:"This computer"}
            RowLayout {
                enabled:hereChoice.checked;Layout.fillWidth:true;Layout.leftMargin:22;spacing:AppStyle.Density.gap
                UiTextField {id:hereFolder;objectName:"BrowserHereFolder";Layout.fillWidth:true;Layout.minimumWidth:80;selectByMouse:true}
                IconButton {objectName:"BrowserBrowseHere";symbol:"folder";text:"Browse…";onClicked:folderPicker.open()}
            }
            UiLabel {objectName:"BrowserDownloadProblem";visible:text.length>0;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#ff9a8a");text:downloadDialog.problem}
            UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#888888");font.pixelSize:AppStyle.Typography.px(10);text:"It is held in a private folder here until it has arrived, and an existing file is never replaced without asking."}
            RowLayout {
                Layout.alignment:Qt.AlignRight
                IconButton {objectName:"BrowserSend";symbol:"accept";text:"Send";onClicked:downloadDialog.send()}
                IconButton {objectName:"BrowserCancelDownload";symbol:"cancel";text:"Cancel";onClicked:downloadDialog.cancelDownload()}
            }
        }
        readonly property var remoteFolderField:remoteFolder
    }
    UiDialog {
        id:certificateDialog;objectName:"BrowserCertificateDialog"
        parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;closePolicy:Popup.NoAutoClose;width:Math.min(520,parent?parent.width-40:520);title:"This site's certificate cannot be verified"
        enterAccepts:false
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            UiLabel {Layout.fillWidth:true;wrapMode:Text.WrapAnywhere;textFormat:Text.PlainText;font.bold:true;text:pane.certificate?String(pane.certificate.url):""}
            UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;text:pane.certificate?pane.certificate.description:""}
            UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#aaaaaa");text:"Someone could be listening, or this could be a device with its own certificate. Continue only if you expected this."}
            RowLayout {
                Layout.alignment:Qt.AlignRight
                IconButton {objectName:"BrowserCertificateAccept";symbol:"accept";text:"Accept once";onClicked:pane.answerCertificate(true)}
                IconButton {objectName:"BrowserCertificateReject";symbol:"cancel";text:"Go back";onClicked:pane.answerCertificate(false)}
            }
        }
    }
    // Extensions for the built-in browser: from the Chrome Web Store, or a folder, .crx or .zip a
    // person has; each shown with what it asks for before it is added, switched on and off, updated
    // from the store, and removed. They run in sessions that keep sign-ins.
    UiDialog {
        id:extensionsDialog;objectName:"BrowserExtensionsDialog";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
        width:Math.min(640,parent?parent.width-40:640);title:"Browser extensions";standardButtons:Dialog.NoButton
        // Why no extension runs in the tab the dialog was opened from: private, identity, or empty.
        property string without:""
        property string message:""
        readonly property var engine:pane.hub?pane.hub.browserEngine:null
        // Asked of the engine when the dialog is first shown, and again as extensions change: asking
        // makes the profile that keeps sign-ins, which a window with only private tabs never needs.
        property bool available:false
        property var items:[]
        property string problem:""
        property bool used:false
        function refresh(){
            if(!used || !engine)return
            available=engine.extensionsAvailable();items=available?engine.extensions():[];problem=engine.extensionProblem
        }
        function show(without){extensionsDialog.without=without || "";message="";used=true;refresh();open()}
        // From the status bar's notice of updates the schedule found: shown, and asked at once.
        function showUpdates(){if(!pane.hub.browserProfiles())return false;show("");if(available && items.length>0)checkUpdates();return true}
        function setSchedule(days){
            const r=pane.hub.browserCall("extension_schedule_set",{days:days})
            if(!r.ok){message=r.error;return false}
            pane.hub.extensionSchedule=r.value;return true
        }
        readonly property var everyDays:[0,1,7,30]
        // Where each came from: the Chrome Web Store (with its version) or a file.
        property var sources:({})
        function readSources(){const r=pane.hub.browserCall("extensions",{});sources=r.ok?(r.value.sources||{}):{}}
        // An extension checked and shown, waiting for the person: Add or Cancel. An update holds the
        // id of the one it replaces.
        property var review:null
        property string replaces:""
        property bool busy:false
        property string busyText:""
        property int job:0
        property var updates:[]
        property string updateNote:""
        property var jobDone:null
        function discard(item){if(item && item.folder)pane.hub.browserCall("extension_discard",{folder:item.folder})}
        /// A folder, or a .crx or .zip a person has: checked, then shown before it is added.
        function add(path){
            message="";updates=[];updateNote=""
            const r=pane.hub.browserCall("extension_prepare",{path:path})
            if(!r.ok){message=r.error;return}
            discard(review);review=r.value;replaces=""
        }
        /// From a Chrome Web Store link or id, fetched away from the window.
        function fetch(link){
            message="";updates=[];updateNote=""
            const r=pane.hub.browserCall("extension_fetch",{link:link,chrome:engine.chromeVersion()})
            if(!r.ok){message=r.error;return}
            wait(r.value.job,"Fetching it from the Chrome Web Store…",function(result){discard(review);review=result;replaces=""})
        }
        function checkUpdates(){
            message="";updateNote=""
            const installed=items.map(e=>({id:e.id,name:e.name,path:e.path}))
            const r=pane.hub.browserCall("extension_updates",{chrome:engine.chromeVersion(),installed:installed})
            if(!r.ok){message=r.error;return}
            wait(r.value.job,"Asking the Chrome Web Store for newer versions…",function(result){
                updates.forEach(u=>discard(u.prepared));updates=result.updates
                updateNote=(result.checked===0?"None of these came from the Chrome Web Store, so there is nothing to ask it.":result.updates.length===0?"Each is the newest version.":result.updates.length+(result.updates.length===1?" update is ready.":" updates are ready."))
                    +(result.problems.length?" "+result.problems.join(" "):"")
            })
        }
        function wait(id,text,then){busy=true;busyText=text;job=id;jobDone=then;jobTimer.restart()}
        Timer {
            id:jobTimer;interval:250;repeat:true
            onTriggered:{
                const r=pane.hub.browserCall("extension_job",{job:extensionsDialog.job})
                if(r.ok && !r.value.done)return
                stop();extensionsDialog.busy=false
                if(!r.ok)extensionsDialog.message=r.error
                else if(r.value.problem)extensionsDialog.message=r.value.problem
                else extensionsDialog.jobDone(r.value.result)
            }
        }
        /// Shows an update the way an addition is shown: what it newly asks for first.
        function reviewUpdate(update){review=Object.assign({},update.prepared,{added:update.added});replaces=update.id;updates=updates.filter(u=>u.id!==update.id)}
        // Kept until the engine says it has its own copy, so where it came from can be noted.
        property var adding:null
        function confirm(){
            const item=review;if(!item)return
            message="";review=null;adding=item
            if(!(replaces.length?engine.replaceExtension(replaces,item.folder):engine.addExtension(item.folder))){message="This browser engine cannot add extensions.";discard(item);adding=null}
        }
        function cancelReview(){discard(review);review=null;replaces=""}
        Connections {
            target:extensionsDialog.engine;ignoreUnknownSignals:true
            function onExtensionInstalled(id,problem){
                const item=extensionsDialog.adding;if(!item)return
                extensionsDialog.adding=null;extensionsDialog.replaces=""
                if(!problem.length && id.length){const kept=pane.hub.browserCall("extension_source",{id:id,store:item.from_store,version:item.version});if(kept.ok)pane.hub.extensionSchedule=kept.value.schedule}
                extensionsDialog.discard(item);extensionsDialog.readSources()
            }
        }
        function remove(id){if(!engine.removeExtension(id))return false;const kept=pane.hub.browserCall("extension_source",{id:id,remove:true});if(kept.ok)pane.hub.extensionSchedule=kept.value.schedule;readSources();return true}
        onOpened:readSources()
        onClosed:{cancelReview();updates.forEach(u=>discard(u.prepared));updates=[]}
        function openPopup(item){extensionPopup.title=item.name;extensionPopup.address=item.popup;extensionPopup.open()}
        contentItem:ColumnLayout {
            spacing:AppStyle.Density.gap
            UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText
                text:"An extension can read and change every page opened in sessions that keep sign-ins, including what you type there. Add only ones you trust. LinXTerm shows what an extension asks for before it is added, and fetches from the Chrome Web Store only when you ask. On a schedule you choose it only asks the store what is newer."}
            // The engine runs extensions but never applies their blocking rules: LinXTerm does.
            UiLabel {
                objectName:"BrowserBlockerNote";visible:extensionsDialog.available && text.length>0;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11)
                readonly property var engine:pane.hub?pane.hub.browserEngine:null
                readonly property var status:pane.hub?pane.hub.blockerStatus:null
                color:engine && engine.blocker && engine.blocker.problem.length?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.muted
                text:!engine || !status?"":engine.blocker && engine.blocker.problem.length?engine.blocker.problem:status.rules===0?"":"LinXTerm applies the blocking rules extensions come with, as Chrome would: "+status.stats.blocked+" blocked and "+status.stats.redirected+" replaced since LinXTerm started. Rules an extension changes while it runs, such as its own per-site settings, are not seen: use the blocking button beside the address instead."
            }
            UiLabel {visible:!extensionsDialog.available;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#e4b16b")
                text:"This build's browser engine has no extensions: they need Qt 6.10 or later. On Ubuntu 24.04 the package with its own Qt has them. A session can also open in an installed browser, with that browser's extensions."}
            UiLabel {visible:extensionsDialog.available && extensionsDialog.without==="identity";Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#e4b16b")
                text:"This tab's session tells sites it is another browser, and keeps its sign-ins apart: no extension runs in it."}
            UiLabel {visible:extensionsDialog.available && extensionsDialog.without==="private";Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#e4b16b")
                text:"This tab's session does not keep sign-ins, so no extension runs in it. Tick \"Keep sign-ins\" in the session's settings to use them there."}
            UiLabel {visible:extensionsDialog.available && extensionsDialog.items.length===0;text:"No extensions added.";textFormat:Text.PlainText;color:AppStyle.Theme.muted}
            ListView {
                id:extensionList;objectName:"BrowserExtensionList";visible:extensionsDialog.items.length>0
                Layout.fillWidth:true;Layout.preferredHeight:Math.min(320,contentHeight);clip:true;spacing:4
                model:extensionsDialog.items
                delegate:RowLayout {
                    required property var modelData
                    width:extensionList.width;spacing:AppStyle.Density.gap
                    UiCheckBox {objectName:"BrowserExtensionOn";Accessible.name:modelData.name;checked:modelData.on;onClicked:extensionsDialog.engine.setExtension(modelData.id,checked)}
                    ColumnLayout {
                        Layout.fillWidth:true;spacing:0
                        UiLabel {Layout.fillWidth:true;textFormat:Text.PlainText;elide:Text.ElideRight;font.bold:true
                            readonly property var source:extensionsDialog.sources[modelData.id]
                            text:modelData.name+(source?(source.version.length?"  "+source.version:"")+(source.store?"  · Chrome Web Store":"  · from a file"):"")}
                        UiLabel {
                            objectName:"BrowserExtensionRules";Layout.fillWidth:true;visible:text.length>0;textFormat:Text.PlainText;elide:Text.ElideRight;color:AppStyle.Theme.muted;font.pixelSize:AppStyle.Typography.px(10)
                            ToolTip.visible:hoverRules.hovered && truncated;ToolTip.text:text
                            HoverHandler {id:hoverRules}
                            readonly property var loaded:pane.hub?(pane.hub.blockerStatus.loaded||[]).find(l=>l.id===modelData.id):null
                            text:!modelData.on || !loaded || loaded.rules+loaded.unsupported+loaded.invalid===0?"":"Its blocking rules: "+loaded.rules.toLocaleString(Qt.locale(),"f",0)+" in "+loaded.lists+(loaded.lists===1?" list":" lists")+", applied by LinXTerm"+(loaded.unsupported>0?"; "+loaded.unsupported+" that change headers are not applied":"")+(loaded.invalid>0?"; "+loaded.invalid+" with errors passed over":"")+"."
                        }
                        UiLabel {Layout.fillWidth:true;visible:text.length>0;text:modelData.problem.length?modelData.problem:modelData.description;textFormat:Text.PlainText;elide:Text.ElideRight;color:modelData.problem.length?AppStyle.Theme.color("#f08a7a"):AppStyle.Theme.muted;font.pixelSize:AppStyle.Typography.px(11)}
                    }
                    IconButton {symbol:"view";text:"Open";visible:modelData.popup.length>0 && modelData.on;onClicked:extensionsDialog.openPopup(modelData)}
                    IconButton {objectName:"BrowserExtensionRemove";symbol:"delete";text:"Remove";onClicked:extensionsDialog.remove(modelData.id)}
                }
            }
            // An update waiting: its versions, and Review to see what it newly asks for.
            Repeater {
                model:extensionsDialog.review?[]:extensionsDialog.updates
                RowLayout {
                    required property var modelData
                    Layout.fillWidth:true
                    UiLabel {Layout.fillWidth:true;textFormat:Text.PlainText;elide:Text.ElideRight
                        text:modelData.name+": "+modelData.from+" → "+modelData.to+(modelData.added.length?", asking for more":"")}
                    IconButton {objectName:"BrowserExtensionUpdate-"+modelData.id;symbol:"refresh";text:"Review…";onClicked:extensionsDialog.reviewUpdate(modelData)}
                }
            }
            UiLabel {visible:text.length>0 && !extensionsDialog.review;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.muted;text:extensionsDialog.updateNote}
            // How often the store is asked by itself; it only finds what is newer, for Review.
            RowLayout {
                Layout.fillWidth:true;visible:!extensionsDialog.review && extensionsDialog.available
                UiLabel {text:"Ask the Chrome Web Store for updates";textFormat:Text.PlainText}
                UiComboBox {
                    objectName:"BrowserExtensionSchedule";Layout.preferredWidth:160
                    model:["Only when asked","Every day","Every week","Every month"]
                    currentIndex:Math.max(0,extensionsDialog.everyDays.indexOf(pane.hub.extensionSchedule.days || 0))
                    onActivated:index=>extensionsDialog.setSchedule(extensionsDialog.everyDays[index])
                }
                UiLabel {
                    objectName:"BrowserExtensionScheduleNote";Layout.fillWidth:true;elide:Text.ElideRight;color:AppStyle.Theme.muted
                    readonly property var schedule:pane.hub.extensionSchedule
                    text:!schedule.days?"":schedule.last_checked>0?"Last asked "+new Date(schedule.last_checked*1000).toLocaleString(Qt.locale(),Locale.ShortFormat)+(pane.hub.extensionUpdatesWaiting>0?"; "+pane.hub.extensionUpdatesWaiting+(pane.hub.extensionUpdatesWaiting===1?" update found":" updates found"):""):"Not asked yet"
                }
            }
            // What is about to be added: where it came from and what it asks for, in plain words.
            Rectangle {
                objectName:"BrowserExtensionReview";visible:!!extensionsDialog.review;Layout.fillWidth:true
                implicitHeight:reviewColumn.implicitHeight+16;radius:AppStyle.Theme.radius("dialog");color:"transparent";border.color:AppStyle.Theme.edge
                ColumnLayout {
                    id:reviewColumn;anchors.fill:parent;anchors.margins:8;spacing:4
                    readonly property var item:extensionsDialog.review || ({asks:[],name:"",version:""})
                    UiLabel {Layout.fillWidth:true;textFormat:Text.PlainText;wrapMode:Text.WordWrap;font.bold:true
                        text:(extensionsDialog.replaces.length?"Update ":"Add ")+reviewColumn.item.name+(reviewColumn.item.version?" "+reviewColumn.item.version:"")+"?"}
                    UiLabel {Layout.fillWidth:true;textFormat:Text.PlainText;wrapMode:Text.WordWrap;visible:text.length>0;color:AppStyle.Theme.muted;text:reviewColumn.item.description || ""}
                    UiLabel {
                        objectName:"BrowserExtensionReviewSource";Layout.fillWidth:true;textFormat:Text.PlainText;wrapMode:Text.WordWrap
                        color:reviewColumn.item.from_store?AppStyle.Theme.color("#86d39b"):AppStyle.Theme.color("#e4b16b")
                        text:reviewColumn.item.from_store?"From the Chrome Web Store: its signature and the store's were checked."
                            :reviewColumn.item.signed?"Signed by its developer, and checked, but not by the Chrome Web Store: you are trusting whoever gave you the file."
                            :"Not signed: nothing says who made it or that it is unchanged. Add it only if you made it or trust where it came from."
                    }
                    readonly property var shown:extensionsDialog.replaces.length?(reviewColumn.item.added || []):reviewColumn.item.asks
                    UiLabel {Layout.fillWidth:true;textFormat:Text.PlainText;wrapMode:Text.WordWrap
                        text:extensionsDialog.replaces.length?(reviewColumn.shown.length?"This version newly asks to:":"This version asks for nothing new."):(reviewColumn.shown.length?"It asks to:":"It asks for no permissions.")}
                    Repeater {
                        model:reviewColumn.shown
                        UiLabel {
                            required property var modelData
                            Layout.fillWidth:true;Layout.leftMargin:12;textFormat:Text.PlainText;wrapMode:Text.WordWrap
                            color:modelData.serious?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.windowText
                            text:"• "+modelData.text+(modelData.text.indexOf(modelData.what)<0?"  ("+modelData.what+")":"")
                        }
                    }
                    RowLayout {
                        Layout.alignment:Qt.AlignRight
                        IconButton {objectName:"BrowserExtensionConfirm";symbol:"accept";text:extensionsDialog.replaces.length?"Update":"Add extension";onClicked:extensionsDialog.confirm()}
                        IconButton {objectName:"BrowserExtensionCancelAdd";symbol:"cancel";text:"Cancel";onClicked:extensionsDialog.cancelReview()}
                    }
                }
            }
            UiLabel {visible:extensionsDialog.busy;Layout.fillWidth:true;textFormat:Text.PlainText;color:AppStyle.Theme.muted;text:extensionsDialog.busyText}
            UiLabel {visible:text.length>0;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#f08a7a")
                text:extensionsDialog.message.length?extensionsDialog.message:extensionsDialog.problem}
            RowLayout {
                Layout.fillWidth:true;visible:!extensionsDialog.review
                UiTextField {id:storeLink;objectName:"BrowserExtensionLink";Layout.fillWidth:true;enabled:extensionsDialog.available && !extensionsDialog.busy;placeholderText:"A link to an extension in the Chrome Web Store, or its id";onAccepted:extensionsDialog.fetch(text)}
                IconButton {objectName:"BrowserExtensionGet";symbol:"download";text:"Get";enabled:extensionsDialog.available && !extensionsDialog.busy && storeLink.text.trim().length>0;onClicked:extensionsDialog.fetch(storeLink.text)}
            }
            RowLayout {
                Layout.alignment:Qt.AlignRight;visible:!extensionsDialog.review
                IconButton {objectName:"BrowserExtensionUpdates";symbol:"refresh";text:"Check for updates";enabled:extensionsDialog.available && !extensionsDialog.busy && extensionsDialog.items.length>0;onClicked:extensionsDialog.checkUpdates()}
                IconButton {objectName:"BrowserExtensionAddFolder";symbol:"folder";text:"Add a folder…";enabled:extensionsDialog.available && !extensionsDialog.busy;onClicked:extensionFolder.open()}
                IconButton {objectName:"BrowserExtensionAddZip";symbol:"import";text:"Add a .crx or .zip…";enabled:extensionsDialog.available && !extensionsDialog.busy;onClicked:extensionZip.open()}
                IconButton {symbol:"cancel";text:"Close";onClicked:extensionsDialog.close()}
            }
        }
    }
    Connections {target:pane.hub;ignoreUnknownSignals:true;function onBrowserExtensionTickChanged(){extensionsDialog.refresh()}}
    UiFolderDialog {id:extensionFolder;title:"Add an extension's folder";onAccepted:extensionsDialog.add(pane.manager.local_file_path(selectedFolder.toString()))}
    UiFileDialog {id:extensionZip;title:"Add an extension file";nameFilters:["Chrome extensions (*.crx *.zip)","All files (*)"];onAccepted:extensionsDialog.add(pane.manager.local_file_path(selectedFile.toString()))}
    UiDialog {
        id:extensionPopup;objectName:"BrowserExtensionPopupDialog";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
        width:Math.min(460,parent?parent.width-40:460);height:Math.min(640,parent?parent.height-60:640);standardButtons:Dialog.NoButton
        property string address:""
        readonly property var page:popupPlace.item
        onOpened:popupPlace.open("BrowserExtensionPopup.qml",{profile:pane.hub.browserEngine.profile(true),url:address})
        onClosed:popupPlace.clear()
        contentItem:ColumnLayout {
            WebPlace {id:popupPlace;Layout.fillWidth:true;Layout.fillHeight:true}
            IconButton {Layout.alignment:Qt.AlignRight;symbol:"cancel";text:"Close";onClicked:extensionPopup.close()}
        }
    }
}
