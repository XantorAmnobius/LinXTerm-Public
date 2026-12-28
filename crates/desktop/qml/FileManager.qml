import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// A File tab: two file panes side by side, as in Total Commander or Dolphin's split view. Each pane
// shows this computer or the files of another open tab: SSH, SFTP, FTP, Amazon S3, or RDP with its
// file panel. On this computer the left pane uses the tab's own connection and the right pane a
// second one, so the two can show different folders. Both panes can show one server's files too:
// the right pane then opens a second connection to it, which goes when either tab closes. It signs
// in with what an SSH tab's sign-in holds, and otherwise asks in the pane as the tab did. An SSH pane can switch to root through sudo, as the sidebar's panel does,
// with the same question first.
//
// Copying and moving go through the transfer queue of the connection that does the work, with its
// questions about items that already exist. Between two remote panes the files pass through a
// folder on this computer, in LinXTerm's data, which goes when the tab closes. A move deletes the
// originals only once every item has been copied, none skipped or left out.
//
// Compare lists both panes' folders and everything inside them, and shows what is on one side
// only, newer on one side, or another size. Synchronising copies the items chosen, each the way
// chosen, through the same queues; it replaces older copies and never deletes.
Rectangle {
    id:files
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    color:AppStyle.Theme.color("#1b1b1b")
    property var manager
    property var workspace
    property var tabs:[]
    property string tabId:""
    property var copyText:function(text){}
    // Shows the Transfers page for a pane's own file connection.
    property var showTransfers:function(pane){}
    readonly property var leftPaneItem:leftPane
    property int side:0
    // For each File tab, what each pane shows: "local" or another tab's id.
    property var choices:({})
    property string status:""
    property bool problem:false
    property var plan:null
    property string question:""
    // The person chose to let the server copy by itself, for this copy.
    property bool byServer:false
    // Copies and moves on their way: each waits for its queue item, then for what follows it.
    property var runs:[]
    readonly property var panes:[leftPane,rightPane]
    readonly property var fileProtocols:["ssh","sftp","ftp","s3","file"]
    // Servers that a second connection can reach as their tab does. An RDP tab's files come
    // through one helper link or share, so its files show in one pane.
    readonly property var secondProtocols:["ssh","sftp","ftp","s3"]
    readonly property bool windows:Qt.platform.os==="windows"

    function tab(id){return tabs.find(t=>t.id===id) || ({})}
    function protocolOf(id){return tab(id).protocol || ""}
    function hasFiles(t){return fileProtocols.includes(t.protocol) || String(t.protocol || "").indexOf("rdp")===0}
    function label(protocol){return protocol==="file"?"this computer":protocol==="s3"?"Amazon S3":String(protocol).indexOf("rdp")===0?"RDP":String(protocol).toUpperCase()}
    function localId(index){return index===0?tabId:tabId+"#local"}
    function choiceOf(index){const c=(choices[tabId] || ["local","local"])[index];return c==="local" || tabs.some(t=>t.id===c && t.id!==tabId)?c:"local"}
    // One connection has one folder, so when both panes show one server the right pane has its own.
    function secondId(id){return id+"#second:"+tabId}
    function shared(index){const c=choiceOf(index);return c!=="local" && c===choiceOf(1-index)}
    function paneId(index){const c=choiceOf(index);return c==="local"?localId(index):index===1 && shared(1)?secondId(c):c}
    // A tab for a pane. The one the other pane shows is offered when a second connection can
    // reach its server; the right pane is the one that has it.
    function options(index){
        const other=choiceOf(1-index)
        return [{id:"local",text:"This computer"}].concat(tabs.filter(t=>t.id!==tabId && hasFiles(t) && (t.id!==other || secondProtocols.includes(t.protocol))).map(t=>({id:t.id,text:(tabs.indexOf(t)+1)+". "+t.name+" · "+label(t.protocol)+(t.id===other && index===1?" · second connection":"")})))
    }
    // Both panes on one server: the checks this computer's panes have, since one place is one place.
    function sameServer(){return shared(0)}
    // The Mirror button: the preview closes as the mirror starts.
    function runMirror(){mirrorPreview.close();return synchronise()}
    function choose(index,id){
        const next=Object.assign({},choices),pair=(next[tabId] || ["local","local"]).slice()
        pair[index]=id;next[tabId]=pair;choices=next;say("",false)
    }
    function paneName(index){const c=choiceOf(index);return c==="local"?"this computer":tab(c).name || "the other tab"}
    function isLocal(id){return id===tabId || id===tabId+"#local" || protocolOf(id)==="file"}
    function say(text,bad){status=text;problem=!!bad;if(syncing && bad)syncProblems=syncProblems.concat([text])}
    /// The one file chosen in a pane, which the other pane's menu offers to compare with.
    function chosenFile(pane){return pane.canEditSelected && pane.snapshot.path?{target:pane.activeId,path:pane.join(pane.snapshot.path,pane.selectedName),name:pane.selectedName}:null}
    function paneOf(id){return panes.find(p=>p.activeId===id) || null}
    // What a pane's connection is, for its question: a second connection is to its server's tab.
    function originOf(id){return String(id).split("#")[0]}
    // This computer's files are named in the panes as /C:/Users/… on Windows; transfers want C:/Users/….
    function nativePath(wire){
        if(!windows)return wire
        const m=String(wire).match(/^\/([A-Za-z]:)(\/.*)?$/)
        return m?m[1]+(m[2] || "/"):""
    }
    function folded(path){return windows?path.toLowerCase():path}
    function samePlace(a,b){return folded(a).replace(/\/$/,"")===folded(b).replace(/\/$/,"")}
    function inside(child,parent){return folded(child).startsWith(folded(parent).replace(/\/$/,"")+"/")}
    function count(names){return names.length===1?"“"+leftPane.safeName(names[0])+"”":names.length+" items"}

    // F5 and F6: from the pane in use to the folder the other pane shows.
    function transfer(move){
        say("",false)
        const from=panes[side],to=panes[1-side]
        if(!from.connected || !to.connected){say("Connect both panes first.",true);return false}
        const names=from.selectedItems
        if(!names.length){say("Select the files and folders to "+(move?"move.":"copy."),true);return false}
        const sources=names.map(n=>from.join(from.snapshot.path,n)),dest=to.snapshot.path
        const local=[isLocal(from.activeId),isLocal(to.activeId)]
        if((local[0] && local[1]) || sameServer()){
            if(samePlace(from.snapshot.path,dest)){say("The other pane shows the same folder. Choose another folder there.",true);return false}
            if(sources.some(p=>samePlace(p,dest) || inside(dest,p))){say("A folder cannot go inside itself.",true);return false}
        }
        if((local[0] && sources.some(p=>!nativePath(p).length)) || (local[1] && !nativePath(dest).length)){say("Open a drive first: files cannot go into the list of drives.",true);return false}
        // Between SSH servers, or within one, the server can copy by itself.
        const sshPane=pane=>["ssh","sftp"].includes(protocolOf(originOf(pane.activeId))) && !pane.snapshot.as_root && !pane.snapshot.by_scp
        const serverWay=!local[0] && !local[1] && sshPane(from) && sshPane(to) && sources.every(p=>p.indexOf("/")===0) && dest.indexOf("/")===0
        plan={move:move,from:from.activeId,to:to.activeId,sources:sources,names:names,dest:dest,local:local,fromName:paneName(side),toName:paneName(1-side),serverWay:serverWay,same:sameServer()}
        byServer=false;serverKey.text=""
        question=(move?"Move ":"Copy ")+count(names)+" to "+dest+" on "+plan.toName+"?"
            +(!local[0] && !local[1] && !serverWay?"\n\nThey pass through a folder on this computer on the way.":"")
            +(move?"\n\nThey are deleted from "+plan.fromName+" only once every one has been copied. If any is skipped or left out, nothing is deleted.":"")
        confirmDialog.open()
        return true
    }
    // Dragging between the panes: dropped on the other pane, rows are copied to the folder it shows,
    // or moved with Shift held, after the same question as F5 and F6.
    property int dragFrom:-1
    property int dragOver:-1
    property string dragText:""
    property point dragAt:Qt.point(0,0)
    function paneAt(point){
        const frames=[frame0,frame1]
        for(let i=0;i<2;i++){const p=frames[i].mapFromItem(null,point.x,point.y);if(p.x>=0 && p.y>=0 && p.x<frames[i].width && p.y<frames[i].height)return i}
        return -1
    }
    function dragged(index,phase,names,point,modifiers){
        if(phase==="cancel" || !names.length){dragFrom=-1;dragOver=-1;return false}
        const over=paneAt(point),move=!!(modifiers & Qt.ShiftModifier),there=over===1-index
        dragFrom=index;dragOver=over;dragAt=files.mapFromItem(null,point.x,point.y)
        dragText=there?(move?"Move ":"Copy ")+count(names)+" to "+paneName(over):count(names)+(move?" · move":"")
        if(phase!=="drop")return true
        dragFrom=-1;dragOver=-1
        if(!there)return false
        side=index
        return transfer(move)
    }
    function queueOn(id,operation){
        const pane=paneOf(id)
        if(!pane)return {ok:false,error:"The pane no longer shows that connection."}
        return pane.submit(operation,id)
    }
    function begin(){
        const p=plan;plan=null;confirmDialog.close()
        if(!p)return false
        return start(p)
    }
    function start(p){
        let run
        const conflicts=p.conflicts || "ask"
        if(p.byServer){
            const asked={id:p.from,sources:p.sources,destination:p.dest,to:p.same?"":p.to,identity:p.identity || ""}
            const started=JSON.parse(manager.sftp_action("server_copy",JSON.stringify(asked),""))
            if(!started.ok){say((p.move?"Not moved: ":"Not copied: ")+started.error,true);return false}
            run={step:"server",runner:p.from,job:started.job_id,plan:p}
            runs=runs.concat([run])
            say((p.same?"The server is copying ":"The server is sending ")+count(p.names)+" to "+p.toName+"…",false)
            return true
        }
        if(p.local[0])run={step:"copy",runner:p.to,operation:{op:"upload_batch",locals:p.sources.map(nativePath),remote:p.dest,conflicts:conflicts}}
        else if(p.local[1])run={step:"copy",runner:p.from,operation:{op:"download_batch",remotes:p.sources,local:nativePath(p.dest),conflicts:conflicts}}
        else{
            const folder=JSON.parse(manager.sftp_action("drag_folder",JSON.stringify({id:tabId}),""))
            if(!folder.ok){say(folder.error,true);return false}
            run={step:"stage",runner:p.from,staging:folder.path,operation:{op:"download_batch",remotes:p.sources,local:folder.path,conflicts:"error"}}
        }
        const queued=queueOn(run.runner,run.operation)
        if(!queued.ok){say(queued.error,true);return false}
        run.plan=p;run.item=queued.item;runs=runs.concat([run])
        say((p.move?"Moving ":"Copying ")+count(p.names)+" to "+p.toName+"…",false)
        return true
    }
    function itemOf(run){
        const result=JSON.parse(manager.sftp_action("queue_status",JSON.stringify({id:run.runner}),""))
        return result.ok?(result.queue.items || []).find(i=>i.id===run.item) || null:null
    }
    function incomplete(item){return item.skipped || item.not_copied}
    // One step of a copy or move; true while it has more to do.
    function advance(run){
        const p=run.plan,verb=p.move?"Moved ":"Copied "
        if(run.step==="server"){
            const status=JSON.parse(manager.sftp_action("status",JSON.stringify({id:run.runner}),""))
            const job=status.ok?status.job || {}:{}
            if(!status.ok){say("Not copied: "+status.error,true);return false}
            if(job.id<run.job)return true
            if(job.id>run.job){say("The server's copy ended while the pane did something else. Refresh to see what arrived.",false);return false}
            if(job.state==="running" || job.state==="waiting")return true
            if(job.state!=="complete"){say((p.move?"Not moved: ":"Not copied: ")+job.message,true);return false}
            const target=paneOf(p.to)
            if(target && samePlace(target.snapshot.path,p.dest))target.navigate(p.dest)
            if(!p.move){say(job.message,false);return false}
            run.step="delete";run.since=Date.now()
            return true
        }
        if(["copy","stage","upload"].includes(run.step)){
            const item=itemOf(run)
            if(!item){say("The transfer left the queue before it finished.",true);return false}
            if(item.state==="waiting" || item.state==="running")return true
            if(item.state!=="complete"){say((p.move?"Not moved: ":"Not copied: ")+item.message,true);return false}
            if(run.step==="stage"){
                if(incomplete(item)){say("Not copied: "+(item.skipped+item.not_copied)+" items could not be fetched to pass on.",true);return false}
                const queued=queueOn(p.to,{op:"upload_batch",locals:p.names.map(n=>run.staging.replace(/[\\/]$/,"")+"/"+n),remote:p.dest,conflicts:p.conflicts || "ask"})
                if(!queued.ok){say("Not copied: "+queued.error,true);return false}
                run.step="upload";run.runner=p.to;run.item=queued.item
                return true
            }
            // A download lands on this computer, whose pane does not know it changed.
            const target=paneOf(p.to)
            if(target && p.local[1] && !p.local[0] && samePlace(target.snapshot.path,p.dest))target.navigate(p.dest)
            if(!p.move){say(verb+count(p.names)+" to "+p.toName+(item.skipped?"; "+item.skipped+" skipped.":"."),false);return false}
            if(incomplete(item)){say("Copied, but "+(item.skipped+item.not_copied)+" items were skipped or left out, so nothing was deleted from "+p.fromName+".",true);return false}
            run.step="delete";run.since=Date.now()
            return true
        }
        if(run.step==="delete"){
            const source=paneOf(p.from)
            if(!source){say("Copied, but not deleted from "+p.fromName+": the pane no longer shows it.",true);return false}
            // Said before it starts: it can end while it is being started, and another move that
            // waits to delete from the same pane must not take its result.
            run.step="deleting"
            const started=source.removeMoved(p.sources)
            if(started.ok)return true
            run.step="delete"
            if(String(started.error).indexOf("Wait for the current")>=0 && Date.now()-run.since<60000)return true
            say("Copied, but not deleted from "+p.fromName+": "+started.error,true)
            return false
        }
        if(run.step==="deleting" && run.removal){
            if(run.removal.ok)say("Moved "+count(p.names)+" to "+p.toName+".",false)
            else say("Copied, but not deleted from "+p.fromName+": "+run.removal.message,true)
            return false
        }
        return run.step==="deleting"
    }
    // The source pane's delete ended. It can end while the delete is being started, so the result
    // is kept for the next step rather than acted on here.
    function removed(id,ok,message){
        // A mirror's deletions ended.
        if(mirrorDeleting && mirrorDeleting.id===id){
            const done=mirrorDeleting;mirrorDeleting=null
            if(ok){
                mirrorDeleted=mirrorDeleted.concat([done])
                if(mirrorPending.length){deleteMirrored();return}
                say((mirrorDeleted.length===1?"Mirrored to "+done.name:"Synchronised")+": "+syncCount+(syncCount===1?" item":" items")+" copied, "+mirrorDeleted.reduce((n,d)=>n+d.count,0)+" deleted.",false)
            }else say("Copied, but the items only on "+done.name+" were not deleted: "+message,true)
            panes.forEach(p=>{if(p.connected)p.navigate(p.snapshot.path)})
            return
        }
        const run=runs.find(r=>r.step==="deleting" && r.plan.from===id && !r.removal)
        if(run)run.removal={ok:ok,message:message}
    }
    Timer {interval:300;repeat:true;running:files.runs.length>0;onTriggered:{files.runs=files.runs.filter(r=>files.advance(r));if(files.syncing && !files.runs.length)files.synced()}}

    // Comparing the two panes' folders, and synchronising them.
    property var comparing:null
    property var compared:null
    property var choices_:[]
    property bool syncing:false
    /// Mirroring: the deletions chosen, for each side that has some, made after the copies; the one
    /// running, and those made.
    property var mirrorPending:[]
    property var mirrorDeleting:null
    property var mirrorDeleted:[]
    property bool mirrorUnderstood:false
    property var syncProblems:[]
    property int syncCount:0
    readonly property var stateNames:({left_only:"Only on the left",right_only:"Only on the right",left_newer:"Newer on the left",right_newer:"Newer on the right",size_differs:"Same time, another size",kind_differs:"A file on one side, a folder on the other"})
    function defaultWay(state){return state==="left_only" || state==="left_newer"?"right":state==="right_only" || state==="right_newer"?"left":""}
    function compareFolders(){
        say("",false)
        const left=panes[0],right=panes[1]
        if(!left.connected || !right.connected){say("Connect both panes first.",true);return false}
        if((sameServer() || (isLocal(left.activeId) && isLocal(right.activeId))) && samePlace(left.snapshot.path,right.snapshot.path)){say("Both panes show the same folder. Choose another folder in one of them.",true);return false}
        if([left,right].some(p=>isLocal(p.activeId) && !nativePath(p.snapshot.path).length)){say("Open a drive first: the list of drives cannot be compared.",true);return false}
        const a=left.submit({op:"tree",path:left.snapshot.path})
        if(!a.ok){say("Cannot list the left folder: "+a.error,true);return false}
        const b=right.submit({op:"tree",path:right.snapshot.path})
        if(!b.ok){say("Cannot list the right folder: "+b.error,true);return false}
        comparing={left:left.activeId,right:right.activeId,leftJob:a.job_id,rightJob:b.job_id,leftName:paneName(0),rightName:paneName(1)}
        say("Comparing "+left.snapshot.path+" with "+right.snapshot.path+"…",false)
        return true
    }
    function readComparison(){
        const c=comparing
        if(!c)return
        if(paneOf(c.left)!==panes[0] || paneOf(c.right)!==panes[1]){comparing=null;say("A pane changed while comparing. Compare again.",true);return}
        const fold=windows && (isLocal(c.left) || isLocal(c.right))
        const result=JSON.parse(manager.sftp_action("compare",JSON.stringify({id:c.left,right:c.right,left_job:c.leftJob,right_job:c.rightJob,fold_case:fold}),""))
        if(!result.ok){comparing=null;say("Not compared: "+result.error,true);return}
        if(result.waiting)return
        comparing=null
        compared=Object.assign({},result,{leftId:c.left,rightId:c.right,leftName:c.leftName,rightName:c.rightName})
        choices_=result.differences.map(d=>defaultWay(d.state))
        say(result.differences.length?result.differences.length+(result.differences.length===1?" difference":" differences")+" between the folders.":"The folders hold the same items.",false)
        compareDialog.open()
    }
    Timer {interval:300;repeat:true;running:!!files.comparing;onTriggered:files.readComparison()}
    function chooseAll(way){
        const c=compared
        if(!c)return
        choices_=c.differences.map(d=>d.state==="kind_differs"?"":way==="newer"?defaultWay(d.state):way==="right"?(d.left?"right":""):way==="left"?(d.right?"left":""):"")
    }
    function setWay(index,way){const next=choices_.slice();next[index]=way;choices_=next}
    function wayAllowed(d,way){return d.state!=="kind_differs" && (way===""?true:way==="right"?!!d.left:way==="left"?!!d.right:way==="delete_right"?!!d.right && !d.left:way==="delete_left"?!!d.left && !d.right:false)}
    readonly property int chosenCount:choices_.filter(w=>w.length).length
    // Each chosen item is copied from its side into the same place on the other: items in one
    // folder go together, and replacing an older copy does not ask.
    function synchronise(){
        const c=compared
        if(!c || !chosenCount)return false
        if(paneOf(c.leftId)!==panes[0] || paneOf(c.rightId)!==panes[1]){say("A pane changed since comparing. Compare again.",true);compareDialog.close();return false}
        const roots=[c.left_root,c.right_root],ids=[c.leftId,c.rightId],names=[c.leftName,c.rightName]
        const groups={}
        const doomed={0:[],1:[]}
        c.differences.forEach((d,i)=>{
            const way=choices_[i]
            if(!wayAllowed(d,way) || !way)return
            if(way.indexOf("delete_")===0){doomed[way==="delete_left"?0:1].push(d.path);return}
            const from=way==="right"?0:1,parent=d.path.indexOf("/")>=0?d.path.slice(0,d.path.lastIndexOf("/")):""
            const replace=["left_newer","right_newer","size_differs"].includes(d.state)
            const key=from+"|"+replace+"|"+parent
            if(!groups[key])groups[key]={from:from,replace:replace,parent:parent,paths:[]}
            groups[key].paths.push(d.path)
        })
        compareDialog.close()
        const joinRoot=(root,rest)=>rest.length?root.replace(/\/$/,"")+"/"+rest:root
        mirrorDeleted=[]
        mirrorPending=[0,1].filter(side=>doomed[side].length).map(side=>({id:ids[side],name:names[side],paths:doomed[side].map(path=>joinRoot(roots[side],path))}))
        syncing=true;syncProblems=[];syncCount=chosenCount-doomed[0].length-doomed[1].length
        let started=0
        for(const g of Object.values(groups)){
            const to=1-g.from,join=(root,rest)=>rest.length?root.replace(/\/$/,"")+"/"+rest:root
            const p={move:false,from:ids[g.from],to:ids[to],sources:g.paths.map(path=>join(roots[g.from],path)),names:g.paths.map(path=>path.split("/").pop()),
                dest:join(roots[to],g.parent),local:[isLocal(ids[g.from]),isLocal(ids[to])],fromName:names[g.from],toName:names[to],conflicts:g.replace?"replace":"ask"}
            if(start(p))started++
        }
        if(!started && mirrorPending.length){syncing=false;synced();compared=null;return true}
        if(!started){syncing=false;if(!syncProblems.length)say("Nothing was synchronised.",true);return false}
        say("Synchronising "+syncCount+(syncCount===1?" item…":" items…"),false)
        compared=null
        return true
    }
    function synced(){
        syncing=false
        // A mirror deletes what only the matched side has, once the copies are done.
        // Not when a copy failed: what is only there may be all that is left of what was to be copied,
        // a file renamed on the other side for instance.
        if(mirrorPending.length && syncProblems.length){
            mirrorPending=[]
            say("Not everything was copied, so nothing was deleted: "+syncProblems[syncProblems.length-1],true)
        }else if(mirrorPending.length){deleteMirrored();return}
        else if(syncProblems.length)say("Synchronised, with problems: "+syncProblems[syncProblems.length-1],true)
        else say("Synchronised "+syncCount+(syncCount===1?" item.":" items."),false)
        panes.forEach(p=>{if(p.connected)p.navigate(p.snapshot.path)})
    }
    function deleteMirrored(){
        const job=mirrorPending[0];mirrorPending=mirrorPending.slice(1)
        const pane=paneOf(job.id)
        if(!pane){mirrorPending=[];say("Copied, but "+job.name+" is no longer shown, so nothing was deleted there.",true);return}
        mirrorDeleting={id:job.id,name:job.name,count:job.paths.length}
        const started=pane.removeMoved(job.paths)
        if(!started.ok){mirrorDeleting=null;mirrorPending=[];say("Copied, but nothing was deleted on "+job.name+": "+started.error,true);return}
        if(mirrorDeleting)say("Deleting "+job.paths.length+(job.paths.length===1?" item":" items")+" only on "+job.name+"…",false)
    }
    function wayText(way){return way==="right"?"Copy to the right →":way==="left"?"← Copy to the left":way==="delete_right"?"Delete on the right ✕":way==="delete_left"?"✕ Delete on the left":"Leave"}
    /// The choices that make one side match the other: copies to it, and deletions of what only it has.
    function mirror(toRight){
        const c=compared
        if(!c)return
        choices_=c.differences.map(d=>d.state==="kind_differs"?"":toRight?(d.left?"right":"delete_right"):(d.right?"left":"delete_left"))
        mirrorUnderstood=false;mirrorPreview.toRight=toRight;mirrorPreview.open()
    }
    /// Whether every copy chosen goes to the side that is made to match.
    function mirrorCopiesOneWay(toRight){return !choices_.some(way=>way===(toRight?"left":"right"))}
    readonly property bool deletesBothSides:deletions.some(d=>!d.left) && deletions.some(d=>!d.right)
    readonly property var deletions:compared?compared.differences.filter((d,i)=>(choices_[i] || "").indexOf("delete_")===0):[]
    function sideText(entry){
        if(!entry)return "—"
        const when=entry.modified?new Date(entry.modified*1000).toLocaleString(Qt.locale(),Locale.ShortFormat):""
        return entry.kind==="directory"?"Folder":entry.kind==="file"?(entry.size!==null && entry.size!==undefined?Number(entry.size).toLocaleString(Qt.locale(),"f",0)+" B":"")+(when?" · "+when:""):entry.kind}

    function switchSide(){side=1-side;panes[side].focusList()}
    function paneKey(index,key){
        side=index
        if(key===Qt.Key_Tab || key===Qt.Key_Backtab)switchSide()
        else if(key===Qt.Key_F5)transfer(false)
        else if(key===Qt.Key_F6)transfer(true)
        else if(key===Qt.Key_F7)panes[index].editName("mkdir")
        else if(key===Qt.Key_F8)panes[index].removeSelected()
    }
    // Opening a file: on this computer, in the program the system uses for it; elsewhere, in the editor.
    function opened(index,path){
        const pane=panes[index]
        if(isLocal(pane.activeId)){const local=nativePath(path);if(local.length)Qt.openUrlExternally(pane.fileUrl(local))}
        else pane.editSelected()
    }
    // The second local pane, and a second connection to a server, connect when first shown; the
    // tab's own connection is opened with the tab.
    function connectLocal(){
        if(!visible || !tabId.length || (choiceOf(1)!=="local" && !shared(1)))return
        if(shared(1)){
            const own=JSON.parse(manager.sftp_action("status",JSON.stringify({id:choiceOf(1)}),""))
            if(!own.ok || own.phase!=="ready")return
        }
        const state=JSON.parse(manager.sftp_action("status",JSON.stringify({id:paneId(1)}),""))
        if(state.ok && state.phase==="not_connected")rightPane.connectFiles()
    }
    // A second connection waits for its tab's own to be signed in.
    Timer {interval:1000;repeat:true;running:files.visible && files.shared(1) && !rightPane.connected;onTriggered:files.connectLocal()}
    onVisibleChanged:{if(visible){connectLocal();panes[side].focusList()}}
    onTabIdChanged:{side=0;say("",false);Qt.callLater(connectLocal)}
    onChoicesChanged:Qt.callLater(connectLocal)

    ColumnLayout {
        anchors.fill:parent;anchors.margins:4;spacing:4
        SplitView {
            id:split;Layout.fillWidth:true;Layout.fillHeight:true;orientation:Qt.Horizontal
            Rectangle {
                id:frame0;objectName:"FilePaneFrame0"
                SplitView.preferredWidth:split.width/2;SplitView.minimumWidth:220
                color:"transparent";radius:2;border.width:files.dragOver===0 && files.dragFrom===1?2:1;border.color:files.dragOver===0 && files.dragFrom===1?AppStyle.Theme.color("#8fc4e8"):files.side===0?AppStyle.Theme.color("#6387a0"):AppStyle.Theme.color("#3a3a3a")
                ColumnLayout {
                    anchors.fill:parent;anchors.margins:2;spacing:2
                    UiComboBox {
                        id:choice0;objectName:"FilePaneChoice0";Layout.fillWidth:true
                        model:files.options(0);textRole:"text"
                        currentIndex:Math.max(0,model.findIndex(o=>o.id===files.choiceOf(0)))
                        onActivated:function(i){files.choose(0,model[i].id);files.side=0}
                    }
                    SftpPanel {
                        id:leftPane;paneMode:true;otherFile:files.chosenFile(rightPane);onTransfersRequested:files.showTransfers(leftPane);manager:files.manager;workspace:files.workspace
                        Layout.fillWidth:true;Layout.fillHeight:true
                        activeId:files.tabId.length?files.paneId(0):""
                        sshSelected:files.tabId.length>0
                        ftpSelected:files.protocolOf(activeId)==="ftp"
                        sftpSessionSelected:files.protocolOf(activeId)==="sftp"
                        rdpSelected:files.protocolOf(activeId).indexOf("rdp")===0
                        filesOnly:files.isLocal(activeId) || ["ftp","s3"].includes(files.protocolOf(activeId))
                        onActivated:files.side=0
                        onPaneKey:function(key){files.paneKey(0,key)}
                        onPaneDrag:function(phase,names,at,modifiers){files.dragged(0,phase,names,at,modifiers)}
                        onFileOpened:function(path){files.opened(0,path)}
                        onMoveRemoved:function(ok,message){files.removed(activeId,ok,message)}
                        onCopyPathRequested:function(path){files.copyText(path)}
                    }
                }
            }
            Rectangle {
                id:frame1;objectName:"FilePaneFrame1"
                SplitView.preferredWidth:split.width/2;SplitView.minimumWidth:220
                color:"transparent";radius:2;border.width:files.dragOver===1 && files.dragFrom===0?2:1;border.color:files.dragOver===1 && files.dragFrom===0?AppStyle.Theme.color("#8fc4e8"):files.side===1?AppStyle.Theme.color("#6387a0"):AppStyle.Theme.color("#3a3a3a")
                ColumnLayout {
                    anchors.fill:parent;anchors.margins:2;spacing:2
                    UiComboBox {
                        id:choice1;objectName:"FilePaneChoice1";Layout.fillWidth:true
                        model:files.options(1);textRole:"text"
                        currentIndex:Math.max(0,model.findIndex(o=>o.id===files.choiceOf(1)))
                        onActivated:function(i){files.choose(1,model[i].id);files.side=1}
                    }
                    SftpPanel {
                        id:rightPane;paneMode:true;otherOnLeft:true;otherFile:files.chosenFile(leftPane);onTransfersRequested:files.showTransfers(rightPane);manager:files.manager;workspace:files.workspace
                        Layout.fillWidth:true;Layout.fillHeight:true
                        activeId:files.tabId.length?files.paneId(1):""
                        sshSelected:files.tabId.length>0
                        ftpSelected:files.protocolOf(activeId)==="ftp"
                        sftpSessionSelected:files.protocolOf(activeId)==="sftp"
                        rdpSelected:files.protocolOf(activeId).indexOf("rdp")===0
                        filesOnly:files.isLocal(activeId) || ["ftp","s3"].includes(files.protocolOf(activeId))
                        onActivated:files.side=1
                        onPaneKey:function(key){files.paneKey(1,key)}
                        onPaneDrag:function(phase,names,at,modifiers){files.dragged(1,phase,names,at,modifiers)}
                        onFileOpened:function(path){files.opened(1,path)}
                        onMoveRemoved:function(ok,message){files.removed(activeId,ok,message)}
                        onCopyPathRequested:function(path){files.copyText(path)}
                    }
                }
            }
        }
        RowLayout {
            Layout.fillWidth:true;spacing:2
            IconButton {objectName:"FileEdit";symbol:"edit";text:"F4 Edit";implicitHeight:AppStyle.Density.height;enabled:files.panes[files.side].canEditSelected;onClicked:files.panes[files.side].editSelected()}
            IconButton {objectName:"FileCopy";symbol:"copy";text:"F5 Copy";implicitHeight:AppStyle.Density.height;onClicked:files.transfer(false)}
            IconButton {objectName:"FileMove";symbol:"transfer";text:"F6 Move";implicitHeight:AppStyle.Density.height;onClicked:files.transfer(true)}
            IconButton {objectName:"FileNewFolder";symbol:"folder";text:"F7 New folder";implicitHeight:AppStyle.Density.height;enabled:files.panes[files.side].connected;onClicked:files.panes[files.side].editName("mkdir")}
            IconButton {objectName:"FileDelete";symbol:"delete";text:"F8 Delete";implicitHeight:AppStyle.Density.height;enabled:files.panes[files.side].selectedItems.length>0;onClicked:files.panes[files.side].removeSelected()}
            IconButton {objectName:"FileCompare";symbol:"view";text:"Compare";implicitHeight:AppStyle.Density.height;enabled:!files.comparing && !files.syncing;onClicked:files.compareFolders()}
            PlainLabel {
                objectName:"FileStatus";Layout.fillWidth:true;Layout.leftMargin:6;elide:Text.ElideRight
                text:files.status.length?files.status:"Tab switches pane · Enter opens · Backspace goes up · Ctrl+R refreshes · drag to copy, Shift+drag to move"
                color:files.problem?AppStyle.Theme.color("#e4b16b"):AppStyle.Theme.color("#aaaaaa");font.pixelSize:AppStyle.Typography.px(11)
            }
        }
    }
    // What is being dragged, beside the pointer.
    Rectangle {
        objectName:"FileDragLabel";visible:files.dragFrom>=0;z:20
        x:Math.min(files.dragAt.x+14,files.width-width-4);y:Math.min(files.dragAt.y+12,files.height-height-4)
        width:dragLabel.implicitWidth+16;height:dragLabel.implicitHeight+8;radius:3
        color:files.dragOver===1-files.dragFrom?AppStyle.Theme.color("#2d4656"):AppStyle.Theme.color("#2b2b2b");border.color:files.dragOver===1-files.dragFrom?AppStyle.Theme.color("#8fc4e8"):AppStyle.Theme.color("#555555")
        PlainLabel {id:dragLabel;anchors.centerIn:parent;text:files.dragText;font.pixelSize:AppStyle.Typography.px(11)}
    }
    UiDialog {
        id:compareDialog;objectName:"FileCompareDialog";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
        width:Math.min(980,parent ? parent.width-40 : 980);height:Math.min(620,parent ? parent.height-40 : 620)
        title:"Compare folders";standardButtons:Dialog.NoButton
        contentItem:ColumnLayout {
            spacing:8
            PlainLabel {
                Layout.fillWidth:true;wrapMode:Text.WrapAnywhere;maximumLineCount:3;elide:Text.ElideRight
                text:files.compared?"Left: "+files.compared.left_root+" on "+files.compared.leftName+" ("+files.compared.left_items+" items)\nRight: "+files.compared.right_root+" on "+files.compared.rightName+" ("+files.compared.right_items+" items)":""
            }
            RowLayout {
                spacing:4
                IconButton {objectName:"CompareNewer";text:"Newer and missing, both ways";onClicked:files.chooseAll("newer")}
                IconButton {objectName:"CompareRight";text:"Everything to the right";onClicked:files.chooseAll("right")}
                IconButton {objectName:"CompareLeft";text:"Everything to the left";onClicked:files.chooseAll("left")}
                IconButton {objectName:"CompareNone";text:"Leave all";onClicked:files.chooseAll("")}
                IconButton {objectName:"CompareMirrorRight";symbol:"forward";text:"Mirror to the right…";onClicked:files.mirror(true)}
                IconButton {objectName:"CompareMirrorLeft";symbol:"back";text:"Mirror to the left…";onClicked:files.mirror(false)}
            }
            RowLayout {
                Layout.fillWidth:true;Layout.rightMargin:16;spacing:8
                PlainLabel {text:"Item";Layout.fillWidth:true;Layout.preferredWidth:3;Layout.leftMargin:4;font.bold:true}
                PlainLabel {text:"Difference";Layout.preferredWidth:170;font.bold:true}
                PlainLabel {text:"Left";Layout.preferredWidth:190;font.bold:true}
                PlainLabel {text:"Right";Layout.preferredWidth:190;font.bold:true}
                PlainLabel {text:"Synchronise";Layout.preferredWidth:180;font.bold:true}
            }
            ListView {
                id:differenceList;objectName:"FileDifferences"
                Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                model:files.compared?files.compared.differences:[]
                ScrollBar.vertical:ScrollBar {}
                delegate:Rectangle {
                    required property var modelData
                    required property int index
                    width:differenceList.width-12;height:AppStyle.Density.rowHeight+4
                    color:index%2?AppStyle.Theme.color("#232323"):"transparent"
                    RowLayout {
                        anchors.fill:parent;anchors.leftMargin:4;anchors.rightMargin:4;spacing:8
                        FileIcon {Layout.preferredWidth:16;Layout.preferredHeight:16;manager:files.manager;name:modelData.path.split("/").pop();kind:(modelData.left || modelData.right).kind}
                        PlainLabel {text:modelData.path;Layout.fillWidth:true;Layout.preferredWidth:3;elide:Text.ElideMiddle}
                        PlainLabel {text:files.stateNames[modelData.state] || modelData.state;Layout.preferredWidth:170;color:AppStyle.Theme.color("#c9b47a");elide:Text.ElideRight}
                        PlainLabel {text:files.sideText(modelData.left);Layout.preferredWidth:190;elide:Text.ElideRight;color:AppStyle.Theme.color("#aaaaaa")}
                        PlainLabel {text:files.sideText(modelData.right);Layout.preferredWidth:190;elide:Text.ElideRight;color:AppStyle.Theme.color("#aaaaaa")}
                        UiComboBox {
                            Layout.preferredWidth:180
                            enabled:modelData.state!=="kind_differs"
                            model:["right","left","delete_right","delete_left",""].filter(w=>files.wayAllowed(modelData,w)).map(w=>files.wayText(w))
                            currentIndex:Math.max(0,["right","left","delete_right","delete_left",""].filter(w=>files.wayAllowed(modelData,w)).indexOf(files.choices_[index] || ""))
                            onActivated:function(i){files.setWay(index,["right","left","delete_right","delete_left",""].filter(w=>files.wayAllowed(modelData,w))[i])}
                        }
                    }
                }
            }
            PlainLabel {
                Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#aaaaaa")
                text:"Synchronising copies each chosen item to the other side, replacing an older copy there; it deletes only what you chose to delete, after a preview. Between two servers, items pass through a folder on this computer."
            }
            RowLayout {
                Layout.alignment:Qt.AlignHCenter
                IconButton {objectName:"CompareSync";symbol:"accept";text:"Synchronise "+files.chosenCount+(files.chosenCount===1?" item":" items");enabled:files.chosenCount>0;onClicked:files.deletions.length?(files.mirrorUnderstood=false,mirrorPreview.toRight=files.deletions.some(d=>!d.left),mirrorPreview.open()):files.synchronise()}
                IconButton {symbol:"cancel";text:"Close";onClicked:compareDialog.close()}
            }
        }
    }
    // Before anything is deleted: every item that goes, by name, and a tick that says so.
    UiDialog {
        id:mirrorPreview;objectName:"MirrorPreview";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
        property bool toRight:true
        width:Math.min(700,parent ? parent.width-40 : 700);height:Math.min(520,parent ? parent.height-40 : 520)
        title:"Mirror: what is deleted";standardButtons:Dialog.NoButton
        readonly property string target:files.compared?(toRight?files.compared.rightName:files.compared.leftName):""
        contentItem:ColumnLayout {
            spacing:8
            PlainLabel {
                Layout.fillWidth:true;wrapMode:Text.WordWrap
                readonly property int copies:files.chosenCount-files.deletions.length
                text:files.deletesBothSides?(copies===1?"1 item is":copies+" items are")+" copied, and these "+files.deletions.length+" items are deleted, each on the side that has it:"
                    :(copies===1?"1 item is":copies+" items are")+" copied"+(files.mirrorCopiesOneWay(mirrorPreview.toRight)?" to "+mirrorPreview.target:"")+", and "+(files.deletions.length===1?"this item, which only it has, is":"these "+files.deletions.length+" items, which only it has, are")+" deleted there:"
            }
            ListView {
                id:doomedList;objectName:"MirrorDeletions"
                Layout.fillWidth:true;Layout.fillHeight:true;clip:true;model:files.deletions
                ScrollBar.vertical:ScrollBar {}
                delegate:PlainLabel {required property var modelData;width:doomedList.width-12;elide:Text.ElideMiddle;color:AppStyle.Theme.color("#f08a7a");text:"✕ "+modelData.path+((modelData.left || modelData.right).kind==="directory"?"  (a folder, with what is in it)":"")+(files.deletesBothSides && files.compared?"  on "+(modelData.left?files.compared.leftName:files.compared.rightName):"")}
            }
            UiCheckBox {objectName:"MirrorUnderstood";text:"I understand that "+files.deletions.length+(files.deletions.length===1?" item is":" items are")+" deleted"+(files.deletesBothSides?".":" on "+mirrorPreview.target+".");checked:files.mirrorUnderstood;onToggled:files.mirrorUnderstood=checked}
            RowLayout {
                Layout.alignment:Qt.AlignHCenter
                IconButton {objectName:"MirrorRun";symbol:"accept";text:"Mirror";enabled:files.mirrorUnderstood || !files.deletions.length;onClicked:files.runMirror()}
                IconButton {symbol:"cancel";text:"Back";onClicked:mirrorPreview.close()}
            }
        }
    }
    UiDialog {
        id:confirmDialog;objectName:"FileTransferQuestion";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
        width:Math.min(520,parent ? parent.width-40 : 520);title:files.plan && files.plan.move?"Move":"Copy";standardButtons:Dialog.NoButton
        onClosed:files.plan=null
        contentItem:ColumnLayout {
            spacing:15
            UiLabel {text:files.question;textFormat:Text.PlainText;wrapMode:Text.Wrap;Layout.fillWidth:true;maximumLineCount:14;elide:Text.ElideRight}
            ColumnLayout {
                visible:!!files.plan && files.plan.serverWay;Layout.fillWidth:true;spacing:2
                UiRadioButton {objectName:"FileWayThrough";text:"Through this computer, in a folder here on the way";checked:!files.byServer;onToggled:if(checked)files.byServer=false}
                UiRadioButton {objectName:"FileWayServer";text:files.plan && files.plan.same?"The server copies them by itself":"The server sends them to "+(files.plan?files.plan.toName:"")+" by itself";checked:files.byServer;onToggled:if(checked)files.byServer=true}
                UiLabel {
                    visible:files.byServer;Layout.fillWidth:true;wrapMode:Text.WordWrap;font.pixelSize:AppStyle.Typography.px(11);opacity:0.85
                    text:files.plan && files.plan.same?"With cp, on the server. Nothing passes through this computer; a name already in the folder stops the copy before it starts."
                        :"With scp, on "+(files.plan?files.plan.fromName:"")+". It signs in to "+(files.plan?files.plan.toName:"")+" with a key of its own, and is told the host key LinXTerm checked, so it reaches the same server. Names already there are replaced."
                }
                UiTextField {id:serverKey;objectName:"FileServerKey";visible:files.byServer && !!files.plan && !files.plan.same;Layout.fillWidth:true;maximumLength:1024;selectByMouse:true;placeholderText:"Key file on "+(files.plan?files.plan.fromName:"")+" (empty for its usual keys)"}
            }
            RowLayout {
                Layout.alignment:Qt.AlignHCenter
                IconButton {objectName:"FileTransferGo";symbol:"accept";text:files.plan && files.plan.move?"Move":"Copy";onClicked:{if(files.plan){files.plan.byServer=files.plan.serverWay && files.byServer;files.plan.identity=serverKey.text.trim()}files.begin()}}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:confirmDialog.close()}
            }
        }
    }
}
