import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQml
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

ColumnLayout {
    id:panel
    property var manager
    property var workspace
    property string activeId:""
    property bool sshSelected:false
    property bool ftpSelected:false
    /// An SFTP session's tab: files over SSH, with no terminal to follow.
    property bool sftpSessionSelected:false
    // An RDP tab: its files come through the LinXTerm file helper, once it runs over there.
    property bool rdpSelected:false
    // FTP, S3 and this computer's own files: no sudo, no terminal folder to follow, no monitoring.
    property bool filesOnly:false
    property string title:""
    // One pane of a File tab's file manager, which has its own title, chooser and keys.
    property bool paneMode:false
    // Whether this panel asks the sign-in, host key and conflict questions for its connection.
    // The sidebar leaves them to a file manager showing the same connection.
    property bool promptsHere:true
    signal activated()
    // In a file manager: F5 copy, F6 move, F7 new folder, F8 delete, Tab the other pane.
    signal paneKey(int key)
    // A file opened in a pane: the file manager decides what opening it means there.
    signal fileOpened(string path)
    /// In a File tab's pane: rows dragged towards the other pane ("move"), let go ("drop") or not
    /// ("cancel"), with the point in window coordinates.
    signal paneDrag(string phase,var names,point at,int modifiers)
    function focusList(){fileList.forceActiveFocus()}
    // A move deletes what it copied once the copy is complete. The person agreed to the move, so
    // the count is not asked about again; it is still made, so the delete takes what was counted.
    property var moveRemoval:null
    signal moveRemoved(bool ok,string message)
    function removeMoved(paths){
        if(moveRemoval)return {ok:false,error:"Wait for the current SFTP operation or reconnect."}
        const result=JSON.parse(manager.sftp_action("submit",JSON.stringify({id:activeId,operation:{op:"remove_preview",paths:paths}}),""))
        if(result.ok){previewPaths=paths;previewTarget=activeId;previewJob=result.job_id;moveRemoval={target:activeId,job:0};poll()}
        return result
    }
    property var helper:({})
    property string helperDrive:""
    property bool helperShared:false
    // Windows connects the helper's channel only when the helper opens it, so a connected tab
    // that shares the helper is ready to start it.
    readonly property bool helperReady:helper.state==="waiting" || (helper.state==="none" && helperShared)
    readonly property string helperCommand:"\\\\tsclient\\"+(helperDrive.length?helperDrive.charAt(0):"LXTHelper")+"\\linxterm-files.exe"
    property var snapshot:({phase:"not_connected",entries:[]})
    property var listing:[]
    property string selectedName:""
    // Everything selected, in click order. selectedName stays the row actions apply to.
    property var selection:[]
    property string selectionAnchor:""
    property int previewJob:0
    property int newFileJob:0
    property var previewPaths:[]
    property string previewTarget:""
    property string error:""
    property bool showHidden:true
    property string sortBy:"name"
    property bool descending:false
    property bool fitName:true
    property var detailRow:null
    property var conflictRequest:({})
    property string conflictTarget:""
    property string seenConflict:""
    property bool conflictAnswered:false
    property string lastTransfer:""
    property int tooltipDelay:1100
    property var shownColumns:["name","size","modified","owner","group","permissions"]
    property var columnWidths:({name:200,size:70,type:90,modified:155,owner:80,group:80,permissions:105})
    readonly property var columnNames:({name:"Name",size:"Size (KB)",type:"Type",modified:"Last modified",owner:"Owner",group:"Group",permissions:"Access"})
    function columnWidth(key){return key==="name"?Math.max(fitName?Math.max(110,Math.min(columnWidths.name,width-(shownColumns.includes("size")?columnWidths.size:0))):columnWidths.name,width-shownColumns.filter(c=>c!=="name").reduce((n,c)=>n+columnWidths[c],0)-2):columnWidths[key]}
    function toggleColumn(key){shownColumns=shownColumns.includes(key)?shownColumns.filter(c=>c!==key):["name","size","type","modified","owner","group","permissions"].filter(c=>c===key || shownColumns.includes(c))}
    // How names are put in order. Windows order is File Explorer's: capitals and small
    // letters alike, and numbers by their value, so file2 comes before file10. Linux order is ls's in
    // the C locale: by character, so capitals come before small letters. Folders come first in both.
    readonly property var preferenceWindow:workspace && workspace.primaryWindow ? workspace.primaryWindow : null
    readonly property string nameOrder:preferenceWindow && preferenceWindow.preferences && preferenceWindow.preferences.file_name_order==="linux" ? "linux" : "windows"
    function setNameOrder(order){if(preferenceWindow && order!==nameOrder)preferenceWindow.action("preferences",Object.assign({},preferenceWindow.preferences,{file_name_order:order}))}
    function compareNames(a,b){
        if(nameOrder==="linux")return a<b?-1:a>b?1:0
        const x=a.toLowerCase(),y=b.toLowerCase(),digit=c=>c>="0" && c<="9"
        let i=0,j=0
        while(i<x.length && j<y.length){
            if(digit(x[i]) && digit(y[j])){
                let k=i,l=j
                while(k<x.length && digit(x[k]))k++
                while(l<y.length && digit(y[l]))l++
                const m=x.substring(i,k).replace(/^0+/,""),n=y.substring(j,l).replace(/^0+/,"")
                if(m.length!==n.length)return m.length-n.length
                if(m!==n)return m<n?-1:1
                i=k;j=l;continue
            }
            if(x[i]!==y[j])return x[i]<y[j]?-1:1
            i++;j++
        }
        if(x.length-i!==y.length-j)return (x.length-i)-(y.length-j)
        return a<b?-1:a>b?1:0
    }
    function typeOf(entry){if(entry.kind==="directory")return "Folder";if(entry.kind==="link")return "Link";const dot=entry.name.lastIndexOf(".");return dot>0 && dot<entry.name.length-1?entry.name.substring(dot+1).toUpperCase()+" file":"File"}
    function sortColumn(key){if(sortBy===key)descending=!descending;else{sortBy=key;descending=false}}
    /// A row for a screen reader: the name, whether it is a folder or how large it is, and when it changed.
    function rowWords(entry){
        if(entry.parent)return "Parent folder"
        const size=columnText(entry,"size")
        return [columnText(entry,"name"),entry.kind==="directory"?"folder":size.length?size+" KB":"",columnText(entry,"modified")].filter(w=>!!w).join(", ")
    }
    function columnText(entry,key){if(entry.parent)return key==="name"?"..":"";if(key==="name")return safeName(entry.name);if(key==="size")return entry.kind==="directory" || entry.size===null?"":Math.ceil(entry.size/1024).toLocaleString(Qt.locale(),"f",0);if(key==="modified")return entry.modified?new Date(entry.modified*1000).toLocaleString():"";if(key==="type")return typeOf(entry);return entry[key]===null || entry[key]===undefined?"":entry[key].toString()}

    function transferring(job){return ["upload","upload_batch","download","download_folder","download_batch"].includes((job || {}).operation || (job || {}).op)}
    // Editor windows report their own jobs; only a new file started here belongs in this panel.
    function editorJob(job){return ["read_text","write_text"].includes((job || {}).operation) && (job || {}).id!==newFileJob}
    function deleting(job){return ["remove_preview","remove_tree"].includes((job || {}).operation)}
    function cancellable(job){return transferring(job) || deleting(job)}
    function deleteText(job){if(job.operation==="remove_preview" || !job.item_index)return "Scanning selected items: "+(job.item_count || 0)+" found";return "Deleting: item "+job.item_index+" of "+job.item_count}
    function amountText(exact,fallback,locale){
        const digits=(exact!==undefined && exact!==null && String(exact).length?String(exact):Number(fallback || 0).toFixed(0)).replace(/^0+(?=\d)/,"")
        const units=["B","KB","MB","GB","TB","PB","EB"]
        let unit=Math.min(units.length-1,Math.floor((digits.length-1)/3))
        if(!unit)return digits+" B"
        const split=digits.length-unit*3
        let tenths=Number(digits.slice(0,split))*10+Number(digits.charAt(split) || "0")+(Number(digits.charAt(split+1) || "0")>=5?1:0)
        if(tenths>=10000 && unit<units.length-1){unit++;tenths=10}
        return Math.floor(tenths/10)+(locale || Qt.locale()).decimalPoint+(tenths%10)+" "+units[unit]
    }
    function transferText(job,complete){
        if(!complete && ["download_folder","download_batch"].includes(job.operation) && !job.item_index)return (job.operation==="download_batch"?"Scanning selected items: ":"Scanning remote folder: ")+(job.item_count || 0)+" items found"
        let text=(complete?"Transferred: ":["download","download_folder"].includes(job.operation)?"Downloading: ":"Uploading: ")+amountText(job.transferred_text,job.transferred)
        if(!complete && job.total!==null && job.total!==undefined)text+=" / "+amountText(job.total_text,job.total)
        if(job.batch)text+="\n"+(complete?job.completed+" completed":"Item "+job.item_index+" of "+job.item_count)+(job.skipped?" · "+job.skipped+" skipped":"")+(job.not_copied?" · "+job.not_copied+" not copied":"")
        if(complete && job.not_copied)text+="\n"+(job.not_copied_items || []).slice(0,3).map(safeName).join("\n")
        return text
    }
    function details(entry){return entry.parent?"Parent folder":safeName(entry.name)+"\n"+columnNames.modified+": "+columnText(entry,"modified")+"\n"+columnNames.owner+": "+columnText(entry,"owner")+" · "+columnNames.group+": "+columnText(entry,"group")+"\n"+columnText(entry,"permissions")}
    function resolveConflict(choice,all){const r=call("resolve_conflict",{id:conflictTarget,request_id:conflictRequest.id,choice:choice,apply_all:!!all});if(r.ok){conflictAnswered=true;conflictDialog.close()}return r}
    function dropLocalUrls(urls){
        if(!urls.length){error="Drop local files or folders.";return false}
        const paths=[]
        for(let i=0;i<urls.length;i++){const path=manager.local_file_path(urls[i].toString());if(!path.length){error="Only local files and folders can be uploaded.";return false}if(!paths.includes(path))paths.push(path)}
        return uploadBatch(paths,activeId,snapshot.path).ok
    }
    readonly property var selectedItems:selection.filter(name=>name!==".." && (showHidden || !name.startsWith(".")))
    readonly property bool canDownloadSelected:connected && selectedItems.length>0
    // Permissions, owner and group, over SSH and SFTP (and as root), where the server's
    // own SFTP sets them. FTP, Amazon S3, a remote desktop's files and this computer's are left out.
    readonly property bool canChangeAttributes:sshSelected && !ftpSelected && !rdpSelected && !filesOnly
    property int attributesJob:0
    property string attributesTarget:""
    property var attributesPaths:[]
    property bool attributesRecursive:false
    property int attributesApplyJob:0
    readonly property alias properties:propertiesDialog
    function openProperties(recursive){
        if(!canChangeAttributes || !connected || (recursive===undefined && !selectedItems.length))return
        const paths=recursive===undefined?selectedPaths():attributesPaths
        if(!paths.length)return
        const result=submit({op:"attributes_preview",paths:paths,recursive:!!recursive})
        if(result.ok){attributesPaths=paths;attributesTarget=activeId;attributesRecursive=!!recursive;attributesJob=result.job_id;propertiesDialog.reading=true}
    }
    // The folder shown, from the menu of the list's empty space: its permissions,
    // owner and group, and with "Apply to everything inside", all it holds.
    function openFolderProperties(){
        if(!canChangeAttributes || !connected || !snapshot.path)return
        const paths=[snapshot.path]
        const result=submit({op:"attributes_preview",paths:paths,recursive:false})
        if(result.ok){attributesPaths=paths;attributesTarget=activeId;attributesRecursive=false;attributesJob=result.job_id;propertiesDialog.reading=true}
    }
    function applyAttributes(change){
        const result=submit(Object.assign({op:"set_attributes",paths:attributesPaths,recursive:attributesRecursive},change))
        if(result.ok){attributesApplyJob=result.job_id;attributesTarget=activeId;propertiesDialog.close()}
        return result
    }
    function selectedPaths(){return selectedItems.map(name=>join(snapshot.path,name))}
    function selectableNames(){return entries().filter(e=>!e.parent).map(e=>e.name)}
    // Plain assignment to selectedName replaces the selection; the functions below extend it.
    onSelectedNameChanged:{if(!selectedName.length)selection=[];else if(!selection.includes(selectedName)){selection=[selectedName];selectionAnchor=selectedName}}
    function clickRow(name,modifiers){
        const control=Boolean(modifiers & Qt.ControlModifier),shift=Boolean(modifiers & Qt.ShiftModifier)
        if(name===".." && (control || shift))return
        if(!control && !shift){selection=[name];selectionAnchor=name;selectedName=name;return}
        if(shift){
            const names=selectableNames(),from=names.indexOf(selectionAnchor),to=names.indexOf(name)
            selection=from<0?[name]:names.slice(Math.min(from,to),Math.max(from,to)+1)
            if(from<0)selectionAnchor=name
            selectedName=name
            return
        }
        const kept=selection.filter(n=>n!=="..")
        if(kept.includes(name)){
            selection=kept.filter(n=>n!==name)
            selectedName=selection.length?selection[selection.length-1]:""
        }else{selection=kept.concat([name]);selectedName=name}
        selectionAnchor=name
    }
    // Typing a name's first letters goes to it. The letters build up while they come
    // within a second of each other; Backspace takes one off and Escape clears them.
    property string typedFind:""
    property double typedAt:0
    function findTyped(event){
        if(event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier))return false
        const fresh=Date.now()-typedAt>1000
        if(event.key===Qt.Key_Escape && typedFind.length && !fresh){typedFind="";return true}
        if(event.key===Qt.Key_Backspace && typedFind.length && !fresh){typedFind=typedFind.slice(0,-1);typedAt=Date.now();return true}
        const text=event.text || ""
        if(text.length!==1 || text<" " || text==="\u007f")return false
        if(text===" " && (fresh || !typedFind.length))return false
        typedFind=(fresh?"":typedFind)+text;typedAt=Date.now()
        return goToTyped()
    }
    function goToTyped(){
        const wanted=typedFind.toLowerCase(),rows=entries()
        const index=rows.findIndex(e=>!e.parent && e.name.toLowerCase().startsWith(wanted))
        if(index<0)return true
        clickRow(rows[index].name,Qt.NoModifier);fileList.positionViewAtIndex(index,ListView.Contain)
        return true
    }
    function selectAll(){const names=selectableNames();selection=names;if(!names.includes(selectedName))selectedName=names.length?names[0]:""}
    function moveSelection(delta,extend){
        const rows=entries();if(!rows.length)return
        const index=Math.max(0,Math.min(rows.length-1,rows.findIndex(e=>e.name===selectedName)+delta))
        clickRow(rows[index].name,extend?Qt.ShiftModifier:Qt.NoModifier)
        fileList.positionViewAtIndex(index,ListView.Contain)
    }
    // Menu rows as compact as the session menu's, with the same icon size, height and type size.
    component CompactMenuItem: MenuItem {
        opacity:enabled ? 1 : 0.4
        icon.color:"transparent";icon.width:16;icon.height:16
        implicitHeight:AppStyle.Density.rowHeight;height:AppStyle.Density.rowHeight
        topPadding:3;bottomPadding:3;leftPadding:8;rightPadding:10
        font.pixelSize:AppStyle.Typography.px(11)
    }
    function showFolderMenu(){selectedName="";selection=[];folderMenu.popup()}
    function menuAt(name){if(!selection.includes(name))clickRow(name,Qt.NoModifier);else selectedName=name;contextMenu.popup()}
    function pruneSelection(){const names=listing.map(e=>e.name);const kept=selection.filter(n=>n===".." || names.includes(n));if(kept.length!==selection.length)selection=kept;if(selectedName!==".." && !names.includes(selectedName))selectedName=kept.length?kept[kept.length-1]:""}
    // Dragging files out: the system takes only a file already on this computer, so the first
    // drag fetches the files into this tab's drag folder, and a drag after that carries them out.
    property var dragReady:({})
    property var dragPending:null
    property var dragUrls:[]
    function dragKey(entry){return activeId+"\n"+join(snapshot.path,entry.name)+"\n"+entry.size+"\n"+entry.modified}
    function fileUrl(path){const p=path.replace(/\\/g,"/");return (p.startsWith("/")?"file://":"file:///")+p.split("/").map(encodeURIComponent).join("/").replace(/^([A-Za-z])%3A/,"$1:")}
    // True when the drag can go now; otherwise the files are fetched for the next drag.
    function dragOut(names){
        const items=entries().filter(e=>names.includes(e.name) && e.kind==="file")
        if(!items.length)return false
        const missing=items.filter(e=>!dragReady[dragKey(e)])
        if(!missing.length){dragUrls=items.map(e=>dragReady[dragKey(e)]);return true}
        if(dragPending)return false
        const folder=call("drag_folder",{id:activeId});if(!folder.ok)return false
        const queued=call("queue_add",{id:activeId,operation:{op:"download_batch",remotes:missing.map(e=>join(snapshot.path,e.name)),local:folder.path,conflicts:"error"}})
        if(!queued.ok)return false
        dragPending={tab:activeId,item:queued.item,folder:folder.path,keys:missing.map(e=>[dragKey(e),e.name])}
        lastTransfer="Getting "+(missing.length===1?missing[0].name:missing.length+" files")+" ready to drag out…"
        queueView.queue=queued.queue;poll()
        return false
    }
    function checkDragPending(){
        if(!dragPending)return
        const result=JSON.parse(manager.sftp_action("queue_status",JSON.stringify({id:dragPending.tab}),""))
        const item=result.ok?(result.queue.items||[]).find(i=>i.id===dragPending.item):null
        if(!item){dragPending=null;return}
        if(item.state==="complete"){
            const ready=Object.assign({},dragReady)
            for(const [key,name] of dragPending.keys)ready[key]=fileUrl(join(dragPending.folder,name))
            dragReady=ready;dragPending=null;lastTransfer="Ready: drag it out again to copy it there."
        }else if(item.state==="failed" || item.state==="cancelled"){dragPending=null;error="Could not get the file ready to drag out: "+item.message}
    }
    // Off by default: links are left out of downloads and refuse uploads, as before.
    property bool followLinks:false
    function linkChoice(operation){if(followLinks)operation.follow_links=true;return operation}
    function downloadFolder(local,target,remote){return submit(linkChoice({op:"download_folder",remote:remote,local:local,conflicts:"ask"}),target)}
    function downloadBatch(local,target,remotes){return submit(linkChoice({op:"download_batch",remotes:remotes,local:local,conflicts:"ask"}),target)}
    function removalText(paths,removal){
        const parts=[[removal.files,"file"],[removal.folders,"folder"],[removal.links,"link"],[removal.other,"other item"]].filter(p=>p[0]>0).map(p=>p[0]+" "+p[1]+(p[0]===1?"":"s"))
        const shown=paths.slice(0,3).map(safeName).join("\n")+(paths.length>3?"\n…and "+(paths.length-3)+" more selected":"")
        return "Permanently delete "+(paths.length===1?"this item":paths.length+" selected items")+" and everything inside?\n\n"+shown+"\n\n"+parts.join(", ")+", "+amountText(removal.bytes_text,removal.bytes)+". Links are removed, not followed. This cannot be undone."
    }
    function uploadBatch(paths,target,directory){return submit(linkChoice({op:"upload_batch",locals:paths,remote:directory,conflicts:"ask"}),target)}
    property string seenJob:""
    property string answeredPrompt:""
    property string authTarget:""
    property var authRequest:({})
    property bool authAnswered:false
    property string mutationTarget:""
    property string mutationDirectory:""
    property string mutationKind:""
    property string mutationOriginal:""
    property var pendingOperation:({})
    property string pendingTarget:""
    property string confirmation:""
    readonly property bool authenticationVisible:authentication.visible
    readonly property bool rememberOffered:authentication.visible && rememberServer.visible
    function answerAuthentication(value) {
        const result=call("respond",{id:authTarget,request_id:authRequest.id},value)
        response.clear();if(result.ok){authAnswered=true;authentication.close();poll()}
    }
    function submitAuthentication(){answerAuthentication(authRequest.kind==="host_key"?"accept_once":response.text)}
    function submitName(){
        if(!nameField.text.length || nameField.text==="." || nameField.text===".." || nameField.text.includes("/")){error="Enter a single file or folder name.";return}
        const path=join(mutationDirectory,nameField.text)
        const operation=mutationKind==="rename"?{op:"rename",path:mutationOriginal,destination:path}:mutationKind==="file"?{op:"write_text",path:path,text:""}:{op:"mkdir",path:path}
        const result=submit(operation,mutationTarget)
        if(result.ok){if(mutationKind==="file")newFileJob=result.job_id;nameDialog.close()}
    }
    function confirmPending(){submit(pendingOperation,pendingTarget);confirmDialog.close()}
    readonly property bool connected:snapshot.phase === "ready"
    readonly property var selectedEntry:selectedName===".."?({name:"..",kind:"directory",parent:true}):listing.find(e=>e.name===selectedName) || ({})
    signal copyPathRequested(string path)
    spacing:3
    function call(command,payload,secret) {
        const result=JSON.parse(manager.sftp_action(command,JSON.stringify(payload),secret || ""))
        if(!result.ok) error=result.error
        return result
    }
    function join(directory,name) {return directory.replace(/\/$/,"")+"/"+name}
    function safeName(value) {return value.replace(/[\u0000-\u001f\u007f]/g,c=>"\\x"+c.charCodeAt(0).toString(16).padStart(2,"0"))}
    function submit(operation,target) {
        error=""
        // A transfer takes its turn, so that more can be started while one runs.
        if(transferring(operation)){
            lastTransfer=""
            const queued=call("queue_add",{id:target || activeId,operation:operation})
            if(queued.ok){queueView.queue=queued.queue;poll()}
            return queued
        }
        const result=call("submit",{id:target || activeId,operation:operation})
        if(result.ok) poll()
        return result
    }
    // Typing the helper's command for the person who asked: Win+R, a pause for Run, the command, Return.
    property string helperStartStep:""
    property int helperIndex:0
    function helperStep(step) {
        const result=JSON.parse(manager.sftp_action("helper_start",JSON.stringify({id:activeId,step:step,index:helperIndex}),""))
        if(!result.ok){helperStartStep="";error=result.error || "LinXTerm could not type the command. Run it yourself."}
        return result
    }
    function startHelper() {
        error="";helperIndex=0
        if(helperStep("run").ok) helperStartStep="wait"
    }
    Timer {
        interval:panel.helperStartStep==="wait"?900:40;repeat:true;running:panel.helperStartStep.length>0
        onTriggered:{
            if(panel.helperStartStep==="wait"){panel.helperStartStep="text";return}
            if(panel.helperStartStep==="text"){const typed=panel.helperStep("text");if(!typed.ok)return;panel.helperIndex++;if(typed.done)panel.helperStartStep="return";return}
            panel.helperStep("return");panel.helperStartStep=""
        }
    }
    function pollHelper() {
        const value=JSON.parse(manager.sftp_action("helper_status",JSON.stringify({id:activeId}),""))
        helper=value.ok?value:{state:"off",problem:value.error}
        const desktop=JSON.parse(manager.rdp_action("status",JSON.stringify({id:activeId}),""))
        helperDrive=desktop.helper_drive || ""
        helperShared=desktop.file_helper===true && ["connected","logged_on"].includes(desktop.state)
        // The helper said hello: open its files, unless a connection is already open or opening.
        if(helper.state==="started" && !helper.connected && !["ready","busy","connecting"].includes(snapshot.phase)) connectFiles()
    }
    function poll() {
        checkDragPending()
        if(!sshSelected || !activeId.length){snapshot={phase:"not_connected",entries:[]};listing=[];return}
        if(rdpSelected) pollHelper()
        const value=call("status",{id:activeId})
        if(!value.ok) return
        if(value.path!==snapshot.path){selectedName="";if(!pathField.activeFocus) pathField.text=value.path || ""}
        if(JSON.stringify(value.entries || [])!==JSON.stringify(snapshot.entries || [])) {
            listing=value.entries || []
            pruneSelection()
        }
        snapshot=value
        if(wantedPath.length && wantedFor!==activeId)wantedPath=""
        if(wantedPath.length && snapshot.phase==="ready"){const path=wantedPath;navigate(path)}
        if(promptsHere && snapshot.challenge && activeId+":"+snapshot.challenge.id!==answeredPrompt && !authentication.visible) {
            authTarget=activeId;authRequest=snapshot.challenge;authAnswered=false;response.clear();authentication.open();response.forceActiveFocus()
        }
        if(authentication.visible && authTarget===activeId && !snapshot.challenge){authAnswered=true;authentication.close()}
        if(promptsHere && snapshot.conflict && seenConflict!==activeId+":"+snapshot.conflict.id && !conflictDialog.visible){conflictTarget=activeId;conflictRequest=snapshot.conflict;conflictAnswered=false;replaceAll.checked=false;conflictDialog.open()}
        if(conflictDialog.visible && (activeId!==conflictTarget || !snapshot.conflict || snapshot.conflict.id!==conflictRequest.id)){conflictAnswered=true;conflictDialog.close()}
        const job=snapshot.job || {}
        // A delete preview or delete this panel started, as it ended. Another panel on the same
        // connection may already have asked for something else, such as a listing, which replaces
        // the connection's current job, so the recent ones are looked through as well.
        const ended=id=>{
            const found=job.id===id?job:(snapshot.recent_removals || []).find(j=>j.id===id)
            return found && ["complete","error","cancelled"].includes(found.state)?found:null
        }
        const attributesRead=attributesJob && attributesTarget===activeId?ended(attributesJob):null
        if(attributesRead){
            attributesJob=0;propertiesDialog.reading=false
            if(attributesRead.state==="complete" && attributesRead.attributes)propertiesDialog.show(attributesPaths,attributesRead.attributes)
            else{error=attributesRead.message;propertiesDialog.close()}
        }
        const attributesSet=attributesApplyJob && attributesTarget===activeId?ended(attributesApplyJob):null
        if(attributesSet){
            attributesApplyJob=0
            if(attributesSet.state==="complete")lastTransfer=attributesSet.message;else error=attributesSet.message
            submit({op:"list",path:snapshot.path})
        }
        const preview=previewJob && previewTarget===activeId?ended(previewJob):null
        if(preview){
            previewJob=0
            if(moveRemoval && moveRemoval.target===activeId){
                const removing=preview.state==="complete" && preview.removal?submit({op:"remove_tree",paths:previewPaths,confirm:preview.removal.confirm}):{ok:false,error:preview.message}
                if(removing.ok)moveRemoval={target:activeId,job:removing.job_id}
                else{moveRemoval=null;moveRemoved(false,removing.error || "")}
            }else if(preview.state==="complete" && preview.removal){
                pendingOperation={op:"remove_tree",paths:previewPaths,confirm:preview.removal.confirm};pendingTarget=previewTarget
                confirmation=removalText(previewPaths,preview.removal);confirmDialog.open()
            }
        }
        const deleted=moveRemoval && moveRemoval.target===activeId && moveRemoval.job?ended(moveRemoval.job):null
        if(deleted){
            moveRemoval=null
            if(deleted!==job)submit({op:"list",path:snapshot.path})
            moveRemoved(deleted.state==="complete",deleted.message)
        }
        // A connection that ended took the delete with it, and its result never comes.
        if(moveRemoval && moveRemoval.target===activeId && !["ready","busy"].includes(snapshot.phase)){
            previewJob=0;moveRemoval=null
            moveRemoved(false,"The connection ended before the originals were deleted.")
        }
        if(job.id && ["complete","error","cancelled"].includes(job.state) && seenJob!==activeId+":"+job.id) {
            seenJob=activeId+":"+job.id
            const removed=job.operation==="remove_tree"
            // A partial delete changed the folder too, so refresh before showing what happened.
            if(removed)submit({op:"list",path:snapshot.path})
            if((job.state==="error" || job.state==="cancelled") && !editorJob(job)) error=job.message
            if(transferring(job))lastTransfer=transferText(job,true)
            if(removed && job.state==="complete")lastTransfer=job.message
            if(job.state==="complete" && ["upload","upload_batch","mkdir","rename","remove","write_text"].includes(job.operation)) submit({op:"list",path:snapshot.path})
        }
    }
    function connectFiles(asRoot) {error="";const result=call("connect",{id:activeId,as_root:asRoot===true});if(result.ok) poll()}
    // An RDP tab's other way in: the same computer's own OpenSSH Server, signed in to there.
    function connectOpenSsh(user,port) {error="";const result=call("connect",{id:activeId,via:"ssh",port:port,username:user});if(result.ok) poll()}
    // Its Windows file shares, through LinXTerm's file share bridge; the password is for this connection only.
    function connectShares(user,share,port,password) {error="";const result=call("connect",{id:activeId,via:"smb",port:port,username:user,share:share},password);if(result.ok) poll()}
    function shareSignIn(password) {sharePrompt.close();connectShares(fallbackUser.text,shareName.text,Number(sharePort.text),password)}
    // Reconnecting changes who everything is done as, so asking for root is a choice with a question.
    function switchUser(){if(snapshot.as_root)connectFiles(false);else rootDialog.open()}
    // A folder asked for while the connection is still busy, with a listing for instance, is gone
    // to as soon as it is free: the newest one asked for, instead of an error and nothing.
    property string wantedPath:""
    property string wantedFor:""
    function navigate(path) {
        lastTransfer="";selectedName="";wantedPath=""
        const result=submit({op:"list",path:path})
        if(!result.ok && String(result.error || "").indexOf("Wait for the current")===0){wantedPath=path;wantedFor=activeId;error=""}
        return result
    }
    function openSelected() {if(!selectedName.length || selectedItems.length>1)return;if(["directory","link"].includes(selectedEntry.kind)) navigate(join(snapshot.path,selectedName));else if(paneMode)fileOpened(join(snapshot.path,selectedName));else downloadSelected()}
    function downloadSelected() {
        if(!canDownloadSelected)return
        if(selectedItems.length>1){pickLocal({kind:"download_folder",target:activeId,remote:"",remotes:selectedPaths()});return}
        if(selectedEntry.kind==="directory"){pickLocal({kind:"download_folder",target:activeId,remote:join(snapshot.path,selectedName),remotes:[]});return}
        pickLocal({kind:"save",target:activeId,remote:join(snapshot.path,selectedName),name:selectedName})
    }
    readonly property bool canEditSelected:connected && selectedItems.length===1 && ["file","link"].includes(selectedEntry.kind)
    function openEditor(path,target){return workspace.openEditor(target || activeId,path)}
    function editSelected(){if(canEditSelected)openEditor(join(snapshot.path,selectedName))}
    // Comparing files in the editor: two chosen here, the one chosen here with the one
    // chosen in a File tab's other pane, or with the file the editor shows.
    /// The file chosen in the other pane, as {target,path,name}, and whether that pane is the left one.
    property var otherFile:null
    property bool otherOnLeft:false
    readonly property var chosenFiles:connected?listing.filter(e=>selectedItems.includes(e.name) && ["file","link"].includes(e.kind)):[]
    readonly property bool twoChosen:chosenFiles.length===2 && selectedItems.length===2
    readonly property var editorFile:{
        const shown=workspace.editorWindow?workspace.editorWindow.currentDocument:null
        return shown && canEditSelected && !(shown.target===activeId && shown.path===join(snapshot.path,selectedName))?shown:null
    }
    function compareFiles(left,right){
        const opened=workspace.openEditor(right.target,right.path)
        if(opened)opened.comparison.showRemote(left.target,left.path)
        return opened
    }
    function compareChosen(){
        const file=e=>({target:activeId,path:join(snapshot.path,e.name)})
        if(twoChosen)return compareFiles(file(chosenFiles[0]),file(chosenFiles[1]))
        if(!canEditSelected || !otherFile)return null
        const here=file(selectedEntry);return otherOnLeft?compareFiles(otherFile,here):compareFiles(here,otherFile)
    }
    function compareWithEditor(){
        const shown=editorFile;if(!shown)return null
        shown.host.show(shown);shown.comparison.showRemote(activeId,join(snapshot.path,selectedName));return shown
    }
    // Local files and folders for a transfer, chosen in LinXTerm's own picker; System dialog… there
    // opens the system's dialog for the same transfer instead.
    // A folder named as people write it: this computer's Windows paths with their drive letter first.
    function placeName(path){const m=String(path).match(/^\/([A-Za-z]:)(\/.*)?$/);return safeName(m?(m[1]+(m[2]||"/")).replace(/\//g,"\\"):path)}
    function pickLocal(job){
        const name=job.remote?safeName(job.remote.replace(/\/+$/,"").split("/").pop()):""
        localPicker.job=job
        localPicker.mode=job.kind==="upload"?"files":job.kind==="save"?"save":"folder"
        localPicker.startPlace=job.kind.indexOf("upload")===0?"Home":"Downloads"
        localPicker.title=job.kind==="upload"?"Upload to "+placeName(job.directory):job.kind==="upload_folder"?"Upload a folder to "+placeName(job.directory)
            :job.kind==="save"?"Save “"+safeName(job.name)+"” on this computer":job.remotes.length?"Download "+job.remotes.length+" items into":"Download “"+name+"” into"
        localPicker.acceptText=({upload:"Upload",upload_folder:"Upload this folder",save:"Save",download_folder:"Download here"})[job.kind]
        localPicker.suggestedName=job.name || ""
        localPicker.show()
    }
    function pickedLocal(job,paths){
        if(job.kind==="upload" || job.kind==="upload_folder")uploadBatch(paths,job.target,job.directory)
        else if(job.kind==="save")submit({op:"download",remote:job.remote,local:paths[0],overwrite:true},job.target)
        else if(job.remotes.length)downloadBatch(paths[0],job.target,job.remotes)
        else downloadFolder(paths[0],job.target,job.remote)
    }
    function systemPicker(job){
        if(job.kind==="upload"){uploadDialog.target=job.target;uploadDialog.directory=job.directory;uploadDialog.open()}
        else if(job.kind==="upload_folder"){folderDialog.target=job.target;folderDialog.directory=job.directory;folderDialog.open()}
        else if(job.kind==="save"){downloadDialog.target=job.target;downloadDialog.remote=job.remote;downloadDialog.selectedFile=manager.download_file_url(job.name);downloadDialog.open()}
        else{downloadFolderDialog.target=job.target;downloadFolderDialog.remote=job.remote;downloadFolderDialog.remotes=job.remotes;downloadFolderDialog.open()}
    }
    function editName(kind) {
        if(kind==="rename" && (!selectedName.length || selectedName===".." || selectedItems.length>1))return
        mutationTarget=activeId;mutationDirectory=snapshot.path;mutationKind=kind;mutationOriginal=join(snapshot.path,selectedName)
        nameField.text=kind==="rename" ? selectedName : ""
        nameDialog.open();nameField.forceActiveFocus();nameField.selectAll()
    }
    function removeSelected() {
        const names=selectedItems
        if(!names.length)return
        // Anything that can hold other items is counted first, so the question states the real scope.
        if(names.length>1 || selectedEntry.kind==="directory"){
            const paths=selectedPaths();const result=submit({op:"remove_preview",paths:paths})
            if(result.ok){previewPaths=paths;previewTarget=activeId;previewJob=result.job_id}
            return
        }
        pendingOperation={op:"remove",path:join(snapshot.path,selectedName),directory:false};pendingTarget=activeId
        confirmation="Delete "+safeName(pendingOperation.path)+"?"
        confirmDialog.open()
    }
    function entries() {
        const rows=listing.filter(e=>showHidden || !e.name.startsWith(".")).slice().sort((a,b)=>{
            const folder=(a.kind!=="directory")-(b.kind!=="directory");if(folder)return folder
            let order
            if(sortBy==="size" || sortBy==="modified")order=(a[sortBy] || 0)-(b[sortBy] || 0)
            else if(sortBy==="type")order=compareNames(typeOf(a),typeOf(b))
            else if(sortBy!=="name")order=compareNames(String(a[sortBy] || ""),String(b[sortBy] || ""))
            else order=0
            // Equal values fall back to the names, in the chosen order.
            if(!order)order=compareNames(a.name,b.name)
            return descending?-order:order
        })
        return connected?[{name:"..",kind:"directory",parent:true}].concat(rows):rows
    }

    onActiveIdChanged:{if(moveRemoval){moveRemoval=null;moveRemoved(false,"The pane was changed before the originals were deleted.")}detailRow=null;previewJob=0;bookmarks=[];lastTransfer="";if(conflictDialog.visible)conflictDialog.close();selectedName="";error="";snapshot={phase:"not_connected",entries:[]};listing=[];pathField.text="";if(visible) poll()}
    onVisibleChanged:{if(visible)poll();else if(paneMode){if(conflictDialog.visible){conflictAnswered=true;conflictDialog.close()}if(authentication.visible){authAnswered=true;authentication.close()}}}
    Timer {interval:200;repeat:true;running:panel.visible && panel.sshSelected;onTriggered:panel.poll()}
    UiLabel {visible:!panel.paneMode;text:panel.title.length?panel.title:panel.rdpSelected?"Remote desktop files":panel.ftpSelected?"FTP file browser":panel.sftpSessionSelected?"SFTP file browser":"SSH file browser";textFormat:Text.PlainText;font.bold:true;Layout.margins:6}
    ColumnLayout {
        objectName:"helperBox"
        visible:panel.rdpSelected && !panel.connected && !["busy","connecting","authentication"].includes(panel.snapshot.phase)
        Layout.fillWidth:true;Layout.leftMargin:6;Layout.rightMargin:6;spacing:4
        UiLabel {
            Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText
            text:panel.helper.state==="off" ? "Turn on \"File panel\" in this RDP session's settings, then reconnect."
                : panel.helper.problem ? panel.helper.problem
                : !panel.helperReady ? "Connect this RDP tab first. Each connection shares a fresh copy of the file helper."
                : "To browse the remote computer's files, start the LinXTerm file helper in the remote desktop: choose Start it to have LinXTerm type the line below into Run there, or press Win+R there and run it yourself. It runs as you, installs nothing, opens no network port, and stops when you disconnect here. Besides your files, it lets LinXTerm type text there and lets agents you allow read and use the windows' controls by name."
        }
        RowLayout {
            visible:panel.helperReady && !panel.helper.problem;Layout.fillWidth:true
            UiTextField {objectName:"helperCommand";Layout.fillWidth:true;readOnly:true;selectByMouse:true;text:panel.helperCommand;implicitHeight:AppStyle.Density.height;onTextChanged:cursorPosition=0;Component.onCompleted:cursorPosition=0}
            IconButton {symbol:"copy";text:"Copy";implicitHeight:AppStyle.Density.height;onClicked:panel.copyPathRequested(panel.helperCommand)}
            IconButton {objectName:"helperStart";symbol:"connect";text:panel.helperStartStep.length?"Starting...":"Start it";enabled:!panel.helperStartStep.length;implicitHeight:AppStyle.Density.height;onClicked:panel.startHelper()}
        }
        UiLabel {visible:panel.helperReady && !panel.helper.problem;Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(10)
            text:"Start it presses keys in the remote desktop, so leave it alone for a moment. The file panel opens by itself once the helper starts. Windows may ask before running it, since it comes from this computer."}
        UiLabel {visible:panel.helper.state!=="off";Layout.fillWidth:true;Layout.topMargin:4;wrapMode:Text.WordWrap;textFormat:Text.PlainText
            text:"Or connect another way: the remote computer's OpenSSH Server, or its Windows file shares. You sign in as this session's account unless you name another; nothing is saved."}
        UiTextField {id:fallbackUser;objectName:"fallbackUser";visible:panel.helper.state!=="off";Layout.fillWidth:true;placeholderText:"Account (this session's)";maximumLength:256;selectByMouse:true;implicitHeight:AppStyle.Density.height}
        RowLayout {
            visible:panel.helper.state!=="off";Layout.fillWidth:true
            UiLabel {text:"OpenSSH Server, port";textFormat:Text.PlainText;Layout.fillWidth:true}
            UiTextField {id:fallbackPort;objectName:"fallbackPort";Layout.preferredWidth:64;text:"22";maximumLength:5;selectByMouse:true;implicitHeight:AppStyle.Density.height;validator:IntValidator {bottom:1;top:65535}}
            IconButton {objectName:"fallbackConnect";symbol:"connect";text:"Use OpenSSH";enabled:fallbackPort.acceptableInput;implicitHeight:AppStyle.Density.height;onClicked:panel.connectOpenSsh(fallbackUser.text,Number(fallbackPort.text))}
        }
        RowLayout {
            visible:panel.helper.state!=="off";Layout.fillWidth:true
            UiTextField {id:shareName;objectName:"shareName";Layout.fillWidth:true;placeholderText:"Share, such as Users; empty lists them";maximumLength:80;selectByMouse:true;implicitHeight:AppStyle.Density.height}
            UiTextField {id:sharePort;objectName:"sharePort";Layout.preferredWidth:64;text:"445";maximumLength:5;selectByMouse:true;implicitHeight:AppStyle.Density.height;validator:IntValidator {bottom:1;top:65535}}
            IconButton {objectName:"shareConnect";symbol:"connect";text:"Use file shares";enabled:sharePort.acceptableInput;implicitHeight:AppStyle.Density.height;onClicked:{sharePassword.clear();sharePrompt.open();sharePassword.forceActiveFocus()}}
        }
    }
    UiLabel {visible:!panel.sshSelected;text:"Select an SSH, SFTP, FTP, Amazon S3 or File tab, or an RDP tab with its file panel on, to browse its files.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;Layout.margins:6;color:AppStyle.Theme.color("#aaaaaa")}
    // Connecting takes the whole row; once connected or connecting, Disconnect sits with the
    // toolbar's buttons below.
    // The toolbar row's width, for the panel's least width.
    // Disconnect counted in while it is hidden, so that the width does not change on connecting.
    readonly property real toolbarWidth:9*(AppStyle.Density.height+actions.spacing)+2
    readonly property bool linked:panel.connected || ["busy","connecting","authentication"].includes(panel.snapshot.phase)
    function disconnectFiles(){panel.call("disconnect",{id:activeId});panel.poll()}
    RowLayout {
        visible:panel.sshSelected && !panel.rdpSelected && !panel.linked;Layout.fillWidth:true;Layout.leftMargin:4;Layout.rightMargin:4
        IconButton {objectName:"FilesConnect";symbol:panel.connected || snapshot.phase==="busy" || snapshot.phase==="connecting" || snapshot.phase==="authentication" ? "close" : "connect";text:panel.connected || snapshot.phase==="busy" || snapshot.phase==="connecting" || snapshot.phase==="authentication" ? "Disconnect" : panel.ftpSelected ? "Connect FTP" : panel.filesOnly ? "Connect" : "Connect SFTP";Layout.fillWidth:true;implicitHeight:AppStyle.Density.height;onClicked:{if(["ready","busy","connecting","authentication"].includes(snapshot.phase)){panel.call("disconnect",{id:activeId});panel.poll()}else panel.connectFiles()} }
    }
    Flickable {
        id:actionsBar
        visible:panel.sshSelected;Layout.fillWidth:true;Layout.preferredHeight:AppStyle.Density.height+1;contentWidth:actions.width;clip:true
        Row {id:actions;spacing:1
            IconButton {id:parentButton;symbol:"parent";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;enabled:panel.connected;ToolTip.visible:hovered;ToolTip.text:"Parent folder";onClicked:panel.navigate(panel.join(snapshot.path,".."))}
            IconButton {symbol:"home";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;enabled:panel.connected;ToolTip.visible:hovered;ToolTip.text:"Home folder";onClicked:panel.navigate(snapshot.home)}
            IconButton {symbol:"refresh";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;enabled:panel.connected;ToolTip.visible:hovered;ToolTip.text:"Refresh (F5)";onClicked:panel.navigate(snapshot.path)}
            IconButton {symbol:"upload";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;enabled:panel.connected;ToolTip.visible:hovered;ToolTip.text:"Upload local files";onClicked:panel.pickLocal({kind:"upload",target:activeId,directory:snapshot.path})}
            IconButton {symbol:"download";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;enabled:panel.canDownloadSelected;ToolTip.visible:hovered;ToolTip.text:panel.selectedEntry.kind==="directory"?"Download selected folder":"Download selected file";onClicked:panel.downloadSelected()}
            IconButton {symbol:"edit";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;enabled:panel.canEditSelected;ToolTip.visible:hovered;ToolTip.text:"Edit selected file (F4)";onClicked:panel.editSelected()}
            IconButton {symbol:"folder";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;enabled:panel.connected;ToolTip.visible:hovered;ToolTip.text:"New folder";onClicked:panel.editName("mkdir")}
            IconButton {objectName:"FilesDisconnect";symbol:"disconnect";display:AbstractButton.IconOnly;visible:panel.linked;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;ToolTip.visible:hovered;ToolTip.text:"Disconnect";onClicked:panel.disconnectFiles()}
            // The transfer history at the right end of the row.
            Item {width:Math.max(2,actionsBar.width-panel.toolbarWidth);height:1}
            IconButton {objectName:"FilesTransfers";symbol:"transfers";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;ToolTip.visible:hovered;ToolTip.text:"Transfer history";onClicked:panel.transfersRequested()}
        }
    }
    RowLayout {visible:panel.sshSelected;Layout.fillWidth:true;Layout.leftMargin:4;Layout.rightMargin:4;spacing:1
    UiTextField {id:pathField;Layout.fillWidth:true;implicitHeight:AppStyle.Density.height;placeholderText:"Folder path";selectByMouse:true;enabled:panel.connected;onAccepted:panel.navigate(text);onActiveFocusChanged:if(!activeFocus)text=panel.snapshot.path || ""}
    IconButton {id:bookmarkButton;objectName:"FilesBookmarks";symbol:"bookmark";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;enabled:panel.connected;ToolTip.visible:hovered;ToolTip.text:"Bookmarks: folders kept for "+(panel.bookmarkPlace==="this-computer"?"this computer":"this server and account");onClicked:panel.showBookmarks()}
    }
    Flickable {
        id:table;Layout.fillWidth:true;Layout.fillHeight:true;Layout.minimumHeight:AppStyle.Density.rowHeight*4;clip:true;flickableDirection:Flickable.HorizontalFlick
        contentWidth:panel.shownColumns.reduce((n,c)=>n+panel.columnWidth(c),0);contentHeight:height
        ScrollBar.horizontal:ScrollBar {policy:table.contentWidth>table.width?ScrollBar.AlwaysOn:ScrollBar.AsNeeded}
        Row {id:headers;width:table.contentWidth;height:AppStyle.Density.rowHeight
            Repeater {id:headerRepeater;model:panel.shownColumns
                delegate:Rectangle {required property string modelData;width:panel.columnWidth(modelData);height:AppStyle.Density.rowHeight;color:AppStyle.Theme.color("#303030");border.color:AppStyle.Theme.color("#555555")
                    UiLabel {anchors.fill:parent;anchors.leftMargin:5;verticalAlignment:Text.AlignVCenter;font.pixelSize:AppStyle.Typography.px(11);elide:Text.ElideRight;text:panel.columnNames[parent.modelData]+(panel.sortBy===parent.modelData?(panel.descending?" ▾":" ▴"):"")}
                    MouseArea {anchors.fill:parent;acceptedButtons:Qt.LeftButton|Qt.RightButton;onClicked:function(mouse){if(mouse.button===Qt.RightButton)columnsMenu.popup();else panel.sortColumn(parent.modelData)}}
                    MouseArea {width:7;anchors.right:parent.right;height:parent.height;cursorShape:Qt.SplitHCursor;preventStealing:true;property real startX:0;property real startWidth:0
                        onPressed:function(mouse){startX=mapToItem(null,mouse.x,mouse.y).x;startWidth=parent.width;const next=Object.assign({},panel.columnWidths);next[parent.modelData]=startWidth;panel.columnWidths=next;if(parent.modelData==="name")panel.fitName=false}
                        onPositionChanged:function(mouse){if(pressed){const next=Object.assign({},panel.columnWidths);next[parent.modelData]=Math.max(parent.modelData==="name"?100:55,Math.min(800,startWidth+mapToItem(null,mouse.x,mouse.y).x-startX));panel.columnWidths=next}}
                    }
                }
            }
        }
        MouseArea {id:fileListSpace;objectName:"fileListSpace";x:fileList.x;y:fileList.y;width:fileList.width;height:fileList.height;acceptedButtons:Qt.RightButton;enabled:panel.connected
            onClicked:{fileList.forceActiveFocus();panel.activated();panel.showFolderMenu()}}
        ListView {
            id:fileList;x:0;y:AppStyle.Density.rowHeight;width:table.contentWidth;height:Math.max(0,table.height-AppStyle.Density.rowHeight-(table.contentWidth>table.width?14:0));clip:true;model:panel.entries();enabled:panel.connected
            onActiveFocusChanged:if(activeFocus)panel.activated()
            Keys.onPressed:function(event){if(panel.paneMode && [Qt.Key_F5,Qt.Key_F6,Qt.Key_F7,Qt.Key_F8,Qt.Key_Tab,Qt.Key_Backtab].includes(event.key)){panel.paneKey(event.key);event.accepted=true;return}
                // F2 renames the one chosen, as Rename… does.
                if(event.key===Qt.Key_F2 && !event.modifiers){if(panel.connected && panel.selectedItems.length===1)panel.editName("rename");event.accepted=true;return}
                if(panel.findTyped(event)){event.accepted=true;return}
                if(event.key===Qt.Key_Return && (event.modifiers & Qt.AltModifier)){panel.openProperties();event.accepted=true;return}
                if(panel.paneMode && event.key===Qt.Key_Backspace){panel.navigate(panel.join(snapshot.path,".."));event.accepted=true;return}
                if(panel.paneMode && event.key===Qt.Key_R && (event.modifiers & Qt.ControlModifier)){panel.navigate(snapshot.path);event.accepted=true;return}
                if(event.key===Qt.Key_F5)panel.navigate(snapshot.path);else if(event.key===Qt.Key_Delete)panel.removeSelected();else if(event.key===Qt.Key_Return)panel.openSelected();else if(event.key===Qt.Key_F4)panel.editSelected();else if(event.key===Qt.Key_A && (event.modifiers & Qt.ControlModifier))panel.selectAll();else if(event.key===Qt.Key_Escape)panel.selectedName="";else if(event.key===Qt.Key_Up)panel.moveSelection(-1,event.modifiers & Qt.ShiftModifier);else if(event.key===Qt.Key_Down)panel.moveSelection(1,event.modifiers & Qt.ShiftModifier);else return;event.accepted=true}
            delegate:ItemDelegate {
                id:fileRow;hoverEnabled:true;required property var modelData;Accessible.name:panel.rowWords(modelData);width:fileList.width;height:AppStyle.Density.rowHeight;padding:0;topPadding:0;bottomPadding:0;leftPadding:0;rightPadding:0
                highlighted:panel.selection.includes(modelData.name)
                background:Rectangle {color:fileRow.highlighted?AppStyle.Theme.color("#354756"):fileRow.hovered?AppStyle.Theme.color("#252a2e"):"transparent";border.width:fileRow.highlighted?1:0;border.color:AppStyle.Theme.color("#6387a0")}
                contentItem:Row {
                    Repeater {model:panel.shownColumns
                        delegate:Item {required property string modelData;width:panel.columnWidth(modelData);height:AppStyle.Density.rowHeight
                            Loader {active:parent.modelData==="name";anchors.left:parent.left;anchors.leftMargin:7;anchors.verticalCenter:parent.verticalCenter
                                sourceComponent:FileIcon {manager:panel.manager;name:fileRow.modelData.name || "";kind:fileRow.modelData.parent?"parent":fileRow.modelData.kind;access:fileRow.modelData.permissions || ""}}
                            UiLabel {anchors.fill:parent;anchors.leftMargin:parent.modelData==="name"?30:5;anchors.rightMargin:5;verticalAlignment:Text.AlignVCenter;horizontalAlignment:parent.modelData==="size"?Text.AlignRight:Text.AlignLeft;text:panel.columnText(fileRow.modelData,parent.modelData);textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(11);elide:Text.ElideRight}
                        }
                    }
                }
                onHoveredChanged:{if(hovered)panel.detailRow=fileRow;else if(panel.detailRow===fileRow)panel.detailRow=null}
                // Out to the desktop or a file manager, as a copy.
                property bool dragging:false
                Drag.active:dragging
                Drag.dragType:Drag.Automatic
                Drag.supportedActions:Qt.CopyAction
                Drag.mimeData:({"text/uri-list":panel.dragUrls.join("\r\n")})

                Component.onDestruction:if(panel.detailRow===fileRow)panel.detailRow=null
                // The delegate's own click signals carry no keyboard modifiers.
                MouseArea {anchors.fill:parent;acceptedButtons:Qt.LeftButton|Qt.RightButton
                    // A drag out begins only once the held button has moved past the system's distance.
                    property point pressedAt:Qt.point(0,0)
                    property bool tried:false
                    // In a File tab, rows are dragged to the other pane instead, files and folders alike.
                    property bool paneDragging:false
                    preventStealing:panel.paneMode
                    onPressed:function(mouse){pressedAt=Qt.point(mouse.x,mouse.y);tried=false;paneDragging=false}
                    onPositionChanged:function(mouse){
                        if(panel.paneMode){
                            if(!(mouse.buttons & Qt.LeftButton) || fileRow.modelData.parent)return
                            if(!paneDragging){
                                if(Math.abs(mouse.x-pressedAt.x)+Math.abs(mouse.y-pressedAt.y)<Qt.styleHints.startDragDistance)return
                                if(!panel.selection.includes(fileRow.modelData.name))panel.clickRow(fileRow.modelData.name,Qt.NoModifier)
                                paneDragging=true
                            }
                            panel.paneDrag("move",panel.selectedItems,mapToItem(null,mouse.x,mouse.y),mouse.modifiers)
                            return
                        }
                        if(tried || !(mouse.buttons & Qt.LeftButton) || fileRow.modelData.parent || fileRow.modelData.kind!=="file")return
                        if(Math.abs(mouse.x-pressedAt.x)+Math.abs(mouse.y-pressedAt.y)<Qt.styleHints.startDragDistance)return
                        tried=true
                        const names=panel.selection.includes(fileRow.modelData.name)?panel.selection:[fileRow.modelData.name]
                        fileRow.dragging=panel.dragOut(names)
                    }
                    onReleased:function(mouse){
                        fileRow.dragging=false
                        if(paneDragging){paneDragging=false;panel.paneDrag("drop",panel.selectedItems,mapToItem(null,mouse.x,mouse.y),mouse.modifiers)}
                    }
                    onCanceled:{fileRow.dragging=false;if(paneDragging){paneDragging=false;panel.paneDrag("cancel",[],Qt.point(0,0),0)}}
                    onClicked:function(mouse){fileList.forceActiveFocus();panel.activated();if(mouse.button===Qt.RightButton)panel.menuAt(fileRow.modelData.name);else panel.clickRow(fileRow.modelData.name,mouse.modifiers)}
                    onDoubleClicked:function(mouse){if(mouse.button!==Qt.LeftButton)return;panel.clickRow(fileRow.modelData.name,Qt.NoModifier);panel.openSelected()}
                }
            }
            ScrollBar.vertical:ScrollBar {}
            DropArea {
                id:fileDrop;anchors.fill:parent;enabled:panel.connected;keys:["text/uri-list"]
                // A file dragged out of this panel is not dropped back into it.
                onEntered:function(drag){drag.accepted=!drag.source && Boolean(drag.supportedActions & Qt.CopyAction);if(drag.accepted)drag.accept(Qt.CopyAction)}
                onDropped:function(drop){
                    drop.accepted=false
                    if((drop.supportedActions & Qt.CopyAction) && panel.dropLocalUrls(drop.urls))drop.accept(Qt.CopyAction)
                }
            }
        }
    }
    FilePropertiesDialog {
        id:propertiesDialog
        onRecount:function(recursive){panel.openProperties(recursive)}
        onApply:function(change){const result=panel.applyAttributes(change);if(!result.ok)propertiesDialog.problem=result.error || panel.error}
    }
    IconMenu {id:columnsMenu
        CompactMenuItem {text:"Size (KB)";checkable:true;checked:panel.shownColumns.includes("size");onTriggered:panel.toggleColumn("size")}
        CompactMenuItem {text:"Last modified";checkable:true;checked:panel.shownColumns.includes("modified");onTriggered:panel.toggleColumn("modified")}
        CompactMenuItem {text:"Owner";checkable:true;checked:panel.shownColumns.includes("owner");onTriggered:panel.toggleColumn("owner")}
        CompactMenuItem {text:"Group";checkable:true;checked:panel.shownColumns.includes("group");onTriggered:panel.toggleColumn("group")}
        CompactMenuItem {text:"Access";checkable:true;checked:panel.shownColumns.includes("permissions");onTriggered:panel.toggleColumn("permissions")}
        CompactMenuItem {text:"Type";checkable:true;checked:panel.shownColumns.includes("type");onTriggered:panel.toggleColumn("type")}
        MenuSeparator {}
        CompactMenuItem {objectName:"NameOrderWindows";text:"Names in Windows order (A = a, 2 before 10)";checkable:true;checked:panel.nameOrder==="windows";onTriggered:panel.setNameOrder("windows")}
        CompactMenuItem {objectName:"NameOrderLinux";text:"Names in Linux order (capitals first)";checkable:true;checked:panel.nameOrder==="linux";onTriggered:panel.setNameOrder("linux")}
    }
    RowLayout {visible:panel.sshSelected;Layout.fillWidth:true;Layout.leftMargin:4;Layout.rightMargin:4
        UiCheckBox {text:"Show hidden files";checked:panel.showHidden;onToggled:panel.showHidden=checked;font.pixelSize:AppStyle.Typography.px(10)}
        Item {Layout.fillWidth:true}
        UiLabel {visible:panel.selectedItems.length>1;text:panel.selectedItems.length+" selected";textFormat:Text.PlainText;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#aaaaaa")}
    }
    UiCheckBox {text:"Follow terminal folder";visible:panel.sshSelected && !panel.ftpSelected && !panel.filesOnly && !panel.paneMode && !panel.sftpSessionSelected && !panel.rdpSelected;enabled:panel.connected;checked:!!panel.snapshot.follow_folder;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11);onToggled:{panel.call("follow",{id:panel.activeId,enabled:checked});panel.poll()}}
    UiLabel {visible:panel.sshSelected && !!panel.snapshot.follow_folder;text:panel.snapshot.folder_status || "";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;Layout.leftMargin:6;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#aaaaaa")}
    IconButton {symbol:"copy";text:"Copy Bash folder setup";visible:panel.sshSelected && !!panel.snapshot.follow_folder;enabled:panel.connected;Layout.fillWidth:true;onClicked:{const r=panel.call("folder_setup",{id:panel.activeId});if(r.ok){panel.copyPathRequested(r.command);panel.error="Paste and run at an idle Bash prompt. Applies to this shell only; preserves existing prompt commands."}}}
    UiCheckBox {objectName:"RemoteMonitoring";text:"Remote monitoring";visible:panel.sshSelected && !panel.ftpSelected && !panel.filesOnly && !panel.paneMode && (!panel.rdpSelected || panel.snapshot.monitor_supported===true);enabled:panel.connected;checked:!!(panel.snapshot.monitoring || {}).enabled;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(11);onToggled:{panel.call("monitoring",{id:panel.activeId,enabled:checked});panel.poll()}}
    Rectangle {
        visible:panel.connected && !!panel.snapshot.as_root
        objectName:"rootBanner"
        Layout.fillWidth:true;Layout.leftMargin:4;Layout.rightMargin:4;implicitHeight:rootBannerText.implicitHeight+8;color:AppStyle.Theme.color("#5c2626");radius:2
        UiLabel {id:rootBannerText;anchors.left:parent.left;anchors.right:parent.right;anchors.verticalCenter:parent.verticalCenter;anchors.margins:6;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#ffd9d9");font.bold:true;font.pixelSize:AppStyle.Typography.px(11);text:"Working as root through sudo. Changes here are made as root."}
    }
    IconButton {id:rootSwitch;objectName:"rootSwitch";visible:panel.sshSelected && !panel.ftpSelected && !panel.filesOnly && !panel.rdpSelected && panel.connected;symbol:"key";text:panel.snapshot.as_root?"Reconnect as "+(panel.snapshot.username || "my user"):"Reconnect as root (sudo)…";Layout.fillWidth:true;Layout.leftMargin:4;Layout.rightMargin:4;onClicked:panel.switchUser()}
    UiDialog {id:rootDialog;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(480,parent.width-40);title:"Browse files as root?";standardButtons:Dialog.Yes|Dialog.No
        contentItem:ColumnLayout {
            UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;text:"This reconnects the file browser through sudo. Anything you upload, edit, rename or delete is then done as root, and new files belong to root. Your terminal is not affected, and transfers that are waiting stay paused until you resume them."}
        }
        onAccepted:panel.connectFiles(true)
    }
    // Asks the window for the Transfers page.
    signal transfersRequested()
    TransferQueueView {id:queueView;panel:queueView.parent}
    UiProgressBar {visible:snapshot.phase==="busy" && panel.cancellable(snapshot.job);Layout.fillWidth:true;Layout.margins:4
        readonly property var job:snapshot.job || {}
        readonly property bool removing:panel.deleting(job)
        indeterminate:removing?!job.item_index:job.total===null || job.total===undefined;from:0
        to:removing?Math.max(1,job.item_count || 1):Math.max(1,job.total || 1)
        value:removing?(job.completed || 0):(job.transferred || 0)+(job.skipped_bytes || 0)}
    IconButton {symbol:"stop";text:panel.deleting(snapshot.job)?"Cancel delete":"Cancel transfer";visible:snapshot.phase==="busy" && panel.cancellable(snapshot.job);Layout.fillWidth:true;Layout.margins:4;onClicked:panel.call("cancel",{id:activeId})}
    UiLabel {text:panel.error || (snapshot.phase==="busy" && panel.deleting(snapshot.job) ? panel.deleteText(snapshot.job) : snapshot.phase==="busy" && panel.transferring(snapshot.job) ? panel.transferText(snapshot.job,false) : panel.lastTransfer || (panel.editorJob(snapshot.job) || (panel.rdpSelected && snapshot.phase==="not_connected")?"":snapshot.message) || "");textFormat:Text.PlainText;wrapMode:Text.WrapAtWordBoundaryOrAnywhere;Layout.fillWidth:true;Layout.margins:6;font.pixelSize:AppStyle.Typography.px(10);color:panel.error.length?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#aaaaaa");maximumLineCount:5;elide:Text.ElideRight}
    IconMenu {id:contextMenu;objectName:"fileContextMenu"
        CompactMenuItem {text:"Open folder";icon.source:AppStyle.Theme.icon("folder");icon.color:"transparent";enabled:panel.connected && panel.selectedItems.length<=1 && ["directory","link"].includes(panel.selectedEntry.kind);onTriggered:panel.openSelected()}
        CompactMenuItem {text:panel.selectedItems.length>1?"Download "+panel.selectedItems.length+" items…":panel.selectedEntry.kind==="directory"?"Download folder…":"Download…";icon.source:AppStyle.Theme.icon("download");icon.color:"transparent";enabled:panel.canDownloadSelected;onTriggered:panel.downloadSelected()}
        CompactMenuItem {text:"Edit";icon.source:AppStyle.Theme.icon("edit");icon.color:"transparent";enabled:panel.canEditSelected;onTriggered:panel.editSelected()}
        CompactMenuItem {objectName:"FileCompareChosen";text:panel.twoChosen?"Compare these two files":panel.otherFile?"Compare with \u201c"+panel.otherFile.name+"\u201d in the other pane":"";icon.source:AppStyle.Theme.icon("transfer");icon.color:"transparent";visible:panel.twoChosen || (panel.canEditSelected && !!panel.otherFile);height:visible?implicitHeight:0;onTriggered:panel.compareChosen()}
        CompactMenuItem {objectName:"FileCompareEditor";text:panel.editorFile?"Compare with \u201c"+panel.editorFile.safe(panel.editorFile.fileName)+"\u201d in the editor":"";icon.source:AppStyle.Theme.icon("transfer");icon.color:"transparent";visible:!!panel.editorFile;height:visible?implicitHeight:0;onTriggered:panel.compareWithEditor()}
        CompactMenuItem {text:"Upload files…";icon.source:AppStyle.Theme.icon("upload");icon.color:"transparent";enabled:panel.connected;onTriggered:panel.pickLocal({kind:"upload",target:activeId,directory:snapshot.path})}
        // For the next folder or multiple transfers: copy what links point to, instead of leaving them out.
        CompactMenuItem {objectName:"followLinks";text:panel.followLinks?"Follow links in folder transfers: on":"Follow links in folder transfers: off";icon.source:panel.followLinks?AppStyle.Theme.icon("accept"):AppStyle.Theme.icon("transfer");enabled:!panel.ftpSelected;onTriggered:panel.followLinks=!panel.followLinks}
        CompactMenuItem {text:"Upload folder…";icon.source:AppStyle.Theme.icon("folder");icon.color:"transparent";enabled:panel.connected;onTriggered:panel.pickLocal({kind:"upload_folder",target:activeId,directory:snapshot.path})}
        MenuSeparator {}
        CompactMenuItem {text:"New text file…";icon.source:AppStyle.Theme.icon("document");icon.color:"transparent";enabled:panel.connected;onTriggered:panel.editName("file")}
        CompactMenuItem {objectName:"FileProperties";text:"Properties…";icon.source:AppStyle.Theme.icon("settings");icon.color:"transparent";visible:panel.canChangeAttributes;height:visible?implicitHeight:0;enabled:panel.connected && panel.selectedItems.length>0;onTriggered:panel.openProperties()}
        CompactMenuItem {text:"Rename…";icon.source:AppStyle.Theme.icon("rename");icon.color:"transparent";enabled:panel.connected && panel.selectedItems.length===1;onTriggered:panel.editName("rename")}
        CompactMenuItem {text:panel.selectedItems.length>1?"Delete "+panel.selectedItems.length+" items…":"Delete…";icon.source:AppStyle.Theme.icon("delete");icon.color:"transparent";enabled:panel.connected && panel.selectedItems.length>0;onTriggered:panel.removeSelected()}
        CompactMenuItem {text:panel.selectedItems.length>1?"Copy "+panel.selectedItems.length+" remote paths":"Copy remote path";icon.source:AppStyle.Theme.icon("copy");icon.color:"transparent";enabled:panel.selectedItems.length>0;onTriggered:panel.copyPathRequested(panel.selectedPaths().join("\n"))}
        CompactMenuItem {text:"Disk usage…";icon.source:AppStyle.Theme.icon("view");icon.color:"transparent";visible:panel.canMeasureDisk && panel.selectedItems.length===1 && panel.selectedEntry.kind==="directory";height:visible?implicitHeight:0;onTriggered:panel.measureDisk(panel.join(snapshot.path,panel.selectedName))}
        CompactMenuItem {text:"Refresh";icon.source:AppStyle.Theme.icon("refresh");icon.color:"transparent";enabled:panel.connected;onTriggered:panel.navigate(snapshot.path)}
    }
    // A right click on empty space: what can be done in the folder shown.
    IconMenu {id:folderMenu;objectName:"folderContextMenu"
        CompactMenuItem {text:"Upload files…";icon.source:AppStyle.Theme.icon("upload");enabled:panel.connected;onTriggered:panel.pickLocal({kind:"upload",target:activeId,directory:snapshot.path})}
        CompactMenuItem {text:"Upload folder…";icon.source:AppStyle.Theme.icon("folder");enabled:panel.connected;onTriggered:panel.pickLocal({kind:"upload_folder",target:activeId,directory:snapshot.path})}
        MenuSeparator {}
        CompactMenuItem {text:"New folder…";icon.source:AppStyle.Theme.icon("folder");enabled:panel.connected;onTriggered:panel.editName("mkdir")}
        CompactMenuItem {text:"New text file…";icon.source:AppStyle.Theme.icon("document");enabled:panel.connected;onTriggered:panel.editName("file")}
        MenuSeparator {}
        CompactMenuItem {text:panel.followLinks?"Follow links in folder transfers: on":"Follow links in folder transfers: off";icon.source:panel.followLinks?AppStyle.Theme.icon("accept"):AppStyle.Theme.icon("transfer");enabled:!panel.ftpSelected;onTriggered:panel.followLinks=!panel.followLinks}
        CompactMenuItem {objectName:"FolderProperties";text:"Properties of this folder…";icon.source:AppStyle.Theme.icon("settings");icon.color:"transparent";visible:panel.canChangeAttributes;height:visible?implicitHeight:0;enabled:panel.connected && !!snapshot.path;onTriggered:panel.openFolderProperties()}
        CompactMenuItem {text:"Copy this folder's path";icon.source:AppStyle.Theme.icon("copy");enabled:panel.connected;onTriggered:panel.copyPathRequested(snapshot.path)}
        CompactMenuItem {text:"Disk usage here…";icon.source:AppStyle.Theme.icon("view");visible:panel.canMeasureDisk;height:visible?implicitHeight:0;onTriggered:panel.measureDisk(snapshot.path)}
        CompactMenuItem {text:"Refresh";icon.source:AppStyle.Theme.icon("refresh");enabled:panel.connected;onTriggered:panel.navigate(snapshot.path)}
    }
    // The pane's own bookmarks: folders kept for this computer, or for this server and account.
    property var bookmarks:[]
    property string bookmarkPlace:""
    readonly property bool bookmarked:bookmarks.some(b=>b.path===snapshot.path)
    function loadBookmarks(){const r=call("bookmarks",{id:activeId});bookmarks=r.ok?r.bookmarks:[];bookmarkPlace=r.ok?r.place:"";return r}
    function bookmarkAction(kind,args){const r=call(kind,Object.assign({id:activeId},args||{}));if(r.ok){bookmarks=r.bookmarks;bookmarkPlace=r.place}else error=r.error;return r}
    function keepFolder(name){return bookmarkAction("bookmark_add",{path:snapshot.path,name:name||""})}
    function forgetFolder(path){return bookmarkAction("bookmark_remove",{path:path})}
    function showBookmarks(){loadBookmarks();bookmarkMenu.popup(bookmarkButton,0,bookmarkButton.height)}
    IconMenu {id:bookmarkMenu;objectName:"FilesBookmarkMenu"
        CompactMenuItem {objectName:"BookmarkKeep";text:panel.bookmarked?"Forget this folder":"Keep this folder";icon.source:AppStyle.Theme.icon(panel.bookmarked?"delete":"bookmark");enabled:panel.connected && !!panel.snapshot.path;onTriggered:panel.bookmarked?panel.forgetFolder(panel.snapshot.path):panel.keepFolder("")}
        MenuSeparator {visible:panel.bookmarks.length>0}
        Instantiator {model:panel.bookmarks
            delegate:CompactMenuItem {required property var modelData;objectName:"Bookmark-"+modelData.name;text:modelData.name+"  —  "+modelData.path;icon.source:AppStyle.Theme.icon("folder");onTriggered:panel.navigate(modelData.path)}
            onObjectAdded:function(index,object){bookmarkMenu.insertItem(index+2,object)}
            onObjectRemoved:function(index,object){bookmarkMenu.removeItem(object)}
        }
        MenuSeparator {}
        CompactMenuItem {objectName:"BookmarkManage";text:"Manage bookmarks…";icon.source:AppStyle.Theme.icon("edit");enabled:panel.bookmarks.length>0;onTriggered:{bookmarkManager.chosen=0;bookmarkManager.open()}}
    }
    UiDialog {id:bookmarkManager;objectName:"FilesBookmarkManager";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(520,parent.width-40);title:"Bookmarks";standardButtons:Dialog.Close
        property int chosen:0
        readonly property var current:panel.bookmarks[chosen] || null
        onCurrentChanged:bookmarkName.text=current?current.name:""
        ColumnLayout {anchors.fill:parent;spacing:6
            UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;text:panel.bookmarkPlace==="this-computer"?"Folders kept for this computer.":"Folders kept for "+panel.bookmarkPlace.replace(/^[a-z0-9]+:\/\//,"")+". Only the paths and names are kept."}
            ListView {id:bookmarkList;objectName:"BookmarkList";Layout.fillWidth:true;Layout.preferredHeight:AppStyle.Density.rowHeight*8;clip:true;model:panel.bookmarks;currentIndex:bookmarkManager.chosen
                delegate:Rectangle {required property var modelData;required property int index;width:ListView.view.width;height:AppStyle.Density.rowHeight;color:index===bookmarkManager.chosen?AppStyle.Theme.color("#2f5d8c"):"transparent"
                    UiLabel {anchors.fill:parent;anchors.leftMargin:6;verticalAlignment:Text.AlignVCenter;elide:Text.ElideMiddle;text:parent.modelData.name+"  —  "+parent.modelData.path}
                    MouseArea {anchors.fill:parent;onClicked:bookmarkManager.chosen=parent.index;onDoubleClicked:{panel.navigate(parent.modelData.path);bookmarkManager.close()}}
                }
            }
            RowLayout {Layout.fillWidth:true
                UiTextField {id:bookmarkName;objectName:"BookmarkName";Layout.fillWidth:true;placeholderText:"Name";maximumLength:120;selectByMouse:true;enabled:!!bookmarkManager.current;onAccepted:renameButton.clicked()}
                IconButton {id:renameButton;objectName:"BookmarkRename";symbol:"rename";text:"Rename";enabled:!!bookmarkManager.current && bookmarkName.text.trim().length>0;onClicked:panel.bookmarkAction("bookmark_add",{path:bookmarkManager.current.path,name:bookmarkName.text})}
            }
            RowLayout {Layout.fillWidth:true
                IconButton {objectName:"BookmarkOpen";symbol:"folder";text:"Open";enabled:!!bookmarkManager.current;onClicked:{panel.navigate(bookmarkManager.current.path);bookmarkManager.close()}}
                IconButton {objectName:"BookmarkUp";symbol:"back";text:"Up";enabled:bookmarkManager.chosen>0;onClicked:{if(panel.bookmarkAction("bookmark_shift",{path:bookmarkManager.current.path,up:true}).ok)bookmarkManager.chosen--}}
                IconButton {objectName:"BookmarkDown";symbol:"forward";text:"Down";enabled:bookmarkManager.chosen<panel.bookmarks.length-1;onClicked:{if(panel.bookmarkAction("bookmark_shift",{path:bookmarkManager.current.path,up:false}).ok)bookmarkManager.chosen++}}
                Item {Layout.fillWidth:true}
                IconButton {objectName:"BookmarkRemove";symbol:"delete";text:"Remove";enabled:!!bookmarkManager.current;onClicked:{panel.forgetFolder(bookmarkManager.current.path);bookmarkManager.chosen=Math.max(0,Math.min(bookmarkManager.chosen,panel.bookmarks.length-1))}}
            }
        }
    }
    // Disk use under a folder, measured by the connected system: an SSH connection, not as root.
    readonly property bool canMeasureDisk:connected && !filesOnly && !rdpSelected && !ftpSelected && !snapshot.as_root
    function measureDisk(path){return diskUsage.measure(path)}
    DiskUsageDialog {id:diskUsage;panel:panel}
    LocalPicker {id:localPicker;objectName:"localPicker";manager:panel.manager;property var job:({})
        onPicked:function(paths){panel.pickedLocal(job,paths)}
        onSystemRequested:panel.systemPicker(job)}
    NativeDialogs.FileDialog {id:uploadDialog;property string target:"";property string directory:"";title:"Upload local files";fileMode:NativeDialogs.FileDialog.OpenFiles;onAccepted:{const paths=[];for(let i=0;i<selectedFiles.length;i++)paths.push(panel.manager.local_file_path(selectedFiles[i].toString()));panel.uploadBatch(paths,target,directory)}}
    NativeDialogs.FileDialog {id:downloadDialog;property string target:"";property string remote:"";title:"Save remote file";fileMode:NativeDialogs.FileDialog.SaveFile;onAccepted:panel.submit({op:"download",remote:remote,local:panel.manager.local_file_path(selectedFile.toString()),overwrite:true},target)}
    NativeDialogs.FolderDialog {id:downloadFolderDialog;property string target:"";property string remote:"";property var remotes:[];title:remotes.length?"Download the selected items into":"Download the remote folder into";onAccepted:{const local=panel.manager.local_file_path(selectedFolder.toString());if(remotes.length)panel.downloadBatch(local,target,remotes);else panel.downloadFolder(local,target,remote)}}
    NativeDialogs.FolderDialog {id:folderDialog;property string target:"";property string directory:"";title:"Upload a local folder";onAccepted:panel.uploadBatch([panel.manager.local_file_path(selectedFolder.toString())],target,directory)}
    ToolTip {
        id:fileDetails;parent:Controls.Overlay.overlay;visible:panel.detailRow!==null && panel.detailRow.hovered && panel.visible && panel.connected
        delay:panel.tooltipDelay;timeout:10000;padding:8;width:Math.min(460,Math.max(1,parent.width-24))
        text:panel.detailRow?panel.details(panel.detailRow.modelData):"";font.pixelSize:AppStyle.Typography.px(11)
        x:panel.detailRow?Math.max(12,Math.min(parent.width-width-12,panel.detailRow.mapToItem(parent,Math.min(panel.width,180),0).x)):12
        y:panel.detailRow?Math.max(12,Math.min(parent.height-height-12,panel.detailRow.mapToItem(parent,0,panel.detailRow.height).y+4)):12
        contentItem:UiLabel {text:fileDetails.text;textFormat:Text.PlainText;font:fileDetails.font;color:fileDetails.palette.toolTipText;wrapMode:Text.WrapAtWordBoundaryOrAnywhere;maximumLineCount:12;elide:Text.ElideRight}
    }
    UiDialog {id:conflictDialog;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(540,parent.width-40);title:panel.conflictRequest.local?"Local item already exists":"Remote item already exists";standardButtons:Dialog.NoButton
        onClosed:{panel.seenConflict=panel.conflictTarget+":"+panel.conflictRequest.id;if(!panel.conflictAnswered)panel.call("cancel",{id:panel.conflictTarget})}
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            UiLabel {text:panel.conflictRequest.message || "";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true}
            UiLabel {text:panel.safeName(panel.conflictRequest.local || panel.conflictRequest.remote || "");textFormat:Text.PlainText;wrapMode:Text.WrapAnywhere;Layout.fillWidth:true}
            UiLabel {visible:!!panel.conflictRequest.local;text:"From remote: "+panel.safeName(panel.conflictRequest.remote || "");textFormat:Text.PlainText;wrapMode:Text.WrapAnywhere;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#aaaaaa")}
            UiCheckBox {id:replaceAll;text:"Apply this choice to remaining conflicts in this transfer";Layout.fillWidth:true}
            RowLayout {Layout.alignment:Qt.AlignHCenter
                IconButton {symbol:"accept";text:"Replace";enabled:panel.conflictRequest.can_replace===true;onClicked:panel.resolveConflict("replace",replaceAll.checked)}
                IconButton {text:"Skip";onClicked:panel.resolveConflict("skip",replaceAll.checked)}
                IconButton {symbol:"stop";text:panel.conflictRequest.local?"Cancel download":"Cancel upload";onClicked:panel.resolveConflict("cancel",false)}
            }
        }
    }
    UiDialog {id:nameDialog;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:400;title:panel.mutationKind==="rename"?"Rename remote item":panel.mutationKind==="file"?"New remote text file":"New remote folder";standardButtons:Dialog.NoButton
        contentItem:ColumnLayout {
            UiTextField {id:nameField;Layout.fillWidth:true;maximumLength:512;selectByMouse:true;onAccepted:nameAccept.clicked()}
            UiLabel {text:panel.error;textFormat:Text.PlainText;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#e4b16b")}
            RowLayout {Layout.alignment:Qt.AlignHCenter
                IconButton {id:nameAccept;symbol:"accept";text:"OK";onClicked:panel.submitName()}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:nameDialog.close()}
            }
        }
    }
    UiDialog {id:confirmDialog;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(460,parent.width-40);title:"Confirm file operation";standardButtons:Dialog.NoButton
        contentItem:ColumnLayout {spacing:15
            UiLabel {text:panel.confirmation;textFormat:Text.PlainText;wrapMode:Text.Wrap;Layout.fillWidth:true;maximumLineCount:14;elide:Text.ElideRight}
            RowLayout {Layout.alignment:Qt.AlignHCenter
                IconButton {symbol:"accept";text:panel.pendingOperation.op==="remove_tree"?"Delete":"Confirm";onClicked:panel.confirmPending()}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:confirmDialog.close()}
            }
        }
    }
    UiDialog {id:sharePrompt;objectName:"sharePrompt";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(460,parent.width-40);title:"Sign in to the file shares"
        onClosed:sharePassword.clear()
        ColumnLayout {anchors.fill:parent;spacing:6
            UiLabel {Layout.fillWidth:true;wrapMode:Text.WordWrap;textFormat:Text.PlainText;text:"Password for "+(fallbackUser.text.trim() || "this session's account")+" on the remote computer's Windows file shares."}
            UiTextField {id:sharePassword;objectName:"sharePassword";Layout.fillWidth:true;maximumLength:1024;echoMode:TextInput.Password;selectByMouse:true;onAccepted:panel.shareSignIn(text)}
            UiLabel {text:"Used for this connection only; never saved in session files.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#aaaaaa")}
            RowLayout {Layout.alignment:Qt.AlignRight
                IconButton {symbol:"accept";text:"Continue";onClicked:panel.shareSignIn(sharePassword.text)}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:sharePrompt.close()}
            }
        }
    }
    UiDialog {id:authentication;parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(530,parent.width-40);height:Math.min(420,parent.height-50);title:panel.authRequest.kind==="host_key"?(panel.ftpSelected?"Verify FTP certificate":"Verify SFTP host key"):panel.ftpSelected?"FTP sign-in":"SFTP sign-in";standardButtons:Dialog.NoButton;closePolicy:Popup.CloseOnEscape;enterAccepts:panel.authRequest.kind!=="host_key"
        onClosed:{response.clear();panel.answeredPrompt=panel.authTarget+":"+panel.authRequest.id;if(!panel.authAnswered)panel.call("disconnect",{id:panel.authTarget})}
        contentItem:ColumnLayout {spacing:AppStyle.Density.gap
            UiLabel {text:panel.authRequest.host || "";textFormat:Text.PlainText;font.bold:true;Layout.fillWidth:true}
            ScrollView {Layout.fillWidth:true;Layout.fillHeight:true;clip:true;contentWidth:availableWidth
                UiLabel {text:(panel.authRequest.prompt || "")+(panel.authRequest.fingerprint ? "\n\n"+panel.authRequest.fingerprint : "");textFormat:Text.PlainText;wrapMode:Text.Wrap;width:parent.width}
            }
            UiTextField {id:response;visible:panel.authRequest.kind!=="host_key";Layout.fillWidth:true;maximumLength:8192;selectByMouse:true;echoMode:panel.authRequest.echo ? TextInput.Normal : TextInput.Password;onAccepted:authenticateButton.clicked()}
            UiLabel {visible:panel.authRequest.kind!=="host_key";text:"Used for this connection only; never saved in session files.";textFormat:Text.PlainText;wrapMode:Text.WordWrap;Layout.fillWidth:true;font.pixelSize:AppStyle.Typography.px(10);color:AppStyle.Theme.color("#aaaaaa")}
            RowLayout {Layout.alignment:Qt.AlignHCenter
                IconButton {id:authenticateButton;symbol:"accept";text:panel.authRequest.kind==="host_key"?"Accept once":"Continue";onClicked:panel.submitAuthentication()}
                IconButton {id:rememberServer;objectName:"AcceptAlways";visible:panel.authRequest.kind==="host_key";symbol:"key";text:panel.ftpSelected?"Remember this certificate":"Remember this server";onClicked:panel.answerAuthentication("accept_always")}
                IconButton {symbol:"cancel";text:panel.authRequest.kind==="host_key"?"Reject":"Cancel";onClicked:authentication.close()}
            }
        }
    }
}
