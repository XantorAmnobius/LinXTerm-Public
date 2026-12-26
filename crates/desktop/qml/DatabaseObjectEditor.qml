import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// Editing a database object: a procedure's, function's, view's or trigger's
// definition read from the server and changed here, or a table's columns, types, nulls, defaults
// and primary key changed in a designer. Nothing runs until the statements are shown and Run is
// pressed; they run in one transaction, after LinXTerm has checked nobody changed the object since
// it was opened, and Undo plans the way back the same way. A read-only session only shows them.
UiDialog {
    id:editor
    component PlainLabel: UiLabel { textFormat:Text.PlainText }
    component Note: UiLabel { textFormat:Text.PlainText;Layout.fillWidth:true;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#9aa2a6");font.pixelSize:AppStyle.Typography.px(11) }
    objectName:"DatabaseObjectEditor"
    parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true
    width:Math.min(1040,parent ? parent.width-40 : 1040)
    height:Math.min(740,parent ? parent.height-40 : 740)
    title:node ? (isTable ? "Table " : node.kind.charAt(0).toUpperCase()+node.kind.slice(1)+" ")+node.name : "Database object"
    standardButtons:Dialog.NoButton
    cancelButton:closeButton
    required property var view
    /// The tab whose database this belongs to. Another can come to the front while this is open, as when
    /// a person lets an agent choose one: nothing is asked of that one.
    property string tab:""
    readonly property bool here:view.activeId===tab
    property var node:null
    property var object:null
    property var editing:({code:[],tables:false,readable:[]})
    // idle, loading, ready, review or running.
    property string phase:"idle"
    property var plan:null
    property var pendingRequest:null
    property string problem:""
    property string notice:""
    property int job:0
    property string jobKind:""
    property var columns:[]
    property var primaryKey:[]
    property var changes:[]
    property bool closeAsked:false
    readonly property bool isTable:!!node && node.kind==="table"
    readonly property bool readOnly:view.snapshot.read_only===true
    readonly property bool designable:isTable && editing.tables===true && !!object && !!object.table
    readonly property bool codeEditable:!!object && object.editable && !isTable && !readOnly
    readonly property var lastChange:{
        const at=JSON.stringify(node ? node.path : [])
        const mine=(changes || []).filter(c=>JSON.stringify(c.path)===at && !c.undone && c.undo_of===undefined)
        return mine.length ? mine[mine.length-1] : null
    }
    readonly property bool dirty:{
        if(!object)return false
        if(designable)return JSON.stringify(designed())!==JSON.stringify(Object.assign({},object.table,{columns:object.table.columns,primary_key:object.table.primary_key}))
        return codeEditable && definitionText.text!==object.text
    }

    function call(command,payload){if(!here)return {ok:false,error:"Another tab is in front now. Go back to this object's tab first."};payload.id=tab;return JSON.parse(view.manager.database_action(command,JSON.stringify(payload),""))}
    function openFor(n){
        tab=view.activeId;node=n;object=null;plan=null;pendingRequest=null;problem="";notice="";columns=[];primaryKey=[];closeAsked=false
        const e=call("editing",{});editing=e.ok?e:{code:[],tables:false,readable:[]}
        pages.currentIndex=0;open();return read()
    }
    function read(){
        const r=call("submit",{request:{op:"object",path:node.path,kind:node.kind}})
        if(!r.ok){problem=r.error;phase="idle";return r}
        job=r.job;jobKind="read";phase="loading";return r
    }
    function arrived(){
        if(!here || !job)return
        const s=view.jobNow(job)
        if(s.state==="running")return
        const kind=jobKind;job=0
        if(kind==="read"){
            if(s.state!=="complete"){problem=s.message;phase="idle";return}
            const r=call("object",{job:s.id})
            if(!r.ok){problem=r.error;phase="idle";return}
            object=r.object;definitionText.text=object.text;loadDesign();loadChanges();phase="ready";return
        }
        loadChanges()
        if(s.state==="complete"){notice=s.message;plan=null;pendingRequest=null;read()}
        else{problem=s.message;phase="review"}
    }
    Connections {target:editor.view;function onSnapshotChanged(){editor.arrived()}}
    function loadChanges(){const r=call("changes",{});if(r.ok)changes=r.changes}
    function loadDesign(){
        if(!object || !object.table){columns=[];primaryKey=[];return}
        columns=object.table.columns.map(c=>Object.assign({},c));primaryKey=object.table.primary_key.slice()
    }
    // The table as the designer has it: a default left empty is none.
    function designed(){
        return Object.assign({},object.table,{columns:columns.map(c=>{const x=Object.assign({},c);if(x.default!==undefined && x.default!==null && String(x.default).trim()==="")delete x.default;return x}),primary_key:primaryKey})
    }
    function saveRequest(){
        return isTable ? {op:"alter_table",path:node.path,before:object.table,after:designed()}
                       : {op:"save_code",path:node.path,kind:node.kind,text:definitionText.text,expected:object.text}
    }
    function review(request){
        problem="";notice=""
        const r=call("plan",{request:request})
        if(!r.ok){problem=r.error;return r}
        plan=r.plan;pendingRequest=request;phase="review";return r
    }
    function reviewSave(){return review(saveRequest())}
    function reviewUndo(){if(!lastChange)return {ok:false,error:"Nothing to undo."};return review({op:"undo",change:lastChange.id})}
    function runPlan(){
        if(!pendingRequest)return {ok:false,error:"Review the change first."}
        problem=""
        const r=call("submit",{request:pendingRequest})
        if(!r.ok){problem=r.error;return r}
        job=r.job;jobKind="change";phase="running";return r
    }
    function back(){phase="ready";plan=null;pendingRequest=null;problem=""}
    function toQueryEditor(){if(!here)return;view.insertText((object ? object.text : "")+"\n");notice="Put in the query editor."}
    function askClose(){
        if(dirty && !closeAsked && phase!=="running"){closeAsked=true;notice="";problem="The changes here are not saved. Close again to leave them.";return false}
        close();return true
    }
    // The designer's rows.
    function setColumn(i,field,value){
        const next=columns.slice();const was=next[i].name
        next[i]=Object.assign({},next[i]);next[i][field]=value;columns=next
        if(field==="name")primaryKey=primaryKey.map(k=>k===was?value:k)
        closeAsked=false
    }
    function addColumn(){columns=columns.concat([{name:"",data_type:({sqlserver:"nvarchar(50)",oracle:"VARCHAR2(50)",sqlite:"TEXT"})[view.snapshot.engine] || "varchar(50)",nullable:true}]);closeAsked=false}
    function removeColumn(i){const name=columns[i].name;columns=columns.filter((c,j)=>j!==i);primaryKey=primaryKey.filter(k=>k!==name);closeAsked=false}
    function setKey(i,on){
        const name=columns[i].name
        primaryKey=on ? primaryKey.filter(k=>k!==name).concat([name]) : primaryKey.filter(k=>k!==name)
        if(on && columns[i].nullable)setColumn(i,"nullable",false)
    }
    function columnNote(c){return c.identity?"identity":c.computed?"computed":c.original===undefined?"new":""}
    function columnDetail(c){return c.identity?"An identity column: seed and step "+c.identity+". It can be renamed or dropped here.":c.computed?"Computed as "+c.computed+". It can be renamed or dropped here.":c.original===undefined?"Added when saved.":""}

    contentItem:ColumnLayout {
        spacing:6
        RowLayout {
            Layout.fillWidth:true;spacing:8
            IconLabel {
                Layout.fillWidth:true;font.bold:true
                symbol:editor.node ? ({procedure:"db-procedure",function:"db-function",view:"db-view",trigger:"db-trigger",table:"db-table",index:"db-index",package:"db-package",sequence:"db-sequence"})[editor.node.kind] || "database" : "database"
                text:editor.object ? [editor.object.database,editor.object.schema,editor.object.name].filter(p=>p).join(".") : (editor.node ? editor.node.name : "")
            }
            Rectangle {
                visible:editor.view.production===true;radius:3;color:AppStyle.Theme.color("#8c2a22");implicitWidth:prodLabel.implicitWidth+12;implicitHeight:prodLabel.implicitHeight+4
                PlainLabel {id:prodLabel;anchors.centerIn:parent;text:"PRODUCTION";font.bold:true;color:"#ffffff"}
            }
        }
        Note {visible:editor.phase==="loading";text:"Reading it from the server…"}
        Note {visible:!!editor.object && editor.object.note.length>0;text:editor.object ? editor.object.note : ""}
        Note {visible:editor.readOnly;text:"This session is read-only: objects are shown, not changed.";color:AppStyle.Theme.color("#e8b86a")}
        TabBar {
            id:pages;Layout.fillWidth:true;visible:editor.designable && editor.phase!=="review" && editor.phase!=="running"
            TabButton {objectName:"DatabaseObjectColumnsTab";text:"Columns"}
            TabButton {objectName:"DatabaseObjectStatementTab";text:"Statement"}
        }
        StackLayout {
            Layout.fillWidth:true;Layout.fillHeight:true
            currentIndex:editor.phase==="review" || editor.phase==="running" ? 2 : (editor.designable ? pages.currentIndex : 1)
            // The designer: one row for each column.
            ColumnLayout {
                spacing:2
                RowLayout {
                    Layout.fillWidth:true;spacing:6
                    PlainLabel {text:"Name";Layout.preferredWidth:175;font.bold:true}
                    PlainLabel {text:"Type";Layout.preferredWidth:150;font.bold:true}
                    PlainLabel {text:"Nulls";Layout.preferredWidth:50;font.bold:true}
                    PlainLabel {text:"Default";Layout.preferredWidth:150;font.bold:true}
                    PlainLabel {text:"Key";Layout.preferredWidth:40;font.bold:true}
                    PlainLabel {text:"";Layout.fillWidth:true}
                }
                ListView {
                    id:columnList;objectName:"DatabaseDesignerColumns";Layout.fillWidth:true;Layout.fillHeight:true;clip:true;spacing:2
                    model:editor.columns
                    ScrollBar.vertical:ScrollBar {}
                    delegate:RowLayout {
                        required property var modelData;required property int index
                        width:columnList.width;spacing:6
                        readonly property bool fixed:!!modelData.identity || !!modelData.computed
                        UiTextField {objectName:"DatabaseColumnName-"+index;Layout.preferredWidth:175;text:modelData.name;enabled:!editor.readOnly;onEditingFinished:if(text!==modelData.name)editor.setColumn(index,"name",text)}
                        UiTextField {objectName:"DatabaseColumnType-"+index;Layout.preferredWidth:150;text:modelData.computed?"":modelData.data_type;enabled:!editor.readOnly && !parent.fixed;placeholderText:"nvarchar(50)";onEditingFinished:if(text!==modelData.data_type)editor.setColumn(index,"data_type",text)}
                        UiCheckBox {objectName:"DatabaseColumnNulls-"+index;Accessible.name:modelData.name+": may be null";Layout.preferredWidth:50;checked:modelData.nullable;enabled:!editor.readOnly && !parent.fixed && !editor.primaryKey.includes(modelData.name);onToggled:editor.setColumn(index,"nullable",checked)}
                        UiTextField {objectName:"DatabaseColumnDefault-"+index;Layout.preferredWidth:150;text:modelData.default || "";enabled:!editor.readOnly && !parent.fixed;placeholderText:"none";onEditingFinished:if(text!==(modelData.default || ""))editor.setColumn(index,"default",text)}
                        UiCheckBox {objectName:"DatabaseColumnKey-"+index;Accessible.name:modelData.name+": in the primary key";Layout.preferredWidth:40;checked:editor.primaryKey.includes(modelData.name);enabled:!editor.readOnly && !modelData.computed;onToggled:editor.setKey(index,checked)}
                        PlainLabel {
                            Layout.fillWidth:true;Layout.minimumWidth:implicitWidth;text:editor.columnNote(modelData);elide:Text.ElideRight;color:AppStyle.Theme.color("#9aa2a6");font.pixelSize:AppStyle.Typography.px(11)
                            HoverHandler {id:noteHover}
                            ToolTip.visible:noteHover.hovered && text.length>0;ToolTip.text:editor.columnDetail(modelData)
                        }
                        IconButton {objectName:"DatabaseColumnRemove-"+index;symbol:"delete";display:AbstractButton.IconOnly;enabled:!editor.readOnly;ToolTip.visible:hovered;ToolTip.text:"Drop this column";onClicked:editor.removeColumn(index)}
                    }
                }
                RowLayout {
                    IconButton {objectName:"DatabaseColumnAdd";symbol:"add";text:"Add a column";enabled:!editor.readOnly;onClicked:editor.addColumn()}
                    Note {text:editor.view.snapshot.engine==="oracle"
                        ? "Oracle keeps each change as it runs. If one fails, those before it stay, and Undo the last change puts the table back. A new name made of letters, digits and _ is written in capitals, as Oracle keeps it."
                        : editor.view.snapshot.engine==="sqlite"
                        ? "SQLite changes a table by making it again: its rows are copied into a new table, which takes the table's name, and its indexes and triggers are made again, in one transaction."
                        : editor.view.snapshot.engine==="mysql"
                        ? "The change runs as one ALTER TABLE, which the server runs whole or not at all. Dropping a column takes it out of its indexes; Undo makes a dropped index again."
                        : editor.view.snapshot.engine==="postgresql"
                        ? "The change runs in one transaction. An index on a dropped column goes with it, and Undo makes it again; a column a view uses keeps its type. A new name made of letters, digits and _ is written in small letters, as PostgreSQL keeps it."
                        : "Indexes and the key are dropped and made again when a column they use changes. A column a foreign key, unique or check constraint uses is changed only if SQL Server allows it; otherwise nothing is changed and it says why."}
                }
            }
            // The definition, or the statement that makes the table.
            ScrollView {
                clip:true
                TextArea {
                    id:definitionText;objectName:"DatabaseObjectText"
                    readOnly:!editor.codeEditable
                    font.family:"monospace";font.pixelSize:AppStyle.Typography.px(13);wrapMode:TextEdit.NoWrap;selectByMouse:true;persistentSelection:true
                    color:AppStyle.Theme.color("#e8e8e8");selectionColor:AppStyle.Theme.color("#2f5d8c");selectedTextColor:AppStyle.Theme.color("#ffffff")
                    background:Rectangle {color:AppStyle.Theme.color("#141414")}
                    onTextChanged:editor.closeAsked=false
                }
            }
            // What will run, before it runs.
            ColumnLayout {
                spacing:6
                PlainLabel {text:"What will run";font.bold:true}
                Note {text:editor.plan ? editor.plan.summary : ""}
                Note {visible:editor.view.production===true;text:"This is a Production database: read the statements before running them.";color:AppStyle.Theme.color("#f08a7a")}
                Repeater {
                    model:editor.plan ? (editor.plan.warnings || []) : []
                    delegate:Note {required property string modelData;text:"⚠ "+modelData;color:AppStyle.Theme.color("#e8b86a")}
                }
                ScrollView {
                    Layout.fillWidth:true;Layout.fillHeight:true;clip:true
                    TextArea {
                        objectName:"DatabasePlanText";readOnly:true;selectByMouse:true
                        text:editor.plan ? editor.plan.statements.join(";\n\n")+";" : ""
                        font.family:"monospace";font.pixelSize:AppStyle.Typography.px(12);wrapMode:TextEdit.Wrap
                        color:AppStyle.Theme.color("#e8e8e8");background:Rectangle {color:AppStyle.Theme.color("#141414")}
                    }
                }
            }
        }
        UiLabel {Layout.fillWidth:true;visible:editor.problem.length>0;text:editor.problem;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#f08a7a")}
        UiLabel {Layout.fillWidth:true;visible:editor.notice.length>0 && !editor.problem.length;text:editor.notice;wrapMode:Text.WordWrap;textFormat:Text.PlainText;color:AppStyle.Theme.color("#8fd18f")}
        RowLayout {
            Layout.fillWidth:true;spacing:6
            IconButton {objectName:"DatabaseObjectUndo";symbol:"undo";text:"Undo the last change…";visible:editor.phase==="ready" && !!editor.lastChange;enabled:!editor.readOnly && editor.view.ready && !editor.view.running;onClicked:editor.reviewUndo()}
            IconButton {objectName:"DatabaseObjectToEditor";symbol:"edit";text:"Copy to the query editor";visible:editor.phase==="ready" && !!editor.object;onClicked:editor.toQueryEditor()}
            Item {Layout.fillWidth:true}
            IconButton {objectName:"DatabaseObjectBack";symbol:"back";text:"Back";visible:editor.phase==="review";onClicked:editor.back()}
            IconButton {objectName:"DatabaseObjectRun";symbol:"play";text:"Run";visible:editor.phase==="review";enabled:editor.view.ready && !editor.view.running;onClicked:editor.runPlan()}
            IconButton {objectName:"DatabaseObjectReview";symbol:"accept";text:"Review and save…";visible:editor.phase==="ready" && (editor.codeEditable || (editor.designable && !editor.readOnly));enabled:editor.dirty && editor.view.ready && !editor.view.running;onClicked:editor.reviewSave()}
            IconButton {id:closeButton;objectName:"DatabaseObjectClose";symbol:"close";text:"Close";enabled:editor.phase!=="running";onClicked:editor.askClose()}
        }
    }
}
