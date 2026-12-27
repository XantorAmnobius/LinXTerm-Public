import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Polling reports and their alerts. A report polls chosen saved SSH sessions for chosen
// measurements in rounds, every system in each round, by hand (one round or for a time) or on a
// schedule while LinXTerm runs. Finished runs are kept in the history for the days chosen. Saving a schedule, or making one
// poll more systems or more often, asks for the master password; agents can only read reports.
// Alerts can also go by email or to a webhook; adding or changing where they go asks for the
// master password too, and the account's password or the webhook's address stays in the
// system's credential store.
UiDialog {
    id:reports
    objectName:"ReportsDialog"
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    required property var host
    // It does not block the window behind it, so that a person can look at something there and come back.
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:false;closePolicy:Popup.CloseOnEscape
    // Resized by the grip at its bottom right corner; the size is kept while LinXTerm runs.
    property real wanted_width:1000
    property real wanted_height:760
    // Maximized, it fills the window; restored, it goes back to the size chosen with the grip.
    maximizable:true
    width:maximized && parent ? parent.width : Math.max(720,Math.min(wanted_width,parent ? parent.width-20 : wanted_width))
    height:maximized && parent ? parent.height : Math.max(480,Math.min(wanted_height,parent ? parent.height-20 : wanted_height))
    title:"Reports and alerts";standardButtons:Dialog.NoButton
    property var data:({reports:[],runs:{},finished:{},last:{},alerts:[],systems:[],metrics:[],schedules_allowed:false,paused:false,master_set:false,unlocked:false})
    property string selectedId:""
    property var draft:null
    property string message:""
    property bool failed:false
    property bool needsMaster:false
    property bool unlocking:false
    property int page:0
    property string chartMetric:"cpu"
    // The results as a chart over time, or as a table with a row for each round.
    property string resultsView:"chart"
    // A row for each round, newest first: when it began and each system's value of the measure, or
    // its problem. Polls from before rounds were kept are counted in order.
    function roundRows(r,metric){
        if(!r || !r.systems)return []
        const rows={}
        r.systems.forEach((system,i)=>system.polls.forEach((poll,j)=>{
            const key=poll.round || j+1
            if(!rows[key])rows[key]={round:key,at:poll.at,cells:r.systems.map(()=>null)}
            rows[key].at=Math.min(rows[key].at,poll.at)
            rows[key].cells[i]=poll.problem?{problem:poll.problem}:{value:poll.values[metric]}
        }))
        return Object.values(rows).sort((a,b)=>b.round-a.round)
    }
    property string exportFormat:"csv"
    // How long Run now runs: one round, or rounds for a time.
    readonly property var runLengths:[{label:"One round",seconds:0},{label:"For 15 minutes",seconds:900},{label:"For 30 minutes",seconds:1800},{label:"For 1 hour",seconds:3600},{label:"For 2 hours",seconds:7200},{label:"For 4 hours",seconds:14400},{label:"For 8 hours",seconds:28800},{label:"For 24 hours",seconds:86400}]
    property int runLength:0
    // The history: runs kept, and a past run being looked at in place of the latest results.
    property var history:({entries:[],days:30})
    property bool historyAll:false
    property var historyView:null
    function loadHistory(){const r=call("reports_history");if(r.ok)history=r.value;return r}
    readonly property var historyShown:(history.entries || []).filter(e=>historyAll || e.report_id===selectedId)
    function reportName(id){const r=data.reports.find(x=>x.id===id);return r?r.name:"A deleted report"}
    function kindLabel(kind){return kind==="once"?"One round":kind==="run"?"Run by hand":"Scheduled period"}
    function whenFull(seconds){return new Date(seconds*1000).toLocaleString(Qt.locale(),Locale.ShortFormat)}
    function showPast(entry){
        const r=call("reports_history_read",{file:entry.file})
        if(!r.ok){report(false,r.error);return false}
        if(entry.report_id!==selectedId)select(entry.report_id)
        historyView=Object.assign({file:entry.file},r.value);page=0
        // The past run's results are below the report's settings: the page scrolls to them.
        Qt.callLater(()=>{const f=reportScroll.contentItem;if(f && f.contentY!==undefined)f.contentY=Math.max(0,Math.min(runHeadingRow.y,f.contentHeight-f.height))})
        report(true,"");return true
    }
    // Runs chosen to see side by side or export together, by their history file, in the order chosen.
    property var historyChosen:[]
    property var comparison:null
    function choose(file,on){historyChosen=on?historyChosen.filter(f=>f!==file).concat([file]):historyChosen.filter(f=>f!==file)}
    readonly property bool canCompare:historyChosen.length>=2 && historyChosen.length<=6
    function compareChosen(){
        const r=call("reports_history_compare",{files:historyChosen})
        if(!r.ok){report(false,r.error);return false}
        comparison=r.value;report(true,"");return true
    }
    // A cell side by side: the average, with the lowest and highest, and the run's problems there.
    function compareCell(row,i){
        const s=row.runs[i],problems=row.problems[i]
        const trouble=problems>0?problems+(problems===1?" problem":" problems"):""
        if(!s)return trouble.length?trouble:"–"
        return reports.shown(s.average,row.metric)+"  ("+reports.shown(s.low,row.metric)+" to "+reports.shown(s.high,row.metric)+")"+(trouble.length?"  · "+trouble:"")
    }
    function removePast(entry){
        const r=call("reports_history_remove",{file:entry.file})
        if(!r.ok){report(false,r.error);return false}
        if(historyView && historyView.file===entry.file)historyView=null
        choose(entry.file,false)
        loadHistory();report(true,"Removed from the history.");return true
    }
    function keepDays(days){
        const r=call("reports_history_days",{days:days})
        report(r.ok,r.ok?"The history keeps runs for "+r.value.days+(r.value.days===1?" day.":" days."):r.error)
        loadHistory();return r.ok
    }
    Timer {interval:5000;repeat:true;running:reports.visible && reports.page===2;onTriggered:reports.loadHistory()}
    // A destination being added: "email" or "webhook", its fields, and secrets waiting for Save.
    property string adding:""
    property var destination:({})
    property var pendingSecrets:({})

    function call(name,payload){return host.action(name,payload || {})}
    function refresh(){const r=call("reports_list");if(r.ok)data=r.value;return r}
    function report(ok,text){failed=!ok;message=text}
    function labelOf(metric){const m=data.metrics.find(x=>x.id===metric);return m?m.label:metric}
    function nameOf(id){const s=data.systems.find(x=>x.id===id);return s?s.name:id}
    function blank(){return {id:"",name:"New report",systems:[],metrics:["cpu","memory","disk","load","uptime"],interval:300,period:null,thresholds:[],send_to:[],bands:[],processes:[],process_alerts:[]}}
    // ---- Colour ranges: the colours a measure's values are shown in, by level.
    readonly property var bandColours:["#6fbf73","#e0b050","#e0675a"]
    function bandOf(metric){return draft && draft.bands?draft.bands.find(b=>b.metric===metric) || null:null}
    function bandDefaults(metric){return metric==="load"?[1,2]:metric==="uptime"?[720,2160]:[60,85]}
    function setBand(metric,on){
        const d=copy(draft);d.bands=(d.bands || []).filter(b=>b.metric!==metric)
        if(on){const v=bandDefaults(metric);d.bands.push({metric:metric,warn:v[0],critical:v[1],colours:bandColours.slice()})}
        draft=d
    }
    function setBandValue(metric,field,value){const d=copy(draft);const b=d.bands.find(x=>x.metric===metric);if(b){b[field]=value;draft=d}}
    function setBandColour(metric,index,value){const d=copy(draft);const b=d.bands.find(x=>x.metric===metric);if(b){b.colours[index]=value;draft=d}}
    // The colour a value is shown in: its range's, or the text's when the measure has none.
    function colourOf(value,metric){
        const b=bandOf(metric)
        if(!b || value===undefined || value===null)return AppStyle.Theme.color("#d0d0d0")
        return AppStyle.Theme.color(value>=b.critical?b.colours[2]:value>=b.warn?b.colours[1]:b.colours[0])
    }
    function copy(value){return JSON.parse(JSON.stringify(value))}
    function select(id){
        if(id!==selectedId)historyView=null
        selectedId=id;needsMaster=false;report(true,"")
        const found=data.reports.find(r=>r.id===id)
        const d=found?copy(found):null
        if(d && !d.send_to)d.send_to=[]
        if(d && !d.bands)d.bands=[]
        if(d && !d.processes)d.processes=[]
        draft=d
        adding="";pendingSecrets={}
    }
    function newReport(){selectedId="";historyView=null;draft=blank();needsMaster=false;adding="";pendingSecrets={};report(true,"")}
    function startAdding(kind){adding=kind;destination=kind==="email"?{server:"",port:587,security:"starttls",from:"",to:"",user:"",secret:""}:{url:""}}
    function setDestination(field,value){const d=copy(destination);d[field]=value;destination=d}
    function addDestination(){
        const id="d"+Date.now().toString(36)+Math.floor(Math.random()*1e6).toString(36),d=copy(draft),secrets=copy(pendingSecrets)
        if(adding==="email"){
            const e=destination,user=e.user.trim()
            const entry={kind:"email",id:id,server:e.server.trim(),port:Number(e.port),security:e.security,from:e.from.trim(),to:e.to.split(/[,;\s]+/).filter(a=>a.length)}
            if(user.length){entry.user=user;secrets[id]=e.secret}
            d.send_to.push(entry)
        }else{
            const match=/^https?:\/\/([^\/:?#]+|\[[^\]]+\])/.exec(destination.url.trim())
            d.send_to.push({kind:"webhook",id:id,host:match?match[1].replace(/^\[|\]$/g,""):""});secrets[id]=destination.url.trim()
        }
        draft=d;pendingSecrets=secrets;adding="";report(true,"Save the report to send its alerts there.");return id
    }
    function removeDestination(index){const d=copy(draft),secrets=copy(pendingSecrets);delete secrets[d.send_to[index].id];d.send_to.splice(index,1);draft=d;pendingSecrets=secrets}
    function destinationLabel(d){
        if(d.kind==="webhook")return "Webhook at "+(d.host || "?")
        return "Email to "+d.to.join(", ")+" via "+d.server+":"+d.port+" ("+({starttls:"STARTTLS",tls:"TLS",none:"not encrypted"})[d.security]+(d.user?", signing in as "+d.user:"")+")"
    }
    function savedDestination(id){const r=data.reports.find(x=>x.id===selectedId);return !!r && (r.send_to || []).some(d=>d.id===id)}
    function testDestination(id){const r=call("reports_test_destination",{id:selectedId,destination:id});report(r.ok,r.ok?"Sending a test…":r.error);return r.ok}
    readonly property var sent:(data.deliveries || []).filter(x=>!!draft && x.report===draft.name).slice(-3).reverse()
    function change(field,value){const d=copy(draft);d[field]=value;draft=d}
    // The process names typed, one after another with commas between them.
    function setProcesses(text){change("processes",String(text).split(",").map(s=>s.trim()).filter(s=>s.length>0))}
    // What a poll says of the processes followed: how many run, their processor use and memory.
    function processText(p){
        if(!p.count)return p.name+" not running"
        const cpu=p.cpu_percent===null || p.cpu_percent===undefined?"":", "+Number(p.cpu_percent).toFixed(1)+" %"
        return p.name+" "+p.count+" running"+cpu+", "+(p.memory_kib/1024).toFixed(1)+" MiB"
    }
    // The systems a report polls, chosen in two lists: those it may poll on the left, those it polls
    // on the right, in the order chosen. Buttons, double-clicks and dragging move them across.
    property string systemFilter:""
    property var availablePicked:[]
    property var chosenPicked:[]
    function matches(s){const f=systemFilter.trim().toLowerCase();return !f.length || [s.name,s.host,s.folder].some(v=>String(v || "").toLowerCase().indexOf(f)>=0)}
    readonly property var availableSystems:draft?data.systems.filter(s=>!draft.systems.includes(s.id) && matches(s)):[]
    readonly property var chosenSystems:draft?draft.systems.map(id=>data.systems.find(s=>s.id===id) || {id:id,name:id,host:"",folder:"",missing:true}):[]
    function addSystems(ids){if(!draft || !ids.length)return;change("systems",draft.systems.concat(ids.filter(id=>!draft.systems.includes(id))));availablePicked=[]}
    function removeSystems(ids){if(!draft || !ids.length)return;change("systems",draft.systems.filter(id=>!ids.includes(id)));chosenPicked=[]}
    // A click chooses one; Ctrl adds or takes away one; Shift chooses a run, as in a file list.
    function pick(list,ids,id,modifiers){
        if(modifiers & Qt.ControlModifier)return list.includes(id)?list.filter(x=>x!==id):list.concat([id])
        if((modifiers & Qt.ShiftModifier) && list.length){const from=ids.indexOf(list[list.length-1]),to=ids.indexOf(id);if(from>=0 && to>=0)return ids.slice(Math.min(from,to),Math.max(from,to)+1)}
        return [id]
    }
    // Dragging rows from one list to the other.
    property bool dragging:false
    property var dragIds:[]
    property var dragFrom:null
    property var dragOver:null
    property var paneItems:[]
    function paneAt(point){for(const p of paneItems){const at=p.mapFromItem(p.area,point.x,point.y);if(at.x>=0 && at.y>=0 && at.x<p.width && at.y<p.height)return p}return null}
    function dropAt(point){
        const target=paneAt(point),ids=dragIds
        dragging=false;dragOver=null
        if(!target || target===dragFrom)return
        if(target.chosenSide)addSystems(ids);else removeSystems(ids)
    }
    function toggle(field,item,on){
        const list=draft[field].filter(x=>x!==item)
        if(on)list.push(item)
        change(field,list)
    }
    function setThreshold(index,field,value){const d=copy(draft);d.thresholds[index][field]=value;draft=d}
    function addThreshold(){const d=copy(draft);d.thresholds.push({metric:"disk",above:90,for_seconds:600});draft=d}
    function removeThreshold(index){const d=copy(draft);d.thresholds.splice(index,1);draft=d}
    // Alerts on the processes followed.
    readonly property var processConditions:[{id:"stops",label:"stops running"},{id:"processor_above",label:"processor % above"},{id:"memory_above",label:"memory (MiB) above"}]
    function setProcessAlert(index,field,value){const d=copy(draft);d.process_alerts=d.process_alerts || [];d.process_alerts[index][field]=value;draft=d}
    // Built field by field: Qt 6.4's qmlcachegen crashed on an object literal here.
    function newProcessAlert(name){const a={};a.name=name;a.when="stops";a.above=0;a.for_seconds=300;return a}
    function addProcessAlert(){const d=copy(draft);const list=(d.process_alerts || []).slice();list.push(newProcessAlert(d.processes[0]));d.process_alerts=list;draft=d}
    function removeProcessAlert(index){const d=copy(draft);d.process_alerts.splice(index,1);draft=d}
    // Polling while LinXTerm is closed, by a background program the person switches on.
    property bool backgroundPending:false
    property string backgroundPassword:""
    function setBackground(on,password){
        const r=call("reports_background",{on:on,password:password || ""})
        if(!r.ok){
            if(on && r.error.indexOf("Enter the master password")===0){backgroundPending=true;needsMaster=true}
            report(false,r.error);refresh();return false
        }
        backgroundPending=false;refresh()
        if(on && r.value.refused){report(false,"LinXTerm now polls scheduled reports while it is closed, until you sign out. "+r.value.refused);return true}
        report(true,on?"LinXTerm now polls scheduled reports while it is closed, in a background program started now and at each sign-in.":"The background program stops, and no longer starts at sign-in.")
        return true
    }
    function serviceText(){
        const s=data.service
        if(!data.background)return s?"The background program is stopping.":""
        if(!s)return data.autostart?"The background program is not running: it starts at the next sign-in.":"The background program is not running, and does not start at sign-in: switch this off and on again."
        if(s.state==="window")return "Background program running: it waits while this window is open."
        if(s.state==="master")return "Background program running: it waits for the master password to be remembered."
        return "Background program running: polling."
    }
    // What an alert says: the core's own words, or an older alert's measurement.
    function alertText(a){return a.text?a.text:labelOf(a.metric)+" "+shown(a.value,a.metric)+" above "+a.above}
    function save(){
        if(!draft)return false
        const r=call("reports_save",{report:draft,secrets:pendingSecrets})
        if(!r.ok){
            needsMaster=r.error.indexOf("Enter the master password")===0
            report(false,r.error);return false
        }
        needsMaster=false;pendingSecrets={};refresh();select(r.value.id)
        report(true,draft.period?"Saved. It runs on its schedule while LinXTerm is open"+(data.schedules_allowed?".":", once the master password has been entered."):"Saved. Run it when you want.")
        return true
    }
    // Kept only until the master password is checked, when the person chose to remember it.
    property string toRemember:""
    function unlock(password){
        const r=call("vault_unlock",{password:password})
        if(!r.ok){report(false,r.error);return false}
        toRemember=rememberMaster.checked?password:""
        backgroundPassword=backgroundPending?password:""
        unlocking=true;vaultPoll.start();return true
    }
    Timer {id:vaultPoll;interval:60;repeat:true
        onTriggered:{
            const r=reports.call("vault_poll")
            if(!r.ok){stop();reports.unlocking=false;reports.toRemember="";reports.report(false,r.error);return}
            if(r.value.busy)return
            stop();reports.unlocking=false;masterField.clear()
            if(reports.toRemember.length){const kept=reports.call("reports_remember_master",{remember:true,password:reports.toRemember});reports.toRemember="";if(!kept.ok){reports.report(false,kept.error);return}}
            if(reports.backgroundPending){const password=reports.backgroundPassword;reports.backgroundPassword="";reports.needsMaster=false;reports.setBackground(true,password);return}
            // Only waiting for the password, with nothing changed: the schedules may now run.
            if(r.value.result!==undefined){reports.refresh();if(reports.draft && reports.saved && JSON.stringify(reports.draft)===JSON.stringify(reports.data.reports.find(x=>x.id===reports.selectedId))){reports.needsMaster=false;reports.report(true,"Scheduled reports run now.")}else reports.save()}
        }
    }
    function remove(){
        const r=call("reports_delete",{id:selectedId})
        if(!r.ok){report(false,r.error);return false}
        refresh();selectedId="";draft=null;report(true,"Deleted.");return true
    }
    function runNow(){
        const length=runLengths[runLength].seconds
        const r=call("reports_run",{id:selectedId,for_seconds:length})
        if(!r.ok){report(false,r.error);return false}
        historyView=null
        refresh();report(true,length?"Polling every system each round, "+runLengths[runLength].label.toLowerCase()+"…":"Polling every system once…");return true
    }
    function stopRun(){
        const r=call("reports_stop",{id:selectedId})
        report(r.ok,r.ok?"Stopped: what was polled is kept in the history.":r.error);refresh();return r.ok
    }
    readonly property bool runningByHand:!!selectedId && !!data.runs[selectedId] && data.runs[selectedId].once
    function pause(on){const r=call("reports_pause",{paused:on});refresh();return r.ok}
    function exportText(format){const r=call("reports_export",{id:selectedId,format:format,file:historyView?historyView.file:""});if(!r.ok)report(false,r.error);return r.ok?r.value.text:null}
    // Runs chosen in the history, exported together.
    property bool exportChosen:false
    function exportManyText(format){const r=call("reports_export_many",{files:historyChosen,format:format});if(!r.ok)report(false,r.error);return r.ok?r.value.text:null}
    function exportTo(path){
        const text=exportChosen?exportManyText(exportFormat):exportText(exportFormat)
        if(text===null)return false
        const written=call("save_text",{path:path,text:text})
        report(written.ok,written.ok?"Exported to "+path:"Not exported: "+written.error)
        return written.ok
    }
    function chooseExport(format,chosen){exportChosen=chosen===true;exportFormat=format;exportDialog.nameFilters=[format.toUpperCase()+" files (*."+format+")"];exportDialog.defaultSuffix=format;exportDialog.open()}
    UiFileDialog {id:exportDialog;title:reports.exportChosen?"Export the chosen runs":"Export the report";fileMode:NativeDialogs.FileDialog.SaveFile
        onAccepted:reports.exportTo(reports.host.manager.local_file_path(selectedFile.toString()))}

    // A past run chosen from the history, or the running report, or else its last finished results.
    readonly property var run:!selectedId ? null : historyView ? Object.assign({finished:true,past:true},historyView) : data.runs[selectedId] ? data.runs[selectedId] : data.last && data.last[selectedId] ? Object.assign({finished:true},data.last[selectedId]) : null
    // What the results heading says.
    function runHeading(r){
        if(!r)return ""
        if(r.past)return "Past run ("+kindLabel(r.kind)+(r.rounds?", "+r.rounds+(r.rounds===1?" round":" rounds"):"")+"), "+r.from+" to "+r.to+" (UTC)"
        if(r.finished)return "Last results"+(r.rounds?" ("+r.rounds+(r.rounds===1?" round":" rounds")+")":"")+", "+r.from+" to "+r.to+" (UTC)"
        const round=r.round?"Round "+r.round:"Starting"
        if(r.once)return (r.until?"Running by hand until "+when(r.until):"Running one round by hand")+" · "+round+(r.until && r.next_round<r.until?", next at "+when(r.next_round):"")
        return "This period started "+when(r.period_from)+(r.period_end?", ends "+when(r.period_end):"")+" · "+round+", next at "+when(r.next_round)
    }
    readonly property bool saved:!!draft && draft.id.length>0
    // The newest poll of each system in the running report, for the table.
    function latest(system){return system.polls.length?system.polls[system.polls.length-1]:null}
    function shown(value,metric){
        if(value===undefined || value===null)return "–"
        return metric==="load"?value.toFixed(2):metric==="uptime"?value.toFixed(1)+" h":metric?value.toFixed(1)+" %":value.toFixed(1)
    }
    function when(seconds){return new Date(seconds*1000).toLocaleTimeString(Qt.locale(),Locale.ShortFormat)}
    Timer {interval:1000;repeat:true;running:reports.visible && !reports.unlocking;onTriggered:reports.refresh()}
    // Opened while scheduled reports wait for the master password, it asks for it at once.
    onOpened:{
        refresh();if(selectedId)select(selectedId);call("reports_alerts_seen")
        if(data.reports.some(r=>r.period) && !data.schedules_allowed && !data.unlocked && data.master_set){needsMaster=true;report(true,"Scheduled reports wait for the master password: enter it to let them run.")}
    }

    NativeDialogs.ColorDialog {
        id:bandColourChooser;title:"Choose a colour";property string metric:"";property int index:0
        onAccepted:{const c=selectedColor;reports.setBandColour(metric,index,"#"+[c.r,c.g,c.b].map(v=>Math.round(v*255).toString(16).padStart(2,"0")).join(""))}
    }
    // The grip at the bottom right corner. The window stays centred, so it grows on both sides.
    MouseArea {
        objectName:"ReportsResize";parent:reports.background;z:20;visible:!reports.maximized
        anchors.right:parent.right;anchors.bottom:parent.bottom;width:16;height:16
        cursorShape:Qt.SizeFDiagCursor;preventStealing:true
        property point start;property real startWidth;property real startHeight
        onPressed:function(mouse){start=mapToItem(null,mouse.x,mouse.y);startWidth=reports.width;startHeight=reports.height}
        onPositionChanged:function(mouse){if(!pressed)return;const at=mapToItem(null,mouse.x,mouse.y);reports.wanted_width=startWidth+2*(at.x-start.x);reports.wanted_height=startHeight+2*(at.y-start.y)}
        Canvas {anchors.fill:parent;onPaint:{const c=getContext("2d");c.reset();c.strokeStyle=String(AppStyle.Theme.color("#8a8a8a"));c.lineWidth=1;for(let i=4;i<=12;i+=4){c.beginPath();c.moveTo(width-i,height-2);c.lineTo(width-2,height-i);c.stroke()}}}
    }
    contentItem:RowLayout {
        spacing:10
        ColumnLayout {
            Layout.preferredWidth:220;Layout.fillHeight:true;spacing:6
            // A heading as tall as the tabs beside it, so that both columns start on one line.
            Rectangle {
                Layout.fillWidth:true;Layout.preferredHeight:reportTabs.height;color:AppStyle.Theme.color("#2f3b44");border.color:AppStyle.Theme.edge
                IconLabel {anchors.verticalCenter:parent.verticalCenter;anchors.left:parent.left;anchors.leftMargin:8;symbol:"document";text:"Reports"+(reports.data.reports.length?" ("+reports.data.reports.length+")":"");font.bold:true}
            }
            // The list is a panel of its own, tinted, so that it reads as the place reports are chosen.
            Rectangle {
                Layout.fillWidth:true;Layout.fillHeight:true;color:AppStyle.Theme.color("#1d2429");border.color:AppStyle.Theme.edge
                // A new report is listed, marked, until it is saved.
                Rectangle {
                    id:draftRow;objectName:"ReportDraftRow";visible:!!reports.draft && !reports.saved
                    anchors.left:parent.left;anchors.right:parent.right;anchors.top:parent.top;anchors.margins:1
                    height:visible?AppStyle.Density.rowHeight+8:0;color:AppStyle.Theme.rowHighlight
                    ColumnLayout {
                        anchors.fill:parent;anchors.leftMargin:7;spacing:0
                        PlainLabel {text:reports.draft?reports.draft.name:"";elide:Text.ElideRight;Layout.fillWidth:true}
                        PlainLabel {text:"Not saved yet";color:AppStyle.Theme.color("#c9b47a");font.pixelSize:AppStyle.Typography.px(10)}
                    }
                }
                PlainLabel {visible:!reports.data.reports.length && !draftRow.visible;anchors.left:parent.left;anchors.right:parent.right;anchors.top:parent.top;anchors.margins:8
                    wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9a9a9a");text:"No reports yet. New makes one."}
            ListView {
                id:reportList;objectName:"ReportList"
                anchors.left:parent.left;anchors.right:parent.right;anchors.bottom:parent.bottom;anchors.top:draftRow.bottom;anchors.margins:1;clip:true
                model:reports.data.reports
                ScrollBar.vertical:ScrollBar {}
                delegate:Rectangle {
                    required property var modelData
                    width:reportList.width;height:AppStyle.Density.rowHeight+8
                    color:modelData.id===reports.selectedId?AppStyle.Theme.rowHighlight:rowHover.hovered?AppStyle.Theme.color("#26313a"):"transparent"
                    HoverHandler {id:rowHover}
                    // The chosen report is marked at its left edge too.
                    Rectangle {visible:modelData.id===reports.selectedId;width:3;height:parent.height;color:AppStyle.Theme.color("#7cc4ef")}
                    ColumnLayout {
                        anchors.fill:parent;anchors.leftMargin:6;spacing:0
                        PlainLabel {text:modelData.name;elide:Text.ElideRight;Layout.fillWidth:true}
                        PlainLabel {text:(modelData.period?"Every "+Math.round(modelData.period/3600*10)/10+" h":"By hand")+" · "+modelData.systems.length+(modelData.systems.length===1?" system":" systems")+(reports.data.runs[modelData.id]?" · running":"");color:AppStyle.Theme.color("#9a9a9a");font.pixelSize:AppStyle.Typography.px(10)}
                    }
                    MouseArea {anchors.fill:parent;onClicked:reports.select(modelData.id)}
                }
            }
            }
            RowLayout {
                IconButton {objectName:"ReportNew";symbol:"add";text:"New";onClicked:reports.newReport()}
                IconButton {objectName:"ReportDelete";symbol:"delete";text:"Delete";enabled:reports.saved;onClicked:reports.remove()}
            }
            PlainLabel {
                Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9a9a9a");font.pixelSize:AppStyle.Typography.px(10)
                text:reports.data.paused?"Scheduled reports are paused.":reports.data.reports.some(r=>r.period)&&!reports.data.schedules_allowed?"Scheduled reports wait until the master password is entered.":reports.data.background?"Scheduled reports poll while LinXTerm is open, and in the background while it is closed.":"Reports poll only while LinXTerm is open."
            }
            UiCheckBox {
                objectName:"ReportBackground";Layout.fillWidth:true
                text:"Poll while LinXTerm is closed";checked:reports.data.background===true
                onToggled:{if(!reports.setBackground(checked,""))checked=Qt.binding(()=>reports.data.background===true)}
            }
            PlainLabel {
                objectName:"ReportBackgroundNote";Layout.fillWidth:true;Layout.leftMargin:24;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9a9a9a");font.pixelSize:AppStyle.Typography.px(10)
                text:"Needs a background program running: LinXTerm starts it now and whenever you sign in. It polls only scheduled reports, only while you are signed in, and needs the master password remembered on this computer."
            }
            PlainLabel {
                objectName:"ReportBackgroundStatus";visible:text.length>0;Layout.fillWidth:true;Layout.leftMargin:24;wrapMode:Text.WordWrap;font.pixelSize:AppStyle.Typography.px(10)
                color:reports.data.background && !reports.data.service?AppStyle.Theme.color("#c9b47a"):AppStyle.Theme.color("#9a9a9a")
                text:reports.serviceText()
            }
            IconButton {objectName:"ReportPause";symbol:reports.data.paused?"play":"pause";text:reports.data.paused?"Resume schedules":"Pause schedules";onClicked:reports.pause(!reports.data.paused)}
        }
        ColumnLayout {
            Layout.fillWidth:true;Layout.fillHeight:true;spacing:6
            TabBar {
                id:reportTabs
                Layout.fillWidth:true;currentIndex:reports.page;onCurrentIndexChanged:{reports.page=currentIndex;if(currentIndex===2)reports.loadHistory()}
                TabButton {text:"Report"}
                TabButton {objectName:"ReportAlertsTab";text:"Alerts ("+reports.data.alerts.length+")"}
                TabButton {objectName:"ReportHistoryTab";text:"History"}
            }
            PlainLabel {
                visible:reports.message.length>0;Layout.fillWidth:true;wrapMode:Text.WordWrap
                color:reports.failed?AppStyle.Theme.color("#f08a7a"):AppStyle.Theme.color("#c9b47a");text:reports.message
            }
            RowLayout {
                visible:reports.needsMaster;Layout.fillWidth:true
                PlainLabel {text:"Master password"}
                UiTextField {id:masterField;objectName:"ReportMaster";echoMode:TextInput.Password;Layout.fillWidth:true;onAccepted:reports.unlock(text)}
                IconButton {symbol:"key";text:reports.unlocking?"Checking…":"Enter and save";enabled:!reports.unlocking && masterField.text.length>0;onClicked:reports.unlock(masterField.text)}
            }
            UiCheckBox {
                id:rememberMaster;objectName:"ReportRememberMaster";visible:reports.needsMaster;Layout.fillWidth:true
                text:"Remember it on this computer, in "+(Qt.platform.os==="windows"?"Windows' Credential Manager":"the system's keyring")+", so that scheduled reports run at every start"
            }
            PlainLabel {
                visible:reports.needsMaster && rememberMaster.checked;Layout.fillWidth:true;Layout.leftMargin:28;wrapMode:Text.WordWrap;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#c9b47a")
                text:"Anyone signed in to this computer as you could then use your saved passwords without typing the master password. It only lets the reports run: the Passwords window still asks."
            }
            RowLayout {
                visible:!reports.needsMaster && reports.data.master_remembered===true;Layout.fillWidth:true
                PlainLabel {text:"The master password is remembered on this computer for scheduled reports.";color:AppStyle.Theme.color("#9a9a9a");font.pixelSize:AppStyle.Typography.px(10);Layout.fillWidth:true}
                UiToolButton {objectName:"ReportForgetMaster";text:"Forget it";font.pixelSize:AppStyle.Typography.px(10);onClicked:{const r=reports.call("reports_remember_master",{remember:false});reports.report(r.ok,r.ok?"Forgotten. Scheduled reports wait for the master password at the next start.":r.error);reports.refresh()}}
            }
            PlainLabel {visible:reports.page===0 && !reports.draft;Layout.fillWidth:true;Layout.fillHeight:true;wrapMode:Text.WordWrap
                text:"Choose a report, or make a new one: the saved SSH sessions to poll, what to measure, how often, and the alerts."}
            ScrollView {
                id:reportScroll
                visible:reports.page===0 && !!reports.draft;Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                contentWidth:availableWidth
                ColumnLayout {
                    width:parent.width-12;x:6;spacing:6
                    component Heading: PlainLabel {font.bold:true;Layout.topMargin:6}
                    Heading {text:"Report";Layout.topMargin:2}
                    RowLayout {
                        Layout.fillWidth:true;Layout.leftMargin:14
                        PlainLabel {text:"Name"}
                        UiTextField {objectName:"ReportName";Layout.fillWidth:true;text:reports.draft?reports.draft.name:"";onTextEdited:reports.change("name",text)}
                    }
                    Heading {text:"Systems"}
                    PlainLabel {Layout.fillWidth:true;Layout.leftMargin:14;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9a9a9a");font.pixelSize:AppStyle.Typography.px(10);text:"Saved SSH and SFTP sessions, signing in with their saved passwords or keys."}
                    RowLayout {
                        id:systemPanes;objectName:"ReportSystemPanes"
                        Layout.fillWidth:true;Layout.leftMargin:14;Layout.preferredHeight:230;spacing:6
                        visible:reports.data.systems.length>0
                        component SystemList: Rectangle {
                            id:pane
                            property alias list:listView
                            property var rows:[]
                            property var picked:[]
                            property string emptyText:""
                            property bool chosenSide:false
                            // The dialog, the dragged name and the row of panes: an inline component sees none of the file's ids.
                            property var host
                            property var ghost
                            property var area
                            signal clickedRow(string id,int modifiers)
                            signal doubleClickedRow(string id)
                            Layout.fillWidth:true;Layout.fillHeight:true
                            color:AppStyle.Theme.color("#1b1b1b");border.color:drop.containsDrag || pane.host.dragOver===pane?AppStyle.Theme.color("#6387a0"):AppStyle.Theme.color("#3a3a3a");radius:2
                            ListView {
                                id:listView;anchors.fill:parent;anchors.margins:2;clip:true;model:pane.rows
                                ScrollBar.vertical:ScrollBar {}
                                delegate:ItemDelegate {
                                    id:row;required property var modelData;required property int index;Accessible.name:AppStyle.Typography.textsIn(contentItem)
                                    width:listView.width;height:AppStyle.Density.rowHeight;padding:0;leftPadding:6
                                    readonly property bool chosen:pane.picked.includes(modelData.id)
                                    background:Rectangle {color:row.chosen?AppStyle.Theme.color("#354756"):row.hovered?AppStyle.Theme.color("#252a2e"):"transparent"}
                                    contentItem:RowLayout {
                                        spacing:6
                                        PlainLabel {text:(pane.chosenSide?(row.index+1)+". ":"")+row.modelData.name;font.pixelSize:AppStyle.Typography.px(11);elide:Text.ElideRight;Layout.fillWidth:true;color:row.modelData.missing?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#e2e6e9")}
                                        PlainLabel {text:row.modelData.missing?"removed":[row.modelData.folder,row.modelData.host].filter(v=>v && v.length).join(" · ");font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#8f9aa3");elide:Text.ElideLeft;Layout.maximumWidth:listView.width*0.5;Layout.rightMargin:4}
                                    }
                                    MouseArea {
                                        anchors.fill:parent
                                        property point start
                                        onPressed:function(mouse){start=Qt.point(mouse.x,mouse.y)}
                                        onClicked:function(mouse){pane.clickedRow(row.modelData.id,mouse.modifiers)}
                                        onDoubleClicked:pane.doubleClickedRow(row.modelData.id)
                                        onPositionChanged:function(mouse){
                                            if(!pressed)return
                                            if(!pane.host.dragging && Math.abs(mouse.x-start.x)+Math.abs(mouse.y-start.y)>8){
                                                // What is dragged: the rows chosen, or this one if it is not among them.
                                                pane.host.dragIds=pane.picked.includes(row.modelData.id)?pane.picked.slice():[row.modelData.id]
                                                pane.host.dragFrom=pane;pane.host.dragging=true;pane.ghost.text=pane.host.dragIds.length>1?pane.host.dragIds.length+" systems":row.modelData.name
                                            }
                                            if(pane.host.dragging){const p=mapToItem(pane.area,mouse.x,mouse.y);pane.ghost.x=p.x+12;pane.ghost.y=p.y+4;pane.host.dragOver=pane.host.paneAt(p)}
                                        }
                                        onReleased:function(mouse){if(pane.host.dragging)pane.host.dropAt(mapToItem(pane.area,mouse.x,mouse.y))}
                                        onCanceled:{pane.host.dragging=false;pane.host.dragOver=null}
                                    }
                                }
                            }
                            DropArea {id:drop;anchors.fill:parent}
                            PlainLabel {anchors.centerIn:parent;visible:!pane.rows.length;text:pane.emptyText;color:AppStyle.Theme.color("#8f9aa3");font.pixelSize:AppStyle.Typography.px(11)}
                        }
                        // The two lists share the width equally, whatever their contents ask for.
                        ColumnLayout {
                            Layout.fillWidth:true;Layout.preferredWidth:1;Layout.fillHeight:true;spacing:4
                            RowLayout {
                                PlainLabel {text:"Available";font.pixelSize:AppStyle.Typography.px(11)}
                                UiTextField {objectName:"ReportSystemFilter";Layout.fillWidth:true;Layout.minimumWidth:60;implicitWidth:120;implicitHeight:AppStyle.Density.height;placeholderText:"Filter by name, folder or host";text:reports.systemFilter;onTextEdited:reports.systemFilter=text}
                            }
                            SystemList {
                                id:availablePane;objectName:"ReportAvailableSystems";host:reports;ghost:dragGhost;area:systemPanes
                                rows:reports.availableSystems;picked:reports.availablePicked
                                emptyText:reports.systemFilter.length?"None matches the filter.":"Every system is polled."
                                onClickedRow:function(id,modifiers){reports.availablePicked=reports.pick(reports.availablePicked,reports.availableSystems.map(s=>s.id),id,modifiers)}
                                onDoubleClickedRow:function(id){reports.addSystems([id])}
                            }
                        }
                        ColumnLayout {
                            Layout.alignment:Qt.AlignVCenter;spacing:4
                            IconButton {objectName:"ReportAddSystems";text:"Add ›";enabled:reports.availablePicked.length>0;onClicked:reports.addSystems(reports.availablePicked)
                                ToolTip.visible:hovered;ToolTip.delay:800;ToolTip.text:"Poll the systems chosen on the left"}
                            IconButton {objectName:"ReportAddAllSystems";text:"Add all »";enabled:reports.availableSystems.length>0;onClicked:reports.addSystems(reports.availableSystems.map(s=>s.id))
                                ToolTip.visible:hovered;ToolTip.delay:800;ToolTip.text:"Poll every system listed on the left"}
                            IconButton {objectName:"ReportRemoveSystems";text:"‹ Remove";enabled:reports.chosenPicked.length>0;onClicked:reports.removeSystems(reports.chosenPicked)}
                            IconButton {objectName:"ReportRemoveAllSystems";text:"« Remove all";enabled:reports.chosenSystems.length>0;onClicked:reports.removeSystems(reports.chosenSystems.map(s=>s.id))}
                        }
                        ColumnLayout {
                            Layout.fillWidth:true;Layout.preferredWidth:1;Layout.fillHeight:true;spacing:4
                            PlainLabel {text:"Polled ("+reports.chosenSystems.length+" of "+reports.data.systems.length+")";font.pixelSize:AppStyle.Typography.px(11);Layout.preferredHeight:AppStyle.Density.height;verticalAlignment:Text.AlignVCenter}
                            SystemList {
                                id:chosenPane;objectName:"ReportChosenSystems";chosenSide:true;host:reports;ghost:dragGhost;area:systemPanes
                                rows:reports.chosenSystems;picked:reports.chosenPicked
                                emptyText:"Add systems from the left, or drag them here."
                                onClickedRow:function(id,modifiers){reports.chosenPicked=reports.pick(reports.chosenPicked,reports.chosenSystems.map(s=>s.id),id,modifiers)}
                                onDoubleClickedRow:function(id){reports.removeSystems([id])}
                            }
                        }
                        Component.onCompleted:reports.paneItems=[availablePane,chosenPane]
                        // The name of what is dragged, under the pointer.
                        Rectangle {
                            id:dragGhost;property alias text:ghostLabel.text
                            parent:systemPanes;visible:reports.dragging;z:10
                            width:ghostLabel.implicitWidth+16;height:AppStyle.Density.rowHeight;radius:3
                            color:AppStyle.Theme.color("#354756");border.color:AppStyle.Theme.color("#6387a0");opacity:0.9
                            PlainLabel {id:ghostLabel;anchors.centerIn:parent;font.pixelSize:AppStyle.Typography.px(11)}
                        }
                    }
                    PlainLabel {visible:!reports.data.systems.length;Layout.leftMargin:14;text:"No saved SSH sessions yet.";color:AppStyle.Theme.color("#9a9a9a")}
                    Heading {text:"Measure"}
                    Flow {
                        Layout.fillWidth:true;Layout.leftMargin:14;spacing:4
                        Repeater {
                            model:reports.data.metrics
                            UiCheckBox {required property var modelData;text:modelData.label;checked:!!reports.draft && reports.draft.metrics.includes(modelData.id);onToggled:reports.toggle("metrics",modelData.id,checked)}
                        }
                    }
                    RowLayout {
                        Layout.fillWidth:true;Layout.leftMargin:14;spacing:6
                        PlainLabel {text:"Follow processes"}
                        UiTextField {objectName:"ReportProcesses";Layout.fillWidth:true;placeholderText:"Names as the system lists them, with commas between: nginx, postgres, sqlservr"
                            text:reports.draft && reports.draft.processes?reports.draft.processes.join(", "):"";onEditingFinished:reports.setProcesses(text)}
                    }
                    PlainLabel {Layout.fillWidth:true;Layout.leftMargin:14;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9a9a9a");font.pixelSize:AppStyle.Typography.px(10)
                        text:"Up to 10. Each poll adds up every process of each name: how many run, their processor use and their memory. Letter case, and Windows' .exe, do not matter."}
                    Heading {text:"Colour ranges"}
                    PlainLabel {Layout.fillWidth:true;Layout.leftMargin:14;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9a9a9a");font.pixelSize:AppStyle.Typography.px(10);text:"Values are shown in the first colour below the warning level, the second from it, and the third from the critical level, in the results and behind the chart. Click a colour to change it."}
                    Repeater {
                        model:reports.draft?reports.draft.metrics:[]
                        RowLayout {
                            required property string modelData
                            readonly property var band:reports.bandOf(modelData)
                            Layout.leftMargin:14;spacing:6
                            UiCheckBox {objectName:"ReportBand-"+parent.modelData;text:reports.labelOf(parent.modelData);Layout.preferredWidth:150;checked:!!parent.band;onToggled:reports.setBand(parent.modelData,checked)}
                            PlainLabel {visible:!!parent.band;text:"warning from"}
                            UiTextField {visible:!!parent.band;Layout.preferredWidth:60;text:parent.band?String(parent.band.warn):"";onEditingFinished:reports.setBandValue(parent.modelData,"warn",Number(text))
                                validator:DoubleValidator{bottom:0}}
                            PlainLabel {visible:!!parent.band;text:"critical from"}
                            UiTextField {visible:!!parent.band;Layout.preferredWidth:60;text:parent.band?String(parent.band.critical):"";onEditingFinished:reports.setBandValue(parent.modelData,"critical",Number(text))
                                validator:DoubleValidator{bottom:0}}
                            Repeater {
                                model:parent.band?parent.band.colours:[]
                                Rectangle {
                                    required property string modelData
                                    required property int index
                                    width:20;height:20;radius:4;color:modelData;border.color:AppStyle.Theme.edge
                                    ToolTip.visible:swatchHover.hovered;ToolTip.text:["Below the warning level","From the warning level","From the critical level"][index]
                                    HoverHandler {id:swatchHover}
                                    MouseArea {anchors.fill:parent;onClicked:{bandColourChooser.metric=parent.parent.modelData;bandColourChooser.index=parent.index;bandColourChooser.selectedColor=parent.modelData;bandColourChooser.open()}}
                                }
                            }
                        }
                    }
                    Heading {text:"When"}
                    RowLayout {
                        Layout.leftMargin:14
                        PlainLabel {text:"Poll every system every"}
                        UiSpinBox {objectName:"ReportInterval";from:1;to:1440;editable:true;value:reports.draft?Math.round(reports.draft.interval/60):5;onValueModified:reports.change("interval",value*60)}
                        PlainLabel {text:"minutes: each round polls them all"}
                    }
                    RowLayout {
                        Layout.leftMargin:14
                        PlainLabel {text:"Try a system that does not answer again"}
                        UiSpinBox {objectName:"ReportRetries";from:0;to:10;editable:true;value:reports.draft?reports.draft.retries ?? 2:2;onValueModified:reports.change("retries",value)}
                        PlainLabel {text:"times,"}
                        UiSpinBox {objectName:"ReportRetryDelay";enabled:!!reports.draft && (reports.draft.retries ?? 2)>0;from:1;to:600;editable:true;value:reports.draft?reports.draft.retry_delay ?? 10:10;onValueModified:reports.change("retry_delay",value)}
                        PlainLabel {text:"seconds apart. A refused sign-in is not tried again."}
                    }
                    RowLayout {
                        Layout.leftMargin:14
                        UiCheckBox {objectName:"ReportScheduled";text:"On a schedule: a report every";checked:!!reports.draft && !!reports.draft.period;onToggled:reports.change("period",checked?3600:null)}
                        UiSpinBox {enabled:!!reports.draft && !!reports.draft.period;from:1;to:168;editable:true;value:reports.draft && reports.draft.period?Math.round(reports.draft.period/3600):1;onValueModified:reports.change("period",value*3600)}
                        PlainLabel {text:"hours"}
                    }
                    Heading {text:"Alerts"}
                    Repeater {
                        model:reports.draft?reports.draft.thresholds:[]
                        RowLayout {
                            required property var modelData
                            required property int index
                            Layout.leftMargin:14
                            UiComboBox {model:reports.data.metrics;textRole:"label";currentIndex:Math.max(0,reports.data.metrics.findIndex(m=>m.id===modelData.metric));onActivated:function(i){reports.setThreshold(index,"metric",reports.data.metrics[i].id)}}
                            PlainLabel {text:"above"}
                            UiTextField {Layout.preferredWidth:70;text:String(modelData.above);onEditingFinished:reports.setThreshold(index,"above",Number(text))
                                validator:DoubleValidator{bottom:0}}
                            PlainLabel {text:"for"}
                            UiSpinBox {from:0;to:1440;editable:true;value:Math.round(modelData.for_seconds/60);onValueModified:reports.setThreshold(index,"for_seconds",value*60)}
                            PlainLabel {text:"minutes"}
                            IconButton {symbol:"delete";text:"Remove";onClicked:reports.removeThreshold(index)}
                        }
                    }
                    IconButton {Layout.leftMargin:14;objectName:"ReportAddAlert";symbol:"add";text:"Add an alert";onClicked:reports.addThreshold()}
                    Repeater {
                        model:reports.draft?(reports.draft.process_alerts || []):[]
                        RowLayout {
                            required property var modelData
                            required property int index
                            Layout.leftMargin:14
                            PlainLabel {text:"Process"}
                            UiComboBox {Layout.preferredWidth:150;model:reports.draft?reports.draft.processes:[];currentIndex:Math.max(0,model.indexOf(modelData.name));onActivated:function(i){reports.setProcessAlert(index,"name",reports.draft.processes[i])}}
                            UiComboBox {model:reports.processConditions;textRole:"label";currentIndex:Math.max(0,reports.processConditions.findIndex(c=>c.id===modelData.when));onActivated:function(i){reports.setProcessAlert(index,"when",reports.processConditions[i].id)}}
                            UiTextField {Layout.preferredWidth:70;visible:modelData.when!=="stops";text:String(modelData.above);onEditingFinished:reports.setProcessAlert(index,"above",Number(text))
                                validator:DoubleValidator{bottom:0}}
                            PlainLabel {text:"for"}
                            UiSpinBox {from:0;to:1440;editable:true;value:Math.round(modelData.for_seconds/60);onValueModified:reports.setProcessAlert(index,"for_seconds",value*60)}
                            PlainLabel {text:"minutes"}
                            IconButton {symbol:"delete";text:"Remove";onClicked:reports.removeProcessAlert(index)}
                        }
                    }
                    IconButton {Layout.leftMargin:14;objectName:"ReportAddProcessAlert";symbol:"add";text:"Add an alert on a process";visible:!!reports.draft && reports.draft.processes.length>0;onClicked:reports.addProcessAlert()}
                    Heading {text:"Send alerts to"}
                    PlainLabel {Layout.fillWidth:true;Layout.leftMargin:14;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9a9a9a");font.pixelSize:AppStyle.Typography.px(10)
                        text:"Besides the Alerts list: by email, or as JSON to a webhook. Adding or changing a destination asks for the master password. The mail account's password and the webhook's address stay in the system's credential store."}
                    Repeater {
                        model:reports.draft?reports.draft.send_to:[]
                        RowLayout {
                            required property var modelData
                            required property int index
                            Layout.fillWidth:true;Layout.leftMargin:14
                            IconLabel {symbol:modelData.kind==="email"?"document":"globe";text:reports.destinationLabel(modelData);Layout.fillWidth:true;elide:Text.ElideRight}
                            IconButton {symbol:"play";text:"Send a test";enabled:reports.savedDestination(modelData.id);onClicked:reports.testDestination(modelData.id)}
                            IconButton {symbol:"delete";text:"Remove";onClicked:reports.removeDestination(index)}
                        }
                    }
                    RowLayout {
                        visible:!reports.adding.length;Layout.leftMargin:14
                        IconButton {objectName:"ReportAddEmail";symbol:"add";text:"Email…";enabled:!!reports.draft && reports.draft.send_to.length<5;onClicked:reports.startAdding("email")}
                        IconButton {objectName:"ReportAddWebhook";symbol:"add";text:"Webhook…";enabled:!!reports.draft && reports.draft.send_to.length<5;onClicked:reports.startAdding("webhook")}
                    }
                    GridLayout {
                        visible:reports.adding==="email";columns:4;columnSpacing:6;rowSpacing:4;Layout.fillWidth:true;Layout.leftMargin:14
                        PlainLabel {text:"Mail server"}
                        UiTextField {objectName:"ReportEmailServer";Layout.fillWidth:true;text:reports.destination.server || "";onTextEdited:reports.setDestination("server",text)}
                        PlainLabel {text:"Port"}
                        UiSpinBox {from:1;to:65535;editable:true;value:reports.destination.port || 587;onValueModified:reports.setDestination("port",value)}
                        PlainLabel {text:"Security"}
                        UiComboBox {Layout.columnSpan:3;model:["STARTTLS","TLS from the start","None (a server on this computer only)"];currentIndex:["starttls","tls","none"].indexOf(reports.destination.security || "starttls")
                            onActivated:function(i){reports.setDestination("security",["starttls","tls","none"][i]);reports.setDestination("port",[587,465,25][i])}}
                        PlainLabel {text:"From"}
                        UiTextField {objectName:"ReportEmailFrom";Layout.fillWidth:true;placeholderText:"linxterm@example.com";text:reports.destination.from || "";onTextEdited:reports.setDestination("from",text)}
                        PlainLabel {text:"To"}
                        UiTextField {objectName:"ReportEmailTo";Layout.fillWidth:true;placeholderText:"addresses, separated by commas";text:reports.destination.to || "";onTextEdited:reports.setDestination("to",text)}
                        PlainLabel {text:"Account"}
                        UiTextField {objectName:"ReportEmailUser";Layout.fillWidth:true;placeholderText:"none, to send without signing in";text:reports.destination.user || "";onTextEdited:reports.setDestination("user",text)}
                        PlainLabel {text:"Password"}
                        UiTextField {objectName:"ReportEmailPassword";Layout.fillWidth:true;echoMode:TextInput.Password;enabled:(reports.destination.user || "").trim().length>0;text:reports.destination.secret || "";onTextEdited:reports.setDestination("secret",text)}
                    }
                    RowLayout {
                        visible:reports.adding==="webhook";Layout.fillWidth:true;Layout.leftMargin:14
                        PlainLabel {text:"Address"}
                        UiTextField {objectName:"ReportWebhookUrl";Layout.fillWidth:true;placeholderText:"https://…";echoMode:TextInput.PasswordEchoOnEdit;text:reports.destination.url || "";onTextEdited:reports.setDestination("url",text)}
                    }
                    RowLayout {
                        visible:reports.adding.length>0;Layout.leftMargin:14
                        IconButton {objectName:"ReportAddDestination";symbol:"accept";text:"Add";onClicked:reports.addDestination()}
                        IconButton {symbol:"cancel";text:"Cancel";onClicked:reports.adding=""}
                    }
                    Repeater {
                        model:reports.sent
                        PlainLabel {required property var modelData;Layout.fillWidth:true;Layout.leftMargin:14;wrapMode:Text.WordWrap;font.pixelSize:AppStyle.Typography.px(10)
                            color:modelData.problem?AppStyle.Theme.color("#f08a7a"):AppStyle.Theme.color("#9ac09a")
                            text:reports.when(modelData.at)+"  "+(modelData.test?"Test":modelData.alerts+(modelData.alerts===1?" alert":" alerts"))+" · "+modelData.destination+": "+(modelData.problem || "sent")}
                    }
                    Rectangle {Layout.fillWidth:true;Layout.topMargin:6;Layout.preferredHeight:1;color:AppStyle.Theme.edge}
                    RowLayout {
                        IconButton {objectName:"ReportSave";symbol:"save";text:"Save";onClicked:reports.save()}
                        IconButton {objectName:"ReportRun";symbol:"play";text:"Run now";visible:!reports.runningByHand;enabled:reports.saved;onClicked:reports.runNow()}
                        UiComboBox {objectName:"ReportRunFor";visible:!reports.runningByHand;enabled:reports.saved;model:reports.runLengths;textRole:"label";currentIndex:reports.runLength;onActivated:function(i){reports.runLength=i}}
                        IconButton {objectName:"ReportStop";symbol:"stop";text:"Stop";visible:reports.runningByHand;onClicked:reports.stopRun()}
                        IconButton {symbol:"export";text:"CSV…";enabled:reports.saved;onClicked:reports.chooseExport("csv")}
                        IconButton {symbol:"export";text:"JSON…";enabled:reports.saved;onClicked:reports.chooseExport("json")}
                        IconButton {symbol:"export";text:"HTML…";enabled:reports.saved;onClicked:reports.chooseExport("html")}
                    }
                    RowLayout {
                        id:runHeadingRow
                        visible:!!reports.run;Layout.fillWidth:true
                        PlainLabel {objectName:"ReportRunHeading";text:reports.runHeading(reports.run);font.bold:true;Layout.fillWidth:true;wrapMode:Text.WordWrap}
                        UiToolButton {objectName:"ReportBackToLatest";visible:!!reports.historyView;text:"Back to the latest";onClicked:reports.historyView=null}
                    }
                    Repeater {
                        model:reports.run?reports.run.systems:[]
                        RowLayout {
                            required property var modelData
                            readonly property var poll:reports.latest(modelData)
                            Layout.fillWidth:true;spacing:10
                            PlainLabel {text:modelData.name;Layout.preferredWidth:160;elide:Text.ElideRight}
                            Flow {
                                visible:!modelData.retry_at && !!parent.poll && !parent.poll.problem && !(modelData.busy && !parent.poll)
                                Layout.fillWidth:true;spacing:12
                                Repeater {
                                    model:parent.visible && reports.draft?reports.draft.metrics:[]
                                    PlainLabel {required property string modelData;readonly property var poll:parent.parent.poll
                                        text:reports.labelOf(modelData)+" "+reports.shown(poll?poll.values[modelData]:null,modelData);color:reports.colourOf(poll?poll.values[modelData]:null,modelData)}
                                }
                                Repeater {
                                    model:parent.visible && parent.parent.poll && parent.parent.poll.processes?parent.parent.poll.processes:[]
                                    PlainLabel {required property var modelData;objectName:"ReportProcess";text:reports.processText(modelData);color:modelData.count?AppStyle.Theme.color("#d0d0d0"):AppStyle.Theme.color("#f0b27a")}
                                }
                                PlainLabel {text:parent.parent.poll?"("+reports.when(parent.parent.poll.at)+")":"";color:AppStyle.Theme.color("#9a9a9a")}
                            }
                            PlainLabel {
                                visible:!(!modelData.retry_at && !!parent.poll && !parent.poll.problem && !(modelData.busy && !parent.poll))
                                Layout.fillWidth:true;wrapMode:Text.WordWrap
                                readonly property var poll:reports.latest(modelData)
                                color:poll && poll.problem?AppStyle.Theme.color("#f0b27a"):AppStyle.Theme.color("#d0d0d0")
                                text:modelData.retry_at?"No answer yet: trying again":modelData.busy && !poll?"Polling…":!poll?(modelData.waiting?"Waiting for room in this round":"Waiting for its turn"):poll.problem?poll.problem:(reports.draft?reports.draft.metrics:[]).map(m=>reports.labelOf(m)+" "+reports.shown(poll.values[m],m)).join("   ")+"   ("+reports.when(poll.at)+")"
                            }
                        }
                    }
                    RowLayout {
                        visible:!!reports.run
                        UiComboBox {objectName:"ReportResultsView";model:["Chart","Table by round"];currentIndex:reports.resultsView==="table"?1:0;onActivated:function(i){reports.resultsView=i===1?"table":"chart"}}
                        PlainLabel {text:"of"}
                        UiComboBox {objectName:"ReportResultsMetric";model:reports.data.metrics.filter(m=>reports.draft && reports.draft.metrics.includes(m.id));textRole:"label";currentIndex:Math.max(0,model.findIndex(m=>m.id===reports.chartMetric));onActivated:function(i){reports.chartMetric=model[i].id}}
                    }
                    // The table: a row for each round, a column for each system.
                    ListView {
                        id:roundTable;objectName:"ReportRoundTable"
                        visible:!!reports.run && reports.resultsView==="table";Layout.fillWidth:true
                        Layout.preferredHeight:Math.max(220,reports.height*0.36);clip:true
                        readonly property int cellWidth:120
                        contentWidth:Math.max(width,150+cellWidth*(reports.run && reports.run.systems?reports.run.systems.length:0))
                        flickableDirection:Flickable.AutoFlickDirection;boundsBehavior:Flickable.StopAtBounds
                        model:visible?reports.roundRows(reports.run,reports.chartMetric):[]
                        ScrollBar.vertical:ScrollBar {}
                        ScrollBar.horizontal:ScrollBar {}
                        headerPositioning:ListView.OverlayHeader
                        header:Rectangle {
                            z:2;width:roundTable.contentWidth;height:AppStyle.Density.rowHeight+6;color:AppStyle.Theme.color("#2a2f33")
                            Row {
                                anchors.verticalCenter:parent.verticalCenter;x:6
                                PlainLabel {width:150;text:"Round";font.bold:true}
                                Repeater {model:reports.run && reports.run.systems?reports.run.systems:[];PlainLabel {required property var modelData;width:roundTable.cellWidth;text:modelData.name;font.bold:true;elide:Text.ElideRight}}
                            }
                        }
                        delegate:Rectangle {
                            required property var modelData
                            required property int index
                            width:roundTable.contentWidth;height:AppStyle.Density.rowHeight+4
                            color:index%2?AppStyle.Theme.color("#222222"):"transparent"
                            Row {
                                anchors.verticalCenter:parent.verticalCenter;x:6
                                PlainLabel {width:150;text:modelData.round+"  ·  "+reports.when(modelData.at);color:AppStyle.Theme.color("#9a9a9a")}
                                Repeater {
                                    model:modelData.cells
                                    PlainLabel {
                                        required property var modelData
                                        width:roundTable.cellWidth;elide:Text.ElideRight
                                        text:!modelData?"–":modelData.problem?"! "+modelData.problem:reports.shown(modelData.value,reports.chartMetric)
                                        color:!modelData?AppStyle.Theme.color("#9a9a9a"):modelData.problem?AppStyle.Theme.color("#f0b27a"):reports.colourOf(modelData.value,reports.chartMetric)
                                        ToolTip.visible:!!modelData && !!modelData.problem && cellHover.hovered;ToolTip.text:modelData && modelData.problem?modelData.problem:""
                                        HoverHandler {id:cellHover}
                                    }
                                }
                            }
                        }
                    }
                    Item {
                        id:chartArea;visible:!!reports.run && reports.resultsView==="chart";Layout.fillWidth:true
                        Layout.preferredHeight:Math.max(220,reports.height*0.36)
                        Canvas {
                        id:chart;objectName:"ReportChart";anchors.fill:parent
                        property var source:reports.run
                        // What the hover readout needs: where the lines were drawn.
                        property var plot:null
                        property real hoverX:-1
                        readonly property int labelWidth:40
                        onSourceChanged:requestPaint()
                        onWidthChanged:requestPaint()
                        onHeightChanged:requestPaint()
                        onHoverXChanged:requestPaint()
                        Connections {target:reports;function onChartMetricChanged(){chart.requestPaint()}function onDraftChanged(){chart.requestPaint()}}
                        onPaint:{
                            const ctx=getContext("2d");ctx.reset()
                            ctx.fillStyle=String(AppStyle.Theme.color("#1c1c1c"));ctx.fillRect(0,0,width,height)
                            plot=null
                            if(!source)return
                            const colours=["#5f8fb0","#d0a05a","#7ab07a","#c07ab0","#b07a5a","#7ab0b0"]
                            const m=reports.chartMetric,percent=["cpu","memory","disk"].includes(m)
                            const all=[].concat(...source.systems.map(s=>s.polls.filter(p=>p.values[m]!==undefined)))
                            const band=reports.bandOf(m)
                            const first=all.length?Math.min(...all.map(p=>p.at)):0,last=all.length?Math.max(...all.map(p=>p.at),first+1):1
                            let top=percent?100:Math.max(0,...all.map(p=>p.values[m]))*1.1 || 1
                            if(band && !percent)top=Math.max(top,band.critical*1.15)
                            const x0=labelWidth,x1=width-8,y0=8,y1=height-18
                            const yOf=v=>y1-(v/top)*(y1-y0),xOf=t=>x0+(t-first)/(last-first)*(x1-x0)
                            // The colour ranges behind the lines.
                            if(band){
                                const edges=[0,band.warn,band.critical,top]
                                for(let i=0;i<3;i++){
                                    const lo=Math.min(edges[i],top),hi=Math.min(edges[i+1],top)
                                    if(hi<=lo)continue
                                    ctx.globalAlpha=0.13;ctx.fillStyle=band.colours[i];ctx.fillRect(x0,yOf(hi),x1-x0,yOf(lo)-yOf(hi));ctx.globalAlpha=1
                                }
                            }
                            // Level lines: 25, 50, 75 and 100 %, or quarters of the highest value.
                            ctx.font="10px sans-serif";ctx.lineWidth=1
                            for(let q=1;q<=4;q++){
                                const v=top*q/4,y=yOf(v)
                                ctx.strokeStyle=String(AppStyle.Theme.color(q===4?"#555555":"#3a3a3a"));ctx.setLineDash(q===4?[]:[3,4])
                                ctx.beginPath();ctx.moveTo(x0,y);ctx.lineTo(x1,y);ctx.stroke()
                                ctx.fillStyle=String(AppStyle.Theme.color("#9a9a9a"));ctx.fillText(percent?Math.round(v)+"%":(m==="load"?v.toFixed(2):v.toFixed(1)),4,y+4)
                            }
                            ctx.setLineDash([])
                            ctx.strokeStyle=String(AppStyle.Theme.color("#555555"));ctx.beginPath();ctx.moveTo(x0,y1);ctx.lineTo(x1,y1);ctx.stroke()
                            if(!all.length)return
                            ctx.fillStyle=String(AppStyle.Theme.color("#9a9a9a"))
                            ctx.fillText(reports.when(first),x0,height-4);const end=reports.when(last);ctx.fillText(end,x1-ctx.measureText(end).width,height-4)
                            source.systems.forEach((s,i)=>{
                                const points=s.polls.filter(p=>p.values[m]!==undefined)
                                ctx.strokeStyle=colours[i%colours.length];ctx.lineWidth=2;ctx.beginPath()
                                points.forEach((p,j)=>{const x=xOf(p.at),y=yOf(p.values[m]);if(j)ctx.lineTo(x,y);else ctx.moveTo(x,y)})
                                ctx.stroke()
                                ctx.fillStyle=colours[i%colours.length];ctx.fillText(s.name,x0+6,y0+12+i*14)
                            })
                            plot={first:first,last:last,x0:x0,x1:x1,colours:colours}
                            // The hover readout's line, at the poll nearest the pointer.
                            if(hoverX>=x0 && hoverX<=x1){
                                const t=first+(hoverX-x0)/(x1-x0)*(last-first)
                                const near=all.reduce((n,p)=>Math.abs(p.at-t)<Math.abs(n.at-t)?p:n,all[0])
                                const x=xOf(near.at)
                                ctx.strokeStyle=String(AppStyle.Theme.color("#cfcfcf"));ctx.setLineDash([2,3]);ctx.beginPath();ctx.moveTo(x,y0);ctx.lineTo(x,y1);ctx.stroke();ctx.setLineDash([])
                                source.systems.forEach((s,i)=>{
                                    const p=s.polls.filter(q=>q.values[m]!==undefined).reduce((n,q)=>!n || Math.abs(q.at-near.at)<Math.abs(n.at-near.at)?q:n,null)
                                    if(!p)return
                                    ctx.fillStyle=colours[i%colours.length];ctx.beginPath();ctx.arc(xOf(p.at),yOf(p.values[m]),3.5,0,Math.PI*2);ctx.fill()
                                })
                                readout.at=near.at
                            }
                        }
                        }
                        MouseArea {
                            anchors.fill:parent;hoverEnabled:true;acceptedButtons:Qt.NoButton
                            onPositionChanged:function(mouse){chart.hoverX=mouse.x;readout.x=Math.min(mouse.x+14,chartArea.width-readout.width-4);readout.y=Math.max(4,Math.min(mouse.y-readout.height/2,chartArea.height-readout.height-4))}
                            onExited:chart.hoverX=-1
                        }
                        // What each system measured at the poll nearest the pointer.
                        Rectangle {
                            id:readout;objectName:"ReportChartReadout"
                            property real at:0
                            visible:chart.hoverX>=0 && !!chart.plot && at>0
                            width:readoutColumn.implicitWidth+14;height:readoutColumn.implicitHeight+10;radius:4
                            color:AppStyle.Theme.color("#2a2f33");border.color:AppStyle.Theme.edge
                            Column {
                                id:readoutColumn;x:7;y:5;spacing:2
                                PlainLabel {text:readout.at?reports.when(readout.at):"";font.bold:true;font.pixelSize:AppStyle.Typography.px(11)}
                                Repeater {
                                    model:chart.source && readout.visible?chart.source.systems:[]
                                    PlainLabel {
                                        required property var modelData
                                        required property int index
                                        readonly property var poll:modelData.polls.filter(q=>q.values[reports.chartMetric]!==undefined).reduce((n,q)=>!n || Math.abs(q.at-readout.at)<Math.abs(n.at-readout.at)?q:n,null)
                                        font.pixelSize:AppStyle.Typography.px(11)
                                        text:"● "+modelData.name+"  "+reports.shown(poll?poll.values[reports.chartMetric]:null,reports.chartMetric)
                                        color:poll?reports.colourOf(poll.values[reports.chartMetric],reports.chartMetric):AppStyle.Theme.color("#9a9a9a")
                                    }
                                }
                            }
                        }
                    }
                }
            }
            ListView {
                id:alertList;objectName:"ReportAlerts"
                visible:reports.page===1;Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                model:reports.data.alerts.slice().reverse()
                ScrollBar.vertical:ScrollBar {}
                delegate:Rectangle {
                    required property var modelData
                    required property int index
                    width:alertList.width-12;height:AppStyle.Density.rowHeight+4
                    color:index%2?AppStyle.Theme.color("#222222"):"transparent"
                    PlainLabel {
                        anchors.fill:parent;anchors.leftMargin:4;verticalAlignment:Text.AlignVCenter;elide:Text.ElideRight
                        text:reports.when(modelData.at)+"  "+modelData.system+" · "+reports.alertText(modelData)+" since "+reports.when(modelData.since)+"  ("+modelData.report+")"+(modelData.while_closed?"  · while LinXTerm was closed":"")
                    }
                }
            }
            PlainLabel {visible:reports.page===1 && !reports.data.alerts.length;text:"No alerts.";Layout.fillHeight:true}
            // The history: finished runs and periods, kept for the days chosen.
            RowLayout {
                visible:reports.page===2;Layout.fillWidth:true;spacing:8
                UiCheckBox {objectName:"ReportHistoryAll";text:"Every report";checked:reports.historyAll;onToggled:reports.historyAll=checked}
                Item {Layout.fillWidth:true}
                PlainLabel {text:"Keep runs for"}
                UiSpinBox {id:keepDaysBox;objectName:"ReportHistoryDays";from:1;to:3650;editable:true;value:reports.history.days || 30}
                PlainLabel {text:"days"}
                IconButton {objectName:"ReportHistoryApply";symbol:"accept";text:"Apply";enabled:keepDaysBox.value!==(reports.history.days || 30);onClicked:reports.keepDays(keepDaysBox.value)}
            }
            ListView {
                id:historyList;objectName:"ReportHistory"
                visible:reports.page===2 && !reports.comparison;Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                model:reports.historyShown
                ScrollBar.vertical:ScrollBar {}
                delegate:Rectangle {
                    required property var modelData
                    required property int index
                    width:historyList.width-12;height:AppStyle.Density.rowHeight+8
                    color:reports.historyView && reports.historyView.file===modelData.file?AppStyle.Theme.rowHighlight:index%2?AppStyle.Theme.color("#222222"):"transparent"
                    RowLayout {
                        anchors.fill:parent;anchors.leftMargin:4;spacing:8
                        UiCheckBox {objectName:"ReportHistoryChoose";checked:reports.historyChosen.indexOf(modelData.file)>=0;onToggled:reports.choose(modelData.file,checked)
                            ToolTip.visible:hovered;ToolTip.text:"Choose this run to see side by side, or to export with others"}
                        PlainLabel {Layout.fillWidth:true;elide:Text.ElideRight
                            text:(modelData.from<modelData.to?reports.whenFull(modelData.from)+" to "+reports.when(modelData.to):reports.whenFull(modelData.to))+"  ·  "+reports.kindLabel(modelData.kind)+(reports.historyAll?"  ·  "+reports.reportName(modelData.report_id):"")}
                        IconButton {symbol:"view";text:"Show";enabled:reports.data.reports.some(r=>r.id===modelData.report_id);onClicked:reports.showPast(modelData)}
                        IconButton {symbol:"delete";text:"Remove";onClicked:reports.removePast(modelData)}
                    }
                }
            }
            // Runs side by side: a row for each system's measurement, a column for each run.
            ListView {
                id:compareList;objectName:"ReportCompare"
                visible:reports.page===2 && !!reports.comparison;Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                readonly property int cellWidth:200
                readonly property var runs:reports.comparison?reports.comparison.runs:[]
                contentWidth:Math.max(width,260+runs.length*cellWidth);flickableDirection:Flickable.AutoFlickIfNeeded
                model:reports.comparison?reports.comparison.rows:[]
                ScrollBar.vertical:ScrollBar {}
                ScrollBar.horizontal:ScrollBar {}
                headerPositioning:ListView.OverlayHeader
                header:Rectangle {
                    z:2;width:compareList.contentWidth;height:compareHead.implicitHeight+8;color:AppStyle.Theme.window
                    Row {
                        id:compareHead;x:4;y:4;spacing:0
                        PlainLabel {width:140;text:"System";font.bold:true}
                        PlainLabel {width:120;text:"Measure";font.bold:true}
                        Repeater {
                            model:compareList.runs
                            PlainLabel {
                                required property var modelData
                                width:compareList.cellWidth;wrapMode:Text.WordWrap;font.bold:true
                                text:modelData.name+"\n"+reports.whenFull(modelData.from)+(modelData.from<modelData.to?" to "+reports.when(modelData.to):"")+"\n"+reports.kindLabel(modelData.kind)
                            }
                        }
                    }
                }
                delegate:Rectangle {
                    required property var modelData
                    required property int index
                    width:compareList.contentWidth;height:AppStyle.Density.rowHeight+6
                    color:index%2?AppStyle.Theme.color("#222222"):"transparent"
                    readonly property bool firstOfSystem:index===0 || compareList.model[index-1].system!==modelData.system
                    Row {
                        x:4;anchors.verticalCenter:parent.verticalCenter;spacing:0
                        PlainLabel {width:140;elide:Text.ElideRight;text:firstOfSystem?modelData.system:""}
                        PlainLabel {width:120;elide:Text.ElideRight;text:modelData.process?modelData.label:reports.labelOf(modelData.metric)}
                        Repeater {
                            model:compareList.runs.length
                            PlainLabel {
                                required property int index
                                objectName:"ReportCompareCell"
                                width:compareList.cellWidth;elide:Text.ElideRight
                                text:reports.compareCell(modelData,index)
                            }
                        }
                    }
                }
            }
            RowLayout {
                visible:reports.page===2 && (reports.historyChosen.length>0 || !!reports.comparison);Layout.fillWidth:true;spacing:8
                PlainLabel {objectName:"ReportHistoryChosen";text:reports.historyChosen.length+(reports.historyChosen.length===1?" run chosen":" runs chosen")+(reports.historyChosen.length>6?": choose at most 6":"")}
                Item {Layout.fillWidth:true}
                IconButton {objectName:"ReportCompareShow";visible:!reports.comparison;symbol:"view";text:"Side by side";enabled:reports.canCompare;onClicked:reports.compareChosen()}
                IconButton {objectName:"ReportCompareBack";visible:!!reports.comparison;symbol:"undo";text:"Back to the list";onClicked:reports.comparison=null}
                PlainLabel {text:"Export together:"}
                IconButton {objectName:"ReportExportChosenCsv";symbol:"export";text:"CSV…";enabled:reports.canCompare;onClicked:reports.chooseExport("csv",true)}
                IconButton {symbol:"export";text:"JSON…";enabled:reports.canCompare;onClicked:reports.chooseExport("json",true)}
                IconButton {symbol:"export";text:"HTML…";enabled:reports.canCompare;onClicked:reports.chooseExport("html",true)}
                IconButton {objectName:"ReportHistoryClear";symbol:"cancel";text:"Clear";onClicked:{reports.historyChosen=[];reports.comparison=null}}
            }
            PlainLabel {visible:reports.page===2 && !reports.comparison && !reports.historyShown.length;Layout.fillHeight:true;wrapMode:Text.WordWrap;Layout.fillWidth:true
                text:reports.historyAll || !reports.selectedId?"No runs kept yet. Each run by hand and each scheduled period is kept here when it ends.":"No runs of this report kept yet. Each run by hand and each scheduled period is kept here when it ends."}
            RowLayout {
                Layout.alignment:Qt.AlignRight
                IconButton {symbol:"cancel";text:"Close";onClicked:reports.close()}
            }
        }
    }
}
