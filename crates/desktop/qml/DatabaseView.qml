import QtQuick
import QtQml
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// A Database tab: a query editor above the results, for one tab at a time. The connection belongs
// to its tab; the tree of databases and tables is in the side panel (DatabaseTree).
Item {
    id:view
    property var manager
    property string activeId:""
    property bool active:false
    property var snapshot:({})
    // The results shown: their job, which result, its columns and the rows fetched so far.
    property int resultJob:0
    property var resultInfo:({sets:[],messages:[]})
    property int setIndex:0
    property var columns:[]
    property var rows:[]
    property int total:0
    property var columnWidths:[]
    property int maxRows:1000
    // The session is a Production database: a change is asked about first.
    property bool production:false
    // Changes wait for Commit, in a transaction LinXTerm begins.
    property bool byHand:false
    readonly property bool inTransaction:snapshot.in_transaction===true
    // The grid: the column it is sorted by (-1 for none), its direction, the filter, the rows
    // chosen (by their place in the whole result), and the columns hidden.
    property int sortColumn:-1
    property bool descending:false
    property string filter:""
    property var indices:[]
    property int shown:0
    property var chosen:[]
    property int anchorRow:-1
    property var hidden:[]
    property var copyText:function(text){}
    property string pendingSql:""
    readonly property bool ready:snapshot.phase==="ready"
    readonly property bool running:ready && (snapshot.job || {}).state==="running"
    readonly property bool asking:snapshot.phase==="password"
    readonly property bool failed:snapshot.phase==="error" || snapshot.phase==="closed"
    // What each tab holds: its query, the rows being changed and the result shown. The workspace keeps
    // it, so that a tab moved to another window finds it there.
    property var kept:({})
    property bool turning:false
    readonly property real cellHeight:AppStyle.Density.rowHeight
    signal treeChanged()
    function call(command,payload,secret){
        payload.id=activeId
        return JSON.parse(manager.database_action(command,JSON.stringify(payload),secret||""))
    }
    function poll(){
        if(!activeId.length){snapshot=({});return}
        const value=call("status",{})
        if(!value.ok){snapshot=({phase:"closed",message:value.error});return}
        const before=(snapshot.job || {})
        snapshot=value
        const job=value.job || {}
        if(job.kind==="query")lastQuery=job
        else if(job.id && !["children","object"].includes(job.kind))lastQuery=({})
        // A query that ended is shown: the person's own, however quickly it ended and whatever the tree
        // asked since, or an agent's. Each once: what a person chose to see after it stays.
        const mine=expecting>0 && (job.id>expecting || (job.id===expecting && job.state!=="running"))
        const done=mine?expecting:job.kind==="query" && job.state!=="running" && job.id>shownJob?job.id:0
        if(done){
            if(mine){expecting=0;if(done!==job.id)lastQuery=jobNow(done)}
            shownJob=Math.max(shownJob,done)
            if(done!==resultJob)showResult(done,0)
        }
        if(job.kind==="use_database" && job.state==="complete" && before.state==="running")treeChanged()
    }
    Timer {interval:200;repeat:true;running:view.active && view.activeId.length>0;onTriggered:view.poll()}
    // The query asked for last whose result has not been shown, and the last one shown by itself.
    property int expecting:0
    property int shownJob:0
    // What the status line says of the last query, though the tree was read since.
    property var lastQuery:({})
    /// How a request stands or ended: requests from the tree and the editor follow each other quickly.
    function jobNow(id){
        const job=snapshot.job || {}
        if(job.id===id)return job
        const r=call("job",{job:id})
        return r.ok?r.job:{id:id,state:"error",message:r.error}
    }
    /// Notes what the tab in front holds, whenever that changes.
    function keep(){
        if(turning || !editor.tabFor.length)return
        kept[editor.tabFor]={text:editor.text,editing:editing,edits:rowEdits,adds:rowAdds,job:resultJob,set:setIndex,expecting:expecting,shown:shownJob,design_job:designTimer.running?designJob:0,apply_job:applyTimer.running?applyJob:0}
    }
    onEditingChanged:keep()
    onRowEditsChanged:keep()
    onRowAddsChanged:keep()
    onResultJobChanged:keep()
    onSetIndexChanged:keep()
    onExpectingChanged:keep()
    onShownJobChanged:keep()
    onActiveIdChanged:turn()
    onKeptChanged:if(activeId.length)turn()
    function turn(){
        // A question about one tab's database is never answered for another's.
        turning=true
        pendingSql="";productionQuestion.close();reviewDialog.close();valueDialog.close();addDialog.close()
        designTimer.stop();applyTimer.stop()
        const own=kept[activeId] || ({})
        editor.tabFor=activeId;editor.text=own.text || "";problem.text="";exported.text=""
        editing=own.editing || null;rowEdits=own.edits || ({});rowAdds=own.adds || []
        designJob=own.design_job || 0;applyJob=own.apply_job || 0
        resultJob=0;setIndex=0;resultInfo=({sets:[],messages:[]});columns=[];rows=[];indices=[];chosen=[];shown=0;total=0;snapshot=({});lastQuery=({})
        expecting=own.expecting || 0;shownJob=own.shown || 0
        poll()
        // Nothing new came while it was not in front: the results it showed last, if they are still kept.
        if(activeId.length && ready && !resultJob && own.job && !showResult(own.job,own.set || 0).ok){resultJob=0;setIndex=0;problem.text=""}
        turning=false;keep()
        if(designJob)designTimer.start()
        if(applyJob)applyTimer.start()
    }
    function answerPassword(text){const r=call("respond",{challenge:(snapshot.challenge || {}).id},text);passwordField.clear();poll();return r}
    function connectAgain(){const r=call("connect",{});poll();return r}
    // The statement under the cursor, or the selection, or everything.
    function chosenText(){
        if(editor.selectedText.length)return editor.selectedText
        return editor.text
    }
    // Whether a script may change anything, as LinXTerm reads it.
    function changes(sql){const r=call("classify",{sql:sql});return !r.ok || r.changes===true}
    function run(text,confirmed){
        const sql=text===undefined?chosenText():text
        if(!sql.trim().length)return {ok:false,error:"Write a query first."}
        if(production && !confirmed && changes(sql)){pendingSql=sql;productionQuestion.open();return {ok:false,asked:true,error:"Asked first: this is a Production database."}}
        const r=call("submit",{request:{op:"query",sql:sql,max_rows:view.maxRows,begin:view.byHand}})
        if(!r.ok)problem.text=r.error;else{problem.text="";expecting=r.job}
        poll()
        return r
    }
    // Editing a table's rows: the table, its design and the job that read it; the
    // grid's changes by each row's key, the rows added, and what applying waits for.
    property var editing:null
    property var rowEdits:({})
    property var rowAdds:[]
    property int designJob:0
    property int applyJob:0
    property var reviewPlan:null
    readonly property bool editable:!!editing && !!editing.design && editing.job===resultJob && resultJob>0 && snapshot.read_only!==true
    readonly property int editCount:Object.keys(rowEdits).length+rowAdds.length
    function keyValues(row){return editing.design.primary_key.map(k=>row[columns.findIndex(c=>c.name===k)])}
    function keyOf(row){return JSON.stringify(keyValues(row))}
    /// Reads the table's design, then its rows by key, for editing in the grid.
    function editRows(node){
        if(editing && editCount){problem.text="Apply or discard the changes to "+editing.name+" first.";return {ok:false,error:problem.text}}
        const r=call("submit",{request:{op:"object",path:node.path,kind:"table"}})
        if(!r.ok){problem.text=r.error;return r}
        designJob=r.job;editing={path:node.path,name:node.name,design:null,job:0};rowEdits=({});rowAdds=[];problem.text=""
        designTimer.start();keep();return r
    }
    function designRead(){
        const job=jobNow(designJob)
        if(job.state==="running")return false
        designTimer.stop()
        if(job.state!=="complete"){problem.text=job.message || "The table's design could not be read.";editing=null;return true}
        const r=call("object",{job:designJob})
        const design=r.ok && r.object.table
        if(!design){problem.text=r.ok?"Only a table's rows are edited.":r.error;editing=null;return true}
        if(!design.primary_key.length){problem.text="This table has no primary key, so its rows cannot be named one by one: change them with a script instead.";editing=null;return true}
        const sel=call("rows_select",{path:editing.path,design:design,limit:view.maxRows})
        if(!sel.ok){problem.text=sel.error;editing=null;return true}
        const started=call("submit",{request:{op:"query",sql:sel.sql,max_rows:view.maxRows}})
        if(!started.ok){problem.text=started.error;editing=null;return true}
        const next=Object.assign({},editing);next.design=design;next.job=started.job;editing=next;expecting=started.job
        return true
    }
    Timer {id:designTimer;interval:150;repeat:true;onTriggered:{view.poll();view.designRead()}}
    function cellChanged(row,column){const e=editable?rowEdits[keyOf(row)]:null;return !!e && !e.deleted && e.set[columns[column].name]!==undefined}
    function rowDeleted(row){const e=editable?rowEdits[keyOf(row)]:null;return !!e && e.deleted===true}
    function shownValue(row,column){return cellChanged(row,column)?rowEdits[keyOf(row)].set[columns[column].name]:row[column]}
    function setCell(row,column,value){
        if(!editable)return {ok:false,error:"Open a table's rows for editing first."}
        const name=columns[column].name,key=keyOf(row)
        const original=row[column]
        if(typeof original==="string" && /… \(\d+ bytes in all\)$/.test(original))return {ok:false,error:"This value is too long to edit in the grid."}
        const next=Object.assign({},rowEdits)
        const entry=next[key]?{key:next[key].key,set:Object.assign({},next[key].set),deleted:false}:{key:keyValues(row),set:{},deleted:false}
        if(value===original)delete entry.set[name];else entry.set[name]=value
        if(Object.keys(entry.set).length)next[key]=entry;else delete next[key]
        rowEdits=next;return {ok:true}
    }
    function deleteRow(row){
        if(!editable)return {ok:false}
        const next=Object.assign({},rowEdits),key=keyOf(row)
        if(next[key] && next[key].deleted)delete next[key];else next[key]={key:keyValues(row),set:{},deleted:true}
        rowEdits=next;return {ok:true}
    }
    function addRow(values){rowAdds=rowAdds.concat([values]);return {ok:true}}
    function editList(){
        const out=[]
        for(const key of Object.keys(rowEdits)){
            const e=rowEdits[key]
            if(e.deleted){const one={kind:"delete"};one.key=e.key;out.push(one)}
            else{const one={kind:"update"};one.key=e.key;one.set=Object.keys(e.set).map(n=>[n,e.set[n]]);out.push(one)}
        }
        for(const values of rowAdds){const one={kind:"insert"};one.values=Object.keys(values).map(n=>[n,values[n]]);out.push(one)}
        return out
    }
    function editRequest(){const request={op:"edit_rows",design:editing.design};request.path=editing.path;request.edits=editList();return request}
    function reviewEdits(){
        const r=call("plan",{request:editRequest()})
        if(!r.ok){problem.text=r.error;return r}
        reviewPlan=r.plan;reviewDialog.open();return r
    }
    function applyEdits(){
        reviewDialog.close()
        const r=call("submit",{request:editRequest()})
        if(!r.ok){problem.text=r.error;return r}
        applyJob=r.job;applyTimer.start();keep();return r
    }
    function applied(){
        const job=jobNow(applyJob)
        if(job.state==="running")return false
        applyTimer.stop();keep()
        if(job.state!=="complete"){problem.text=job.message;return true}
        rowEdits=({});rowAdds=[];problem.text=job.message
        // Read the rows again, as they are in the transaction now.
        readRows()
        return true
    }
    function readRows(){
        const sel=call("rows_select",{path:editing.path,design:editing.design,limit:view.maxRows})
        const started=sel.ok?call("submit",{request:{op:"query",sql:sel.sql,max_rows:view.maxRows}}):sel
        if(started.ok){const next=Object.assign({},editing);next.job=started.job;editing=next;expecting=started.job}
        return started
    }
    // Another query was run while rows were being changed: their rows again, for the changes that wait.
    readonly property bool rowsAside:!!editing && !!editing.design && resultJob>0 && editing.job!==resultJob && expecting!==editing.job
    function backToRows(){
        if(showResult(editing.job,0).ok)return {ok:true}
        problem.text="";const r=readRows();if(!r.ok)problem.text=r.error;return r
    }
    Timer {id:applyTimer;interval:150;repeat:true;onTriggered:{view.poll();view.applied()}}
    function discardEdits(){rowEdits=({});rowAdds=[];return {ok:true}}
    function stopEditing(){if(editCount)return {ok:false,error:"Apply or discard the changes first."};editing=null;return {ok:true}}
    function stop(){return call("cancel",{})}
    function endTransaction(commit){const r=call("submit",{request:{op:"transaction",commit:commit}});if(!r.ok)problem.text=r.error;poll();return r}
    function answerProduction(run){const sql=pendingSql;pendingSql="";productionQuestion.close();return run?view.run(sql,true):{ok:false}}
    function page(offset){return call("result",{job:resultJob,set:setIndex,offset:offset,limit:500,sort:sortColumn,descending:descending,filter:filter})}
    function showResult(job,set){
        const fresh=job!==resultJob || set!==setIndex
        if(fresh){sortColumn=-1;descending=false;filter="";filterField.text="";hidden=[]}
        resultJob=job;setIndex=set
        const r=page(0)
        if(!r.ok){problem.text=r.error;return r}
        resultInfo=r;rows=r.rows;indices=r.indices;shown=r.shown;total=r.total;chosen=[];anchorRow=-1
        if(fresh){
            columns=r.columns
            columnWidths=r.columns.map((c,i)=>Math.max(70,Math.min(320,Math.max.apply(null,[c.name.length*8+24].concat(r.rows.slice(0,50).map(row=>String(row[i]===null?"NULL":row[i]).length*7+16))))))
        }
        grid.contentY=0;if(fresh)grid.contentX=0
        return r
    }
    function more(){
        if(rows.length>=shown || !resultJob)return
        const r=page(rows.length)
        if(r.ok){rows=rows.concat(r.rows);indices=indices.concat(r.indices)}
    }
    function sortBy(column){if(sortColumn===column)descending=!descending;else{sortColumn=column;descending=false}return showResult(resultJob,setIndex)}
    function setFilter(text){filter=text;return showResult(resultJob,setIndex)}
    function choose(row,modifiers){
        const original=indices[row]
        if((modifiers & Qt.ShiftModifier) && anchorRow>=0){const a=Math.min(anchorRow,row),b=Math.max(anchorRow,row);chosen=indices.slice(a,b+1);return}
        if(modifiers & Qt.ControlModifier){chosen=chosen.includes(original)?chosen.filter(i=>i!==original):chosen.concat([original]);anchorRow=row;return}
        chosen=[original];anchorRow=row
    }
    // The chosen rows (or all shown), as tab-separated text for the clipboard.
    function copyRows(headers){
        const r=call("copy",chosen.length?{job:resultJob,set:setIndex,rows:chosen,format:"tsv",headers:headers}:{job:resultJob,set:setIndex,format:"tsv",headers:headers,sort:sortColumn,descending:descending,filter:filter})
        if(r.ok)copyText(r.text);else problem.text=r.error
        return r
    }
    function exportTo(path,format){
        const r=call("export",{job:resultJob,set:setIndex,format:format,path:path,headers:true,sort:sortColumn,descending:descending,filter:filter})
        problem.text=r.ok?"":r.error
        exported.text=r.ok?"Wrote "+r.rows+(r.rows===1?" row to ":" rows to ")+r.path:""
        return r
    }
    function hideColumn(i){if(!hidden.includes(i))hidden=hidden.concat([i])}
    function columnWidth(i){return hidden.includes(i)?0:(columnWidths[i] || 100)}
    function setLabel(s,i){return s.columns?"Result "+(i+1)+" · "+s.rows+(s.rows===1?" row":" rows")+(s.truncated?"+":""):"Statement "+(i+1)+" · "+(s.affected||0)+" changed"}
    // How the results' rows are drawn: row numbers on the left, and alternating colours
    // to follow a row with the eye, kept with the database tree's other choices.
    property bool rowNumbers:true
    property string rowColours:"soft"
    readonly property var rowThemes:({soft:["#202020","#1c1c1c"],plain:["#1e1e1e","#1e1e1e"],blue:["#202020","#1a2735"],green:["#202020","#1b2b1d"],strong:["#272727","#171717"]})
    readonly property var rowThemeNames:[{id:"soft",label:"Soft"},{id:"plain",label:"Plain"},{id:"blue",label:"Blue bands"},{id:"green",label:"Green bar"},{id:"strong",label:"Strong contrast"}]
    readonly property real numbersWidth:rowNumbers?Math.max(36,String(rows.length+1).length*8+16):0
    function loadLook(){const r=JSON.parse(manager.action("dbview_get","{}"));if(r.ok){rowNumbers=r.value.row_numbers;rowColours=r.value.row_colours}}
    function setLook(change){const r=JSON.parse(manager.action("dbview_set",JSON.stringify({change:change})));if(r.ok){rowNumbers=r.value.row_numbers;rowColours=r.value.row_colours}return r}
    function rowColour(index){const theme=rowThemes[rowColours] || rowThemes.soft;return AppStyle.Theme.color(theme[index%2])}
    Component.onCompleted:loadLook()
    function insertText(text){editor.insert(editor.cursorPosition,text);editor.forceActiveFocus()}
    function takeFocus(){editor.forceActiveFocus()}

    Rectangle {anchors.fill:parent;color:AppStyle.Theme.color("#1b1b1b")}
    ColumnLayout {
        anchors.fill:parent;spacing:0
        // The toolbar: run, stop, how many rows to keep, and where the tab is connected.
        Rectangle {
            Layout.fillWidth:true;implicitHeight:bar.implicitHeight+6;color:AppStyle.Theme.color("#252525")
            RowLayout {
                id:bar;anchors.fill:parent;anchors.margins:3;spacing:4
                IconButton {objectName:"DatabaseRun";symbol:"play";text:"Run";enabled:view.ready && !view.running;ToolTip.visible:hovered;ToolTip.text:"Run the selection, or everything (F5 or Ctrl+Enter)";onClicked:view.run()}
                IconButton {objectName:"DatabaseStop";symbol:"stop";text:"Stop";enabled:view.running;onClicked:view.stop()}
                UiCheckBox {objectName:"DatabaseByHand";text:"Commit by hand";checked:view.byHand;onToggled:view.byHand=checked;ToolTip.visible:hovered;ToolTip.text:"Changes wait in a transaction until Commit; Rollback undoes them"}
                IconButton {objectName:"DatabaseCommit";symbol:"accept";text:"Commit";visible:view.inTransaction;enabled:view.ready && !view.running;onClicked:view.endTransaction(true)}
                IconButton {objectName:"DatabaseRollback";symbol:"undo";text:"Rollback";visible:view.inTransaction;enabled:view.ready && !view.running;onClicked:view.endTransaction(false)}
                Rectangle {
                    objectName:"DatabaseProduction";visible:view.production;radius:3;color:AppStyle.Theme.color("#8c2a22");implicitWidth:productionLabel.implicitWidth+12;implicitHeight:productionLabel.implicitHeight+4
                    PlainText {id:productionLabel;anchors.centerIn:parent;text:"PRODUCTION";font.bold:true;color:"#ffffff"}
                }
                PlainText {text:"Keep";color:AppStyle.Theme.color("#a0a0a0")}
                UiSpinBox {objectName:"DatabaseRows";from:1;to:100000;stepSize:100;value:view.maxRows;editable:true;onValueModified:view.maxRows=value;Layout.preferredWidth:110}
                PlainText {text:"rows of each result";color:AppStyle.Theme.color("#a0a0a0")}
                Item {Layout.fillWidth:true}
                PlainText {
                    objectName:"DatabaseWhere";Layout.maximumWidth:view.width*0.45;elide:Text.ElideRight;color:AppStyle.Theme.color("#a0a0a0")
                    text:view.ready?(view.snapshot.user?view.snapshot.user+" · ":"")+(view.snapshot.database || "")+(view.snapshot.read_only?" · read-only":""):""
                }
                IconButton {objectName:"DatabaseReconnect";symbol:"reconnect";text:"Connect again";visible:view.failed;onClicked:view.connectAgain()}
            }
        }
        // Signing in.
        Rectangle {
            visible:view.asking;Layout.fillWidth:true;implicitHeight:ask.implicitHeight+12;color:AppStyle.Theme.color("#2b2b2b")
            RowLayout {
                id:ask;anchors.fill:parent;anchors.margins:6
                readonly property bool hostKey:(view.snapshot.challenge || {}).kind==="host_key"
                // Oracle's client library is downloaded only when the person says so.
                readonly property bool driver:(view.snapshot.challenge || {}).kind==="driver"
                readonly property bool question:hostKey || driver
                PlainText {objectName:"DatabaseQuestion";text:(view.snapshot.challenge || {}).prompt || "Password";Layout.fillWidth:ask.question;wrapMode:Text.WordWrap}
                UiTextField {id:passwordField;objectName:"DatabasePassword";visible:!ask.question;Layout.fillWidth:true;echoMode:TextInput.Password;onAccepted:view.answerPassword(text)}
                IconButton {objectName:"DatabaseSignIn";visible:!ask.question;symbol:"key";text:"Sign in";onClicked:view.answerPassword(passwordField.text)}
                IconButton {objectName:"DatabaseDriverDownload";visible:ask.driver;symbol:"download";text:"Download";onClicked:view.answerPassword("download")}
                IconButton {objectName:"DatabaseDriverCancel";visible:ask.driver;symbol:"cancel";text:"Cancel";onClicked:view.answerPassword("cancel")}
                IconButton {objectName:"DatabaseHostKeyAccept";visible:ask.hostKey;symbol:"accept";text:"Accept once";onClicked:view.answerPassword("accept_once")}
                IconButton {objectName:"DatabaseHostKeyRemember";visible:ask.hostKey;symbol:"key";text:"Remember this server";onClicked:view.answerPassword("accept_always")}
                IconButton {objectName:"DatabaseHostKeyRefuse";visible:ask.hostKey;symbol:"cancel";text:"Refuse";onClicked:view.answerPassword("reject")}
            }
        }
        PlainText {
            objectName:"DatabaseState";Layout.fillWidth:true;Layout.margins:6;wrapMode:Text.WordWrap;visible:!view.ready && !view.asking
            text:view.snapshot.message || "Connecting…";color:view.failed?AppStyle.Theme.color("#f08a7a"):AppStyle.Theme.color("#a0a0a0")
        }
        SplitView {
            Layout.fillWidth:true;Layout.fillHeight:true;orientation:Qt.Vertical
            // The query editor.
            ScrollView {
                SplitView.preferredHeight:view.height*0.35;SplitView.minimumHeight:60;clip:true
                TextArea {
                    id:editor;objectName:"DatabaseEditor"
                    property string tabFor:""
                    font.family:"monospace";font.pixelSize:AppStyle.Typography.px(13);wrapMode:TextEdit.NoWrap;selectByMouse:true;persistentSelection:true
                    color:AppStyle.Theme.color("#e8e8e8");selectionColor:AppStyle.Theme.color("#2f5d8c");selectedTextColor:AppStyle.Theme.color("#ffffff")
                    placeholderText:"Write SQL here. F5 or Ctrl+Enter runs the selection, or everything."
                    background:Rectangle {color:AppStyle.Theme.color("#141414")}
                    onTextChanged:view.keep()
                    Keys.onPressed:function(event){
                        if(event.key===Qt.Key_F5 || ((event.key===Qt.Key_Return || event.key===Qt.Key_Enter) && (event.modifiers & Qt.ControlModifier))){if(view.ready && !view.running)view.run();event.accepted=true}
                    }
                }
            }
            // The results: one tab for each, the grid, and the server's messages.
            ColumnLayout {
                SplitView.fillHeight:true;spacing:2
                Flow {
                    Layout.fillWidth:true;Layout.leftMargin:4;spacing:2;visible:view.resultInfo.sets.length>0
                    Repeater {
                        model:view.resultInfo.sets
                        delegate:IconButton {required property var modelData;required property int index;objectName:"DatabaseSet-"+index;text:view.setLabel(modelData,index);checkable:true;checked:index===view.setIndex;onClicked:view.showResult(view.resultJob,index)}
                    }
                }
                PlainText {
                    objectName:"DatabaseSummary";Layout.fillWidth:true;Layout.leftMargin:6;elide:Text.ElideRight
                    text:{const j=view.lastQuery;return j.kind==="query"?(j.state==="running"?"Running…":j.message):""}
                    color:view.lastQuery.state==="error"?AppStyle.Theme.color("#f08a7a"):AppStyle.Theme.color("#a0a0a0")
                }
                RowLayout {
                    Layout.fillWidth:true;Layout.leftMargin:4;Layout.rightMargin:4;visible:view.columns.length>0
                    UiTextField {id:filterField;objectName:"DatabaseFilter";Layout.preferredWidth:Math.min(320,view.width*0.3);placeholderText:"Filter the rows kept";onAccepted:view.setFilter(text);onTextChanged:filterTimer.restart()}
                    Timer {id:filterTimer;interval:350;onTriggered:if(filterField.text!==view.filter)view.setFilter(filterField.text)}
                    PlainText {color:AppStyle.Theme.color("#a0a0a0");text:view.filter.length?view.shown+" of "+view.total+" rows match":""}
                    PlainText {id:exported;objectName:"DatabaseExported";Layout.fillWidth:true;elide:Text.ElideMiddle;color:AppStyle.Theme.color("#86d39b")}
                    IconButton {objectName:"DatabaseCopy";symbol:"copy";text:view.chosen.length?"Copy "+view.chosen.length+(view.chosen.length===1?" row":" rows"):"Copy";onClicked:view.copyRows(true)}
                    IconButton {objectName:"DatabaseExport";symbol:"export";text:"Export\u2026";onClicked:exportMenu.popup()}
                    IconButton {objectName:"DatabaseRows";symbol:"view";text:"Rows";onClicked:rowsMenu.popup()
                        ToolTip.visible:hovered;ToolTip.delay:800;ToolTip.text:"Row numbers and the rows' colours"}
                    IconButton {objectName:"DatabaseColumns";symbol:"view";text:"Columns";enabled:view.hidden.length>0;onClicked:view.hidden=[];ToolTip.visible:hovered;ToolTip.text:"Show the hidden columns again"}
                }
                // Editing a table's rows: what is waiting, and applying it.
                RowLayout {
                    objectName:"DatabaseEditStrip";Layout.fillWidth:true;Layout.leftMargin:4;Layout.rightMargin:4;visible:!!view.editing
                    PlainText {Layout.fillWidth:true;elide:Text.ElideRight;color:AppStyle.Theme.color("#e8b86a")
                        text:!view.editing?"":view.rowsAside?"The rows of "+view.editing.name+" are open for editing"+(view.editCount?", and "+view.editCount+(view.editCount===1?" change waits":" changes wait"):"")+".":!view.editable?"Reading the rows of "+view.editing.name+"…":"Editing the rows of "+view.editing.name+": double-click a value to change it"+(view.editCount?" · "+view.editCount+(view.editCount===1?" change waits":" changes wait"):"")}
                    IconButton {objectName:"DatabaseShowRows";symbol:"view";text:"Show them";visible:view.rowsAside;enabled:!view.running;onClicked:view.backToRows()}
                    IconButton {objectName:"DatabaseAddRow";symbol:"add";text:"Add a row…";enabled:view.editable;onClicked:addDialog.openFor()}
                    IconButton {objectName:"DatabaseReviewEdits";symbol:"accept";text:"Review and apply…";enabled:view.editable && view.editCount>0 && !view.running;onClicked:view.reviewEdits()}
                    IconButton {objectName:"DatabaseDiscardEdits";symbol:"cancel";text:"Discard";enabled:view.editCount>0;onClicked:view.discardEdits()}
                    IconButton {objectName:"DatabaseStopEditing";symbol:"close";text:"Stop editing";onClicked:{const r=view.stopEditing();if(!r.ok)problem.text=r.error}}
                }
                PlainText {id:problem;objectName:"DatabaseProblem";Layout.fillWidth:true;Layout.leftMargin:6;visible:text.length>0;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#f08a7a")}
                Item {
                    Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                    Rectangle {anchors.fill:parent;color:AppStyle.Theme.color("#161616")}
                    // Column names, moving with the grid.
                    // The row numbers' corner, and the numbers themselves, stay at the left as the grid moves sideways.
                    Rectangle {visible:view.rowNumbers;width:view.numbersWidth;height:view.cellHeight;z:3;color:AppStyle.Theme.color("#303030");border.color:AppStyle.Theme.color("#4a4a4a")
                        PlainText {anchors.centerIn:parent;text:"#";color:AppStyle.Theme.color("#9a9a9a")}}
                    ListView {
                        id:numbers;objectName:"DatabaseRowNumbers";visible:view.rowNumbers;interactive:false;clip:true;z:2
                        anchors.left:parent.left;anchors.top:parent.top;anchors.bottom:parent.bottom;anchors.topMargin:view.cellHeight;width:view.numbersWidth
                        model:view.rows.length;contentY:grid.contentY
                        delegate:Rectangle {required property int index;width:numbers.width;height:view.cellHeight;color:AppStyle.Theme.color("#262626");border.color:AppStyle.Theme.color("#2c2c2c")
                            PlainText {anchors.fill:parent;anchors.rightMargin:6;horizontalAlignment:Text.AlignRight;verticalAlignment:Text.AlignVCenter;text:parent.index+1;color:AppStyle.Theme.color("#8f8f8f")}}
                    }
                    Row {
                        id:header;x:view.numbersWidth-grid.contentX;height:view.cellHeight;z:2
                        Repeater {
                            model:view.columns
                            delegate:Rectangle {
                                required property var modelData;required property int index
                                width:view.columnWidth(index);visible:width>0;height:view.cellHeight;color:AppStyle.Theme.color("#303030");border.color:AppStyle.Theme.color("#4a4a4a")
                                PlainText {anchors.fill:parent;anchors.leftMargin:5;verticalAlignment:Text.AlignVCenter;elide:Text.ElideRight;font.bold:true;text:parent.modelData.name+(view.sortColumn===parent.index?(view.descending?" \u25be":" \u25b4"):"")}
                                ToolTip.visible:headerMouse.containsMouse && (modelData.kind || "").length>0;ToolTip.text:modelData.kind || ""
                                MouseArea {id:headerMouse;anchors.fill:parent;hoverEnabled:true;acceptedButtons:Qt.LeftButton|Qt.RightButton
                                    onClicked:function(mouse){if(mouse.button===Qt.RightButton){columnMenu.column=parent.index;columnMenu.popup()}else view.sortBy(parent.index)}}
                                MouseArea {
                                    width:7;anchors.right:parent.right;height:parent.height;cursorShape:Qt.SplitHCursor;preventStealing:true;property real startX:0;property real startWidth:0
                                    onPressed:function(mouse){startX=mapToItem(null,mouse.x,mouse.y).x;startWidth=parent.width}
                                    onPositionChanged:function(mouse){if(pressed){const next=view.columnWidths.slice();next[parent.index]=Math.max(40,Math.min(1200,startWidth+mapToItem(null,mouse.x,mouse.y).x-startX));view.columnWidths=next}}
                                }
                            }
                        }
                    }
                    ListView {
                        id:grid;objectName:"DatabaseGrid"
                        anchors.fill:parent;anchors.topMargin:view.cellHeight;anchors.leftMargin:view.numbersWidth;clip:true
                        flickableDirection:Flickable.AutoFlickDirection;boundsBehavior:Flickable.StopAtBounds
                        contentWidth:view.columns.reduce((a,c,i)=>a+view.columnWidth(i),0)
                        model:view.rows
                        onAtYEndChanged:if(atYEnd)view.more()
                        Keys.onPressed:function(event){if(event.key===Qt.Key_C && (event.modifiers & Qt.ControlModifier)){view.copyRows(!(event.modifiers & Qt.ShiftModifier));event.accepted=true}else if(event.key===Qt.Key_A && (event.modifiers & Qt.ControlModifier)){view.chosen=view.indices.slice();event.accepted=true}}
                        ScrollBar.vertical:ScrollBar {}
                        ScrollBar.horizontal:ScrollBar {}
                        delegate:Row {
                            id:gridRow
                            required property var modelData;required property int index
                            readonly property bool picked:view.chosen.includes(view.indices[index])
                            height:view.cellHeight
                            Repeater {
                                model:view.columns.length
                                delegate:Rectangle {
                                    required property int index
                                    readonly property bool edited:view.editable && view.cellChanged(parent.modelData,index)
                                    readonly property bool gone:view.editable && view.rowDeleted(parent.modelData)
                                    readonly property var value:edited?view.shownValue(parent.modelData,index):parent.modelData[index]
                                    width:view.columnWidth(index);visible:width>0;height:view.cellHeight
                                    color:gone?AppStyle.Theme.color("#4a2626"):edited?AppStyle.Theme.color("#4a4020"):gridRow.picked?AppStyle.Theme.color("#2f5d8c"):view.rowColour(gridRow.index);border.color:AppStyle.Theme.color("#2c2c2c")
                                    MouseArea {
                                        anchors.fill:parent;acceptedButtons:Qt.LeftButton|Qt.RightButton
                                        onClicked:function(mouse){
                                            grid.forceActiveFocus()
                                            if(mouse.button===Qt.RightButton){if(!gridRow.picked)view.choose(gridRow.index,0);cellMenu.value=parent.value;cellMenu.row=gridRow.modelData;cellMenu.popup()}
                                            else view.choose(gridRow.index,mouse.modifiers)
                                        }
                                        onDoubleClicked:function(mouse){if(view.editable && !parent.gone)valueDialog.openFor(gridRow.modelData,parent.index)}
                                    }
                                    PlainText {
                                        anchors.fill:parent;anchors.leftMargin:5;anchors.rightMargin:3;verticalAlignment:Text.AlignVCenter;elide:Text.ElideRight
                                        text:parent.value===null?"NULL":String(parent.value).replace(/\n/g," ⏎ ")
                                        color:parent.value===null?AppStyle.Theme.color("#808080"):AppStyle.Theme.color("#e0e0e0");font.italic:parent.value===null;font.strikeout:parent.gone
                                    }
                                }
                            }
                        }
                    }
                    PlainText {
                        anchors.centerIn:parent;visible:!view.columns.length;color:AppStyle.Theme.color("#808080")
                        text:view.resultInfo.sets.length?"This statement returns no rows.":"Results appear here."
                    }
                }
                PlainText {
                    objectName:"DatabaseMessages";Layout.fillWidth:true;Layout.leftMargin:6;Layout.bottomMargin:3;visible:view.resultInfo.messages.length>0;wrapMode:Text.WordWrap;maximumLineCount:4;elide:Text.ElideRight
                    text:view.resultInfo.messages.join("\n");color:AppStyle.Theme.color("#e8b86a")
                }
                PlainText {
                    Layout.fillWidth:true;Layout.leftMargin:6;Layout.bottomMargin:3;color:AppStyle.Theme.color("#808080");visible:view.total>0
                    text:"Showing "+view.rows.length+" of "+view.total+" kept rows"+(((view.resultInfo.sets[view.setIndex]) || {}).truncated?"; the server had more":"")+" · "+(view.resultInfo.elapsed_ms || 0)+" ms"
                }
            }
        }
    }
    IconMenu {id:rowsMenu;objectName:"DatabaseRowsMenu"
        IconMenuItem {text:"Row numbers";checkable:true;checked:view.rowNumbers;onTriggered:view.setLook({row_numbers:!view.rowNumbers})}
        MenuSeparator {}
        Instantiator {model:view.rowThemeNames
            delegate:IconMenuItem {required property var modelData;text:modelData.label;checkable:true;checked:view.rowColours===modelData.id;onTriggered:view.setLook({row_colours:modelData.id})}
            onObjectAdded:function(index,object){rowsMenu.insertItem(index+2,object)}
            onObjectRemoved:function(index,object){rowsMenu.removeItem(object)}}
    }
    IconMenu {id:columnMenu;objectName:"DatabaseColumnMenu";property int column:-1
        MenuItem {text:"Sort up";onTriggered:{view.sortColumn=columnMenu.column;view.descending=false;view.showResult(view.resultJob,view.setIndex)}}
        MenuItem {text:"Sort down";onTriggered:{view.sortColumn=columnMenu.column;view.descending=true;view.showResult(view.resultJob,view.setIndex)}}
        MenuItem {text:"Hide this column";onTriggered:view.hideColumn(columnMenu.column)}
        MenuItem {text:"Show every column";enabled:view.hidden.length>0;onTriggered:view.hidden=[]}
    }
    IconMenu {id:cellMenu;objectName:"DatabaseCellMenu";property var value:null;property var row:null
        MenuItem {text:view.editable && cellMenu.row && view.rowDeleted(cellMenu.row)?"Keep this row":"Delete this row";visible:view.editable;height:visible?implicitHeight:0;onTriggered:view.deleteRow(cellMenu.row)}
        MenuItem {text:"Copy this value";onTriggered:view.copyText(cellMenu.value===null?"":String(cellMenu.value))}
        MenuItem {text:"Copy the chosen rows";onTriggered:view.copyRows(false)}
        MenuItem {text:"Copy the chosen rows with the column names";onTriggered:view.copyRows(true)}
        MenuItem {text:"Choose every row shown";onTriggered:view.chosen=view.indices.slice()}
    }
    IconMenu {id:exportMenu;objectName:"DatabaseExportMenu"
        MenuItem {text:"CSV, for a spreadsheet\u2026";onTriggered:{exportDialog.format="csv";exportDialog.open()}}
        MenuItem {text:"Tab-separated text\u2026";onTriggered:{exportDialog.format="tsv";exportDialog.open()}}
        MenuItem {text:"JSON\u2026";onTriggered:{exportDialog.format="json";exportDialog.open()}}
    }
    UiFileDialog {
        id:exportDialog;property string format:"csv";fileMode:NativeDialogs.FileDialog.SaveFile;title:"Export the result"
        nameFilters:format==="csv"?["CSV (*.csv)"]:format==="json"?["JSON (*.json)"]:["Text (*.tsv *.txt)"]
        onAccepted:view.exportTo(toPath(selectedFile),format)
    }
    // Asked before a change on a Production database.
    UiDialog {
        id:productionQuestion;objectName:"DatabaseProductionQuestion";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(520,view.width-40);title:"A Production database";standardButtons:Dialog.NoButton
        onRejected:view.pendingSql=""
        contentItem:ColumnLayout {
            spacing:12
            PlainText {Layout.fillWidth:true;wrapMode:Text.WordWrap;text:"This session is marked Production, and what you are about to run may change data, objects or rights on "+(view.snapshot.database || "it")+(view.byHand?". It runs in a transaction that waits for Commit.":", and is kept as soon as it runs.")}
            PlainText {Layout.fillWidth:true;wrapMode:Text.WrapAnywhere;maximumLineCount:6;elide:Text.ElideRight;font.family:"monospace";color:AppStyle.Theme.color("#e8b86a");text:view.pendingSql}
            RowLayout {
                Layout.alignment:Qt.AlignHCenter
                IconButton {objectName:"DatabaseProductionRun";symbol:"play";text:"Run it on Production";onClicked:view.answerProduction(true)}
                IconButton {objectName:"DatabaseProductionCancel";symbol:"cancel";text:"Cancel";onClicked:view.answerProduction(false)}
            }
        }
    }
    // A value of a row being edited: its text, or NULL.
    UiDialog {
        id:valueDialog;objectName:"DatabaseValueDialog";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(520,view.width-40);title:"Change "+column;standardButtons:Dialog.NoButton
        property var row:null;property int columnIndex:-1;property string column:""
        function openFor(row,index){
            const value=view.shownValue(row,index)
            row_=row;columnIndex=index;column=view.columns[index].name
            valueField.text=value===null?"":String(value);valueNull.checked=value===null;open();valueField.forceActiveFocus()
        }
        property var row_:null
        function accept_(){const r=view.setCell(row_,columnIndex,valueNull.checked?null:valueField.text);if(!r.ok)problem.text=r.error;close()}
        contentItem:ColumnLayout {
            spacing:10
            TextArea {id:valueField;objectName:"DatabaseValueField";Layout.fillWidth:true;Layout.preferredHeight:90;enabled:!valueNull.checked;wrapMode:TextEdit.Wrap}
            UiCheckBox {id:valueNull;objectName:"DatabaseValueNull";text:"Empty (NULL)"}
            PlainText {Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#a0a0a0");text:"Nothing is written until you review and apply the changes."}
            RowLayout {
                Layout.alignment:Qt.AlignHCenter
                IconButton {objectName:"DatabaseValueOk";symbol:"accept";text:"OK";onClicked:valueDialog.accept_()}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:valueDialog.close()}
            }
        }
    }
    // A new row: a value for each column, or none for its default.
    UiDialog {
        id:addDialog;objectName:"DatabaseAddDialog";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(600,view.width-40);title:"Add a row to "+(view.editing?view.editing.name:"");standardButtons:Dialog.NoButton
        property var values:({})
        function openFor(){values=({});open()}
        function setValue(name,value){const next=Object.assign({},values);if(value===undefined)delete next[name];else next[name]=value;values=next}
        contentItem:ColumnLayout {
            spacing:8
            PlainText {Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#a0a0a0");text:"Leave a column out for its default, or for the number the server gives it."}
            ScrollView {
                Layout.fillWidth:true;Layout.preferredHeight:Math.min(360,(view.editing && view.editing.design?view.editing.design.columns.length:1)*(view.cellHeight+12));clip:true
                ColumnLayout {
                    width:addDialog.availableWidth-16
                    Repeater {
                        model:view.editing && view.editing.design?view.editing.design.columns:[]
                        delegate:RowLayout {
                            required property var modelData
                            Layout.fillWidth:true
                            UiCheckBox {id:given;text:modelData.name;Layout.preferredWidth:180;enabled:!modelData.computed;onToggled:addDialog.setValue(modelData.name,checked?(isNull.checked?null:field.text):undefined)}
                            UiTextField {id:field;Layout.fillWidth:true;enabled:given.checked && !isNull.checked;placeholderText:modelData.data_type;onTextChanged:if(given.checked && !isNull.checked)addDialog.setValue(modelData.name,text)}
                            UiCheckBox {id:isNull;text:"NULL";enabled:given.checked && modelData.nullable;onToggled:addDialog.setValue(modelData.name,checked?null:field.text)}
                        }
                    }
                }
            }
            RowLayout {
                Layout.alignment:Qt.AlignHCenter
                IconButton {objectName:"DatabaseAddOk";symbol:"add";text:"Add the row";onClicked:{view.addRow(addDialog.values);addDialog.close()}}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:addDialog.close()}
            }
        }
    }
    // What applying the grid's changes runs, seen first; a Production session says so here.
    UiDialog {
        id:reviewDialog;objectName:"DatabaseReviewDialog";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:Math.min(640,view.width-40);title:"Apply the changes to "+(view.editing?view.editing.name:"");standardButtons:Dialog.NoButton
        contentItem:ColumnLayout {
            spacing:10
            PlainText {Layout.fillWidth:true;wrapMode:Text.WordWrap;visible:view.production;color:AppStyle.Theme.color("#f08a7a");text:"This session is marked Production."}
            PlainText {Layout.fillWidth:true;wrapMode:Text.WordWrap;text:view.reviewPlan?view.reviewPlan.summary+" Each statement must change exactly one row, or none of them is kept.":""}
            ScrollView {
                Layout.fillWidth:true;Layout.preferredHeight:180;clip:true
                TextArea {objectName:"DatabaseReviewText";readOnly:true;wrapMode:TextEdit.WrapAnywhere;font.family:"monospace";text:view.reviewPlan?view.reviewPlan.statements.join(";\n")+";":""}
            }
            RowLayout {
                Layout.alignment:Qt.AlignHCenter
                IconButton {objectName:"DatabaseApplyEdits";symbol:"play";text:view.production?"Apply on Production":"Apply";onClicked:view.applyEdits()}
                IconButton {symbol:"cancel";text:"Cancel";onClicked:reviewDialog.close()}
            }
        }
    }
    component PlainText: UiLabel {textFormat:Text.PlainText}
}
