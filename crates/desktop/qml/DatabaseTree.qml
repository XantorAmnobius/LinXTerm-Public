import QtQuick
import QtQml
import QtQuick.Controls.Basic
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Dialogs as NativeDialogs
import app.linxterm
import LinXTerm.Style 1.0 as AppStyle

// The side panel of a Database tab: the server's databases, schemas, tables, views, procedures and
// columns, read as they are opened. There are three ways to see them, chosen for each
// engine: grouped by schema (as DataGrip shows them), flat with each object named schema.name under
// its kind (as SQL Server Management Studio shows them), or by kind for one chosen schema (as Toad
// shows them). The same levels come from the server in each; only how they are laid out differs.
// Each kind of object has an icon of its own, which can be changed, and what a double-click on a
// table or view does is chosen too.
ColumnLayout {
    id:tree
    property var view
    property string activeId:""
    property string engine:""
    // The saved session behind the tab, for the schema it was last shown.
    property string sessionId:""
    // Every row shown: {node, depth, open}, and for a kind in the flat view {flat:{base,schemas,folder}}.
    property var items:[]
    property string note:""
    property var pending:null
    property var queue:[]
    property var prefs:({views:{},schemas:{},icons:{},double_click:"editor",program:"",row_colours:"soft",row_numbers:true})
    // The one-schema view: the schemas to choose from, where they are, and the one shown.
    property var schemaList:[]
    property var schemaBase:[]
    property string schemaShown:""
    readonly property var viewNames:[{id:"schemas",label:"By schema"},{id:"flat",label:"Flat: schema.name"},{id:"schema",label:"One schema"}]
    readonly property string mode:prefs.views[engine] || ({sqlserver:"flat",oracle:"schema"})[engine] || "schemas"
    readonly property var usualIcons:({database:"database",schema:"db-schema",folder:"folder",table:"db-table",view:"db-view",column:"db-column",procedure:"db-procedure",function:"db-function",sequence:"db-sequence",index:"db-index",trigger:"db-trigger",package:"db-package"})
    spacing:4
    function call(command,payload){payload.id=activeId;return JSON.parse(view.manager.database_action(command,JSON.stringify(payload),""))}
    function act(name,payload){return JSON.parse(view.manager.action(name,JSON.stringify(payload || {})))}
    function loadPrefs(){const r=act("dbview_get");if(r.ok)prefs=r.value}
    function setPrefs(change){const r=act("dbview_set",{change:change});if(r.ok)prefs=r.value;else note=r.error;return r}
    function setMode(id){const views=Object.assign({},prefs.views);views[engine]=id;setPrefs({views:views});reload()}
    function reload(){items=[];pending=null;queue=[];note="";schemaList=[];if(mode==="schema")loadOneSchema();else request([],function(nodes){placeTop(nodes)})}
    onActiveIdChanged:{items=[];pending=null;queue=[];note="";loadPrefs();editingKinds=({code:[],tables:false,readable:[]})}
    // An object's definition, or a table's design, in the object editor. What this
    // engine's objects are read and edited for is asked of the tab once it is connected.
    property var editingKinds:({code:[],tables:false,readable:[]})
    function loadEditing(){if(!activeId || !view.ready)return;const r=call("editing",{});if(r.ok)editingKinds=r}
    function canRead(n){return !!n && (editingKinds.readable || []).includes(n.kind)}
    function canEditCode(n){return !!n && (editingKinds.code || []).includes(n.kind)}
    function editLabel(n){
        if(!n)return ""
        if(n.kind==="table")return editingKinds.tables?"Design the table…":"Show the statement…"
        return canEditCode(n)?"Edit the definition…":"Show the statement…"
    }
    function editObject(index){
        const n=items[index].node
        if(!editingKinds.readable.length)loadEditing()
        if(!canRead(n)){note=editingKinds.later || ("LinXTerm does not read a "+n.kind+"'s definition.");return {ok:false,error:note}}
        return objectEditor.openFor(n)
    }
    function showRowMenu(index){rowMenu.row=index;rowMenu.node=items[index].node;if(!editingKinds.readable.length)loadEditing();rowMenu.popup()}
    Component.onCompleted:loadPrefs()
    function rowsFor(nodes,depth){return nodes.map(n=>({node:n,depth:depth,open:false}))}
    // Rows opened or closed in place: a new list of rows sends the view back to its top, so where it
    // was scrolled to is kept.
    function keepPlace(next){
        const y=list.contentY
        items=next
        list.contentY=y
        Qt.callLater(function(){list.contentY=Math.max(0,Math.min(y,list.contentHeight-list.height))})
    }
    // One question to the server at a time; the next waits for its answer.
    function request(path,then){queue=queue.concat([{path:path,then:then}]);if(!pending)next()}
    function next(){
        if(pending || !queue.length)return
        const q=queue[0];queue=queue.slice(1)
        const r=call("submit",{request:{op:"children",path:q.path}})
        if(!r.ok){note=r.error;queue=[];return}
        note="";pending={job:r.job,then:q.then}
    }
    function arrived(){
        const p=pending,job=p?view.jobNow(p.job):null
        if(!p || job.state==="running")return
        pending=null
        if(job.state!=="complete"){note=job.message;queue=[];return}
        const r=call("children",{job:p.job})
        if(!r.ok){note=r.error;queue=[];return}
        p.then(r.nodes)
        // A folder cut short at the most items a folder shows says so.
        if((job.message || "").indexOf("Showing ")===0)note=job.message
        next()
    }
    Connections {target:tree.view;function onSnapshotChanged(){if(tree.view.ready && !(tree.editingKinds.readable || []).length && !tree.editingKinds.later)tree.loadEditing();if(tree.pending)tree.arrived();else if(tree.view.ready && !tree.items.length && !tree.note.length && tree.visible && !tree.queue.length)tree.reload()}function onTreeChanged(){tree.reload()}}
    function allSchemas(nodes){return nodes.length>0 && nodes.every(n=>n.kind==="schema")}
    // The flat view: in place of a level of schemas, the kinds they hold (Tables, Views...), each
    // gathering that kind from every schema, named schema.name.
    function flatFolders(base,schemaNodes,folderNodes,depth){
        return folderNodes.map(f=>({node:{kind:"folder",name:f.name,path:base.concat(["\u0000"+f.name]),has_children:true,detail:f.detail || ""},depth:depth,open:false,
            flat:{base:base,schemas:schemaNodes.map(s=>s.name),folder:f.name}}))
    }
    function flatGather(schemaName,nodes){return nodes.map(n=>Object.assign({},n,{name:schemaName+"."+n.name}))}
    function placeTop(nodes){
        if(mode==="flat" && allSchemas(nodes)){request(nodes[0].path,function(folders){items=flatFolders([],nodes,folders,0)});return}
        items=rowsFor(nodes,0)
    }
    function keyOf(row){return JSON.stringify(row.node.path)+"|"+row.depth}
    function indexOfKey(key){return items.findIndex(r=>keyOf(r)===key)}
    function insertBelow(key,rows){
        const index=indexOfKey(key);if(index<0)return
        const next=items.slice(0,index+1).concat(rows).concat(items.slice(index+1))
        next[index]=Object.assign({},next[index],{open:true});keepPlace(next)
        if(!rows.length)note="Nothing in "+next[index].node.name+"."
    }
    // Opens a row (or the top, for -1): its children are asked for, and put below it.
    function open(index){
        if(pending)return false
        if(index<0){reload();return true}
        const row=items[index],key=keyOf(row),depth=row.depth+1
        if(row.flat){
            // Each schema's objects of this kind, one question after another.
            let gathered=[];const remaining=row.flat.schemas.slice()
            const step=function(){
                if(!remaining.length){insertBelow(key,rowsFor(gathered,depth));return}
                const s=remaining.shift()
                request(row.flat.base.concat([s,row.flat.folder]),function(nodes){gathered=gathered.concat(flatGather(s,nodes));step()})
            }
            step();return true
        }
        request(row.node.path,function(nodes){
            if(mode==="flat" && allSchemas(nodes)){request(nodes[0].path,function(folders){insertBelow(key,flatFolders(row.node.path,nodes,folders,depth))});return}
            insertBelow(key,rowsFor(nodes,depth))
        })
        return true
    }
    // The one-schema view: the schemas found, the one shown chosen, and its kinds at the top.
    function loadOneSchema(){
        request([],function(top){
            if(allSchemas(top)){schemaList=top.map(n=>n.name);schemaBase=[];showSchema(pickSchema());return}
            if(top.length && top.every(n=>n.kind==="database")){
                const db=top.find(n=>n.name===view.snapshot.database) || top[0]
                request(db.path,function(inner){
                    if(allSchemas(inner)){schemaList=inner.map(n=>n.name);schemaBase=db.path}
                    // MariaDB, MySQL and SQLite have no schemas inside a database: its databases stand for them.
                    else{schemaList=top.map(n=>n.name);schemaBase=[]}
                    showSchema(pickSchema())
                })
                return
            }
            items=rowsFor(top,0)
        })
    }
    function pickSchema(){
        const kept=prefs.schemas[sessionId]
        if(kept && schemaList.includes(kept))return kept
        for(const usual of [view.snapshot.database,({sqlserver:"dbo",postgresql:"public"})[engine]])if(usual && schemaList.includes(usual))return usual
        return schemaList[0] || ""
    }
    function showSchema(name){
        schemaShown=name;items=[]
        if(!name)return
        request(schemaBase.concat([name]),function(nodes){items=rowsFor(nodes,0)})
    }
    function chooseSchema(name){
        if(sessionId){const schemas=Object.assign({},prefs.schemas);schemas[sessionId]=name;setPrefs({schemas:schemas})}
        showSchema(name)
    }
    function close(index){
        const depth=items[index].depth;let end=index+1
        while(end<items.length && items[end].depth>depth)end++
        const next=items.slice(0,index+1).concat(items.slice(end));next[index]=Object.assign({},next[index],{open:false});keepPlace(next)
    }
    function toggle(index){if(items[index].open)close(index);else if(items[index].node.has_children)open(index)}
    function quote(name){return engine==="mysql"?"`"+name.replace(/`/g,"``")+"`":engine==="sqlserver"?"["+name.replace(/]/g,"]]")+"]":"\""+name.replace(/"/g,"\"\"")+"\""}
    // A query for a table or view, its name written as the engine needs it.
    function queryFor(node){
        const p=node.path
        if(engine==="sqlserver")return "SELECT TOP (100) * FROM "+quote(p[0])+"."+quote(p[1])+"."+quote(p[3])+";"
        if(engine==="oracle")return "SELECT * FROM "+quote(p[0])+"."+quote(p[2])+" FETCH FIRST 100 ROWS ONLY;"
        const name=engine==="postgresql"?quote(p[1])+"."+quote(p[3]):engine==="mysql"?quote(p[0])+"."+quote(p[2]):(p[0]==="main"?"":quote(p[0])+".")+quote(p[2])
        return "SELECT * FROM "+name+" LIMIT 100;"
    }
    property string lastAction:""
    // A double-click on a table or view does what was chosen: the editor (as at first), the editor
    // and run, a program of one's own with the script, or the name copied.
    function activate(index){
        const n=items[index].node
        if(n.kind==="table" || n.kind==="view"){
            const sql=queryFor(n)
            lastAction=prefs.double_click
            if(prefs.double_click==="run"){view.insertText(sql+"\n");view.run(sql)}
            else if(prefs.double_click==="copy"){copier.text=n.name;copier.selectAll();copier.copy();note="Copied "+n.name+"."}
            else if(prefs.double_click==="program"){
                const r=act("dbview_open_script",{sql:sql+"\n",name:n.name})
                if(!r.ok)note=r.error
                else if(r.value.system)Qt.openUrlExternally("file:///"+String(r.value.file).replace(/\\/g,"/"))
                else note="Opened "+n.name+"'s script in "+prefs.program+"."
            }
            else view.insertText(sql+"\n")
            return
        }
        if(n.kind==="database" && n.name!==view.snapshot.database && engine!=="sqlite"){useDatabase(n.name);return}
        if(["procedure","function","trigger","package"].includes(n.kind)){if(!editingKinds.readable.length)loadEditing();if(canRead(n)){editObject(index);return}}
        toggle(index)
    }
    function useDatabase(name){const r=call("submit",{request:{op:"use_database",name:name}});if(!r.ok)note=r.error;return r}
    function symbolFor(kind){return prefs.icons[kind] || usualIcons[kind] || "db-column"}
    TextEdit {id:copier;visible:false}

    RowLayout {
        Layout.fillWidth:true;Layout.margins:4
        IconLabel {Layout.fillWidth:true;symbol:["postgresql","mysql","sqlserver","oracle","sqlite"].includes(tree.engine)?"db-"+tree.engine:"database";text:tree.view.snapshot.server?tree.view.snapshot.server.split(" on ")[0].slice(0,60):"Database";font.bold:true}
        IconButton {objectName:"DatabaseTreeOptions";symbol:"settings";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;ToolTip.visible:hovered;ToolTip.text:"How the tree is shown, its icons, and what a double-click does";onClicked:optionsMenu.popup()}
        IconButton {objectName:"DatabaseTreeRefresh";symbol:"refresh";display:AbstractButton.IconOnly;implicitWidth:AppStyle.Density.height;implicitHeight:AppStyle.Density.height;enabled:tree.view.ready;ToolTip.visible:hovered;ToolTip.text:"Read the tree again";onClicked:tree.reload()}
    }
    RowLayout {
        Layout.fillWidth:true;Layout.leftMargin:4;Layout.rightMargin:4;spacing:4
        UiComboBox {objectName:"DatabaseTreeView";Layout.fillWidth:true;implicitHeight:AppStyle.Density.height;model:tree.viewNames.map(v=>v.label);currentIndex:Math.max(0,tree.viewNames.findIndex(v=>v.id===tree.mode))
            onActivated:function(i){tree.setMode(tree.viewNames[i].id)}
            ToolTip.visible:hovered;ToolTip.delay:900;ToolTip.text:"By schema, as DataGrip; flat with schema.name, as SQL Server Management Studio; or one schema, as Toad. Kept for this kind of database."}
        UiComboBox {objectName:"DatabaseTreeSchema";visible:tree.mode==="schema" && tree.schemaList.length>0;Layout.fillWidth:true;implicitHeight:AppStyle.Density.height;model:tree.schemaList;currentIndex:tree.schemaList.indexOf(tree.schemaShown)
            onActivated:function(i){tree.chooseSchema(tree.schemaList[i])}}
    }
    UiLabel {
        Layout.fillWidth:true;Layout.leftMargin:6;Layout.rightMargin:6;wrapMode:Text.WordWrap;font.pixelSize:AppStyle.Typography.px(11);color:AppStyle.Theme.color("#a0a0a0")
        text:tree.view.snapshot.security || ""
        visible:text.length>0
    }
    ListView {
        id:list;objectName:"DatabaseTree";Layout.fillWidth:true;Layout.fillHeight:true;clip:true
        model:tree.items
        ScrollBar.vertical:ScrollBar {}
        delegate:Rectangle {
            required property var modelData;required property int index
            width:ListView.view.width;height:AppStyle.Density.rowHeight
            color:rowMouse.containsMouse?AppStyle.Theme.color("#2a2a2a"):"transparent"
            RowLayout {
                anchors.fill:parent;anchors.leftMargin:4+parent.modelData.depth*14;spacing:3
                UiLabel {text:parent.parent.modelData.node.has_children?(parent.parent.modelData.open?"▾":"▸"):" ";Layout.preferredWidth:10;color:AppStyle.Theme.color("#a0a0a0")}
                IconLabel {
                    Layout.fillWidth:true;symbol:tree.symbolFor(parent.parent.modelData.node.kind)
                    text:parent.parent.modelData.node.name+(parent.parent.modelData.node.kind==="database" && parent.parent.modelData.node.name===tree.view.snapshot.database?"  (in use)":"")
                    font.bold:parent.parent.modelData.node.kind==="database" && parent.parent.modelData.node.name===tree.view.snapshot.database
                }
                UiLabel {visible:parent.parent.modelData.node.kind==="column";text:parent.parent.modelData.node.detail || "";color:AppStyle.Theme.color("#909090");font.pixelSize:AppStyle.Typography.px(11);Layout.rightMargin:4;elide:Text.ElideRight;Layout.maximumWidth:list.width*0.45}
            }
            MouseArea {
                id:rowMouse;anchors.fill:parent;hoverEnabled:true;acceptedButtons:Qt.LeftButton | Qt.RightButton
                onClicked:function(mouse){if(mouse.button===Qt.RightButton)tree.showRowMenu(parent.index);else tree.toggle(parent.index)}
                onDoubleClicked:function(mouse){if(mouse.button===Qt.LeftButton)tree.activate(parent.index)}
            }
            ToolTip.visible:rowMouse.containsMouse && ["table","view"].includes(modelData.node.kind);ToolTip.delay:900
            ToolTip.text:({editor:"Double-click to write a query for it in the editor",run:"Double-click to write a query for it and run it",program:"Double-click to open its script in "+(tree.prefs.program || "the system's program for .sql files"),copy:"Double-click to copy its name"})[tree.prefs.double_click] || ""
        }
    }
    UiLabel {Layout.fillWidth:true;Layout.margins:6;visible:tree.note.length>0;text:tree.note;wrapMode:Text.WordWrap;color:AppStyle.Theme.color("#e8b86a")}

    DatabaseObjectEditor {id:objectEditor;view:tree.view}
    IconMenu {
        id:rowMenu;objectName:"DatabaseRowMenu"
        property int row:-1
        property var node:null
        IconMenuItem {objectName:"DatabaseRowEdit";symbol:"edit";text:tree.editLabel(rowMenu.node);visible:tree.canRead(rowMenu.node);height:visible?implicitHeight:0;onTriggered:tree.editObject(rowMenu.row)}
        IconMenuItem {objectName:"DatabaseEditRows";symbol:"edit";text:"Edit its rows";visible:!!rowMenu.node && rowMenu.node.kind==="table" && tree.editingKinds.tables===true;height:visible?implicitHeight:0;onTriggered:tree.view.editRows(rowMenu.node)}
        IconMenuItem {symbol:"db-table";text:"Write a query for it";visible:!!rowMenu.node && ["table","view"].includes(rowMenu.node.kind);height:visible?implicitHeight:0;onTriggered:tree.view.insertText(tree.queryFor(rowMenu.node)+"\n")}
        IconMenuItem {symbol:"copy";text:"Copy its name";visible:!!rowMenu.node;height:visible?implicitHeight:0;onTriggered:{copier.text=rowMenu.node.name;copier.selectAll();copier.copy();tree.note="Copied "+rowMenu.node.name+"."}}
        IconMenuItem {symbol:"help";text:tree.editingKinds.later || "";visible:!!rowMenu.node && !tree.canRead(rowMenu.node) && (tree.editingKinds.later || "").length>0;enabled:false;height:visible?implicitHeight:0}
    }
    IconMenu {
        id:optionsMenu
        IconMenu {id:viewMenu;title:"View"
            Instantiator {model:tree.viewNames;delegate:IconMenuItem {required property var modelData;text:modelData.label;checkable:true;checked:tree.mode===modelData.id;onTriggered:tree.setMode(modelData.id)}
                onObjectAdded:function(index,object){viewMenu.insertItem(index,object)}
                onObjectRemoved:function(index,object){viewMenu.removeItem(object)}}
        }
        IconMenu {id:clickMenu;title:"Double-click on a table or view"
            Instantiator {model:[{id:"editor",label:"Write a query in the editor"},{id:"run",label:"Write a query and run it"},{id:"program",label:"Open its script in a program"},{id:"copy",label:"Copy its name"}]
                delegate:IconMenuItem {required property var modelData;text:modelData.label;checkable:true;checked:tree.prefs.double_click===modelData.id;onTriggered:tree.setPrefs({double_click:modelData.id})}
                onObjectAdded:function(index,object){clickMenu.insertItem(index,object)}
                onObjectRemoved:function(index,object){clickMenu.removeItem(object)}}
        }
        IconMenuItem {symbol:"folder";text:"Program for scripts…";onTriggered:programPicker.open()}
        IconMenuItem {objectName:"DatabaseTreeIcons";symbol:"palette";text:"Tree icons…";onTriggered:iconsDialog.open()}
    }
    UiFileDialog {id:programPicker;title:"The program a table's script opens in";fileMode:NativeDialogs.FileDialog.OpenFile
        onAccepted:{tree.setPrefs({program:toPath(selectedFile),double_click:"program"});tree.note="A double-click opens a table's script in "+tree.prefs.program+"."}}

    // An icon for each kind of object, from LinXTerm's own.
    UiDialog {
        id:iconsDialog;objectName:"DatabaseTreeIconsDialog";parent:Controls.Overlay.overlay;anchors.centerIn:parent;modal:true;width:520;title:"Database tree icons";standardButtons:Dialog.NoButton
        readonly property var choices:["database","db-schema","folder","db-table","db-view","db-column","db-key","db-procedure","db-function","db-sequence","db-index","db-trigger","db-package","db-postgresql","db-mysql","db-sqlserver","db-oracle","db-sqlite","packages","document","files","macro","find","edit","key","view"]
        function choose(kind,icon){const icons=Object.assign({},tree.prefs.icons);if(icon===tree.usualIcons[kind])delete icons[kind];else icons[kind]=icon;tree.setPrefs({icons:icons})}
        contentItem:ColumnLayout {
            spacing:6
            GridLayout {
                columns:3;columnSpacing:10;rowSpacing:4
                Repeater {
                    model:["database","schema","folder","table","view","column","procedure","function","sequence","index","trigger","package"]
                    delegate:Item {
                        required property string modelData
                        Layout.columnSpan:3;Layout.fillWidth:true;implicitHeight:AppStyle.Density.height
                        RowLayout {anchors.fill:parent
                            UiLabel {text:modelData.charAt(0).toUpperCase()+modelData.slice(1);Layout.preferredWidth:90}
                            Image {source:AppStyle.Theme.icon(tree.symbolFor(modelData));sourceSize:Qt.size(32,32);Layout.preferredWidth:18;Layout.preferredHeight:18}
                            UiComboBox {objectName:"DatabaseIcon-"+modelData;Layout.fillWidth:true;implicitHeight:AppStyle.Density.height;model:iconsDialog.choices;currentIndex:iconsDialog.choices.indexOf(tree.symbolFor(modelData))
                                onActivated:function(i){iconsDialog.choose(modelData,iconsDialog.choices[i])}}
                        }
                    }
                }
            }
            RowLayout {Layout.fillWidth:true
                IconButton {symbol:"undo";text:"The usual icons";onClicked:tree.setPrefs({icons:{}})}
                Item {Layout.fillWidth:true}
                IconButton {symbol:"accept";text:"Close";onClicked:iconsDialog.close()}}
        }
    }
}
